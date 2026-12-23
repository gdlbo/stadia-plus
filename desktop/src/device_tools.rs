use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use stadia_core::fuse_checks::{
    classify_serial, flash_battery_check, post_check, preflight, CheckId, CheckStatus,
    FlashBatteryVerdict, ObservedDevice, PostCheck, PreflightInput, PreflightReport,
    PreflightVerdict, SerialVerdict, UnlockState, MIN_BATTERY_PERCENT, MIN_FLASH_BATTERY_PERCENT,
    STOCK_ID,
};

use crate::host_log::{clear_host_log, read_host_log};
use crate::i18n::{t, tf};
use crate::protocol::*;
use crate::{ble, hid};

use super::{post, push_log, show_info, strings, tuning_model, AppWindow, ControllerDetail, Log};

const POLL_INTERVAL: Duration = Duration::from_secs(5);
const SLIDER_SETTLE: Duration = Duration::from_millis(75);

pub enum Request {
    ConnectUsb,
    ConnectBle,
    Refresh,
    SelectTarget(i32),
    Profile(u8),
    Save,
    Reset,
    UpdateMode,
    Flash(PathBuf),
    Tune(u8, u8),
    /// Back to the values last read from or saved to the controller.
    RevertTuning,
    /// Every tuning value and mapping back to the firmware defaults.
    DefaultTuning,
    Calibrate,
    /// Calibration step: RANGE_START, RANGE_FINISH, RANGE_CANCEL, CALIBRATION_RESET.
    RangeCalibration(u8),
    ApplyRecord([u8; RECORD_LEN]),
    /// Copy the edited profile's tuning to another profile (UI index).
    CopyToProfile(u8),
    SetOption(u8, bool),
    MacroSelect(u8),
    MacroSetEnabled(bool),
    MacroSetTrigger(u32),
    MacroAddStep(MacroStep),
    MacroRemoveStep(usize),
    MacroClearSteps,
    MacroSave,
    Rumble(u8),
    HostLog,
    ClearHostLog,
    LanguageChanged,
    /// The user confirmed (or withdrew) that the FIELD_RETURN unlock is
    /// one-time and irreversible. UI state for the checks; burning the fuse is a
    /// desktop-only step guided from here.
    FuseAcknowledged(bool),
    /// "Check the result" after the desktop unlock step: force a fresh
    /// probe and publish the post-check verdict. Checks only.
    FuseCheckResult,
    /// Burn the FIELD_RETURN eFuse on the controller currently in SDP mode,
    /// after the preflight checks pass and the user acknowledged it is
    /// one-time and irreversible. Sends the exploit payload in-process.
    FuseBurn,
}

struct ConnectError {
    message: String,
    status: Option<&'static str>,
}

impl From<String> for ConnectError {
    fn from(message: String) -> Self {
        Self {
            message,
            status: None,
        }
    }
}

enum Transport {
    Usb(hid::Controller),
    Ble(ble::BleController),
    #[cfg(windows)]
    WinRtBle(crate::ble_winrt::WinRtController),
}

impl Transport {
    fn command(&self, op: u8, payload: &[u8]) -> Result<Response, String> {
        self.command_with_tag(op, payload, false)
    }

    fn command_with_tag(
        &self,
        op: u8,
        payload: &[u8],
        tagged_save: bool,
    ) -> Result<Response, String> {
        match self {
            Self::Usb(controller) => controller.command_with_tag(op, payload, tagged_save),
            Self::Ble(controller) => controller.command_with_tag(op, payload, tagged_save),
            #[cfg(windows)]
            Self::WinRtBle(controller) => controller.command_with_tag(op, payload, tagged_save),
        }
    }

    fn label(&self) -> &'static str {
        match self {
            Self::Usb(_) => "USB",
            Self::Ble(_) => "Bluetooth",
            #[cfg(windows)]
            Self::WinRtBle(_) => "Bluetooth",
        }
    }

    fn description(&self) -> &str {
        match self {
            Self::Usb(controller) => controller.description(),
            Self::Ble(controller) => controller.description(),
            #[cfg(windows)]
            Self::WinRtBle(controller) => controller.description(),
        }
    }

    fn info(&self) -> Result<Info, String> {
        match self {
            Self::Usb(controller) => controller.info(),
            Self::Ble(controller) => controller.info(),
            #[cfg(windows)]
            Self::WinRtBle(controller) => controller.info(),
        }
    }

    fn settings(&self) -> Result<Settings, String> {
        match self {
            Self::Usb(controller) => controller.settings(),
            Self::Ble(controller) => controller.settings(),
            #[cfg(windows)]
            Self::WinRtBle(controller) => controller.settings(),
        }
    }

    fn serial(&self) -> Option<&str> {
        match self {
            Self::Usb(controller) => controller.serial(),
            Self::Ble(_) => None,
            #[cfg(windows)]
            Self::WinRtBle(_) => None,
        }
    }

    fn battery_percent(&self) -> Option<u8> {
        match self {
            Self::Usb(_) => None,
            Self::Ble(controller) => controller.battery_percent(),
            #[cfg(windows)]
            Self::WinRtBle(_) => None,
        }
    }
}

/// The stored status stays the English key so a language switch can
/// re-render it.
fn build_status_text(status: &str) -> String {
    match status {
        "This controller supports profile changes" => t("This controller supports profile changes"),
        "Controller settings are ready" => t("Controller settings are ready"),
        "Only profile settings could be read" => t("Only profile settings could be read"),
        other => other.to_owned(),
    }
}

struct Session {
    transport: Transport,
    info: Info,
    settings: Settings,
    build: Option<BuildInfo>,
    build_status: &'static str,
    /// The edited profile's record. Without CAP_RECORD only the first
    /// TUNING_LEN keys are real; the rest are the firmware's defaults.
    tuning: Option<[u8; RECORD_LEN]>,
    /// Tuning as last read from the controller (connect or save): the Undo target.
    baseline: Option<[u8; RECORD_LEN]>,
    options: Option<Options>,
    macros: Option<[MacroSlot; MACRO_SLOTS]>,
    diagnostics: Option<[u8; 6]>,
    telemetry: Option<Telemetry>,
    battery_percent: Option<u8>,
    unapplied_edit: bool,
}

impl Session {
    fn inspect(transport: Transport) -> Result<Self, String> {
        let info = transport.info()?;
        let settings = transport.settings()?;
        let (build, build_status) = match transport.command(OP_BUILD, &[]) {
            Ok(reply) if reply.is_unsupported() => {
                (None, "This controller supports profile changes")
            }
            Ok(reply) => match reply.checked_payload().ok().and_then(BuildInfo::parse) {
                Some(build) => (Some(build), "Controller settings are ready"),
                None => (None, "Only profile settings could be read"),
            },
            Err(_) => (None, "Only profile settings could be read"),
        };
        let mut session = Self {
            transport,
            info,
            settings,
            build,
            build_status,
            tuning: None,
            baseline: None,
            options: None,
            macros: None,
            diagnostics: None,
            telemetry: None,
            battery_percent: None,
            unapplied_edit: false,
        };
        session.refresh_tools();
        Ok(session)
    }

    fn supports(&self, capability: u16) -> bool {
        self.build
            .as_ref()
            .is_some_and(|build| build.supports(capability))
    }

    /// Keys the firmware accepts: the extension needs CAP_RECORD.
    fn record_len(&self) -> usize {
        if self.supports(CAP_RECORD) {
            RECORD_LEN
        } else {
            TUNING_LEN
        }
    }

    fn read_options(&mut self) {
        if self.supports(CAP_OPTIONS) {
            self.options = self
                .transport
                .command(OP_GET_OPTIONS, &[])
                .ok()
                .and_then(|reply| Options::parse(reply.checked_payload().ok()?));
        }
    }

    fn read_macro(&self, slot: u8) -> Option<MacroSlot> {
        let mut image = [0u8; MACRO_SLOT_BYTES];
        let mut offset = 0usize;
        while offset < MACRO_SLOT_BYTES {
            let reply = self
                .transport
                .command(OP_GET_MACRO, &[slot, offset as u8, (offset >> 8) as u8])
                .ok()?;
            let payload = reply.checked_payload().ok()?;
            let [confirmed, lo, hi, total_lo, total_hi, rest @ ..] = payload else {
                return None;
            };
            if *confirmed != slot
                || usize::from(*lo) | usize::from(*hi) << 8 != offset
                || usize::from(*total_lo) | usize::from(*total_hi) << 8 != MACRO_SLOT_BYTES
                || rest.is_empty()
                || offset + rest.len() > MACRO_SLOT_BYTES
            {
                return None;
            }
            image[offset..offset + rest.len()].copy_from_slice(rest);
            offset += rest.len();
        }
        // A slot the firmware could not validate reads as empty there too.
        Some(MacroSlot::decode(&image).unwrap_or_default())
    }

    fn read_macros(&mut self) {
        if self.supports(CAP_MACROS) {
            let mut slots: [MacroSlot; MACRO_SLOTS] = Default::default();
            for (index, slot) in slots.iter_mut().enumerate() {
                match self.read_macro(index as u8) {
                    Some(read) => *slot = read,
                    None => return,
                }
            }
            self.macros = Some(slots);
        }
    }

    fn write_macro(&self, slot: u8, value: &MacroSlot) -> Result<(), String> {
        if !value.valid() {
            return Err(t("This macro cannot be saved: check the trigger and steps"));
        }
        for payload in macro_write_payloads(slot, &value.encode()) {
            let reply = self.transport.command(OP_SET_MACRO, &payload)?;
            reply.checked_payload()?;
        }
        Ok(())
    }

    fn refresh_tools(&mut self) {
        self.read_options();
        self.read_macros();
        self.read_tuning();
        if self.tuning.is_some() {
            self.unapplied_edit = false;
            self.baseline = self.tuning;
        }
        self.diagnostics = self
            .transport
            .command(OP_NVM_DIAGNOSTICS, &[])
            .ok()
            .and_then(|reply| reply.checked_payload().ok()?.get(..6)?.try_into().ok());
        let _ = self.poll();
    }

    fn read_record(&self, profile: u8) -> Option<[u8; RECORD_LEN]> {
        let reply = self
            .transport
            .command(OP_GET_PROFILE_RECORD, &[profile])
            .ok()?;
        let (confirmed, record) = parse_record(reply.checked_payload().ok()?)?;
        (confirmed == profile).then_some(record)
    }

    fn read_tuning(&mut self) {
        if self.supports(CAP_RECORD) {
            self.tuning = self.read_record(self.settings.ui_profile_index());
        } else if self.supports(CAP_TUNING) {
            let profile = self.settings.ui_profile_index();
            let (op, payload) = if self.supports(CAP_PROFILE_TUNING) {
                (OP_GET_PROFILE_TUNING, vec![profile])
            } else {
                (OP_GET_TUNING, Vec::new())
            };
            self.tuning = self.transport.command(op, &payload).ok().and_then(|reply| {
                let payload = reply.checked_payload().ok()?;
                if self.supports(CAP_PROFILE_TUNING) && payload.first().copied() != Some(profile) {
                    return None;
                }
                parse_tuning(if self.supports(CAP_PROFILE_TUNING) {
                    payload.get(1..)?
                } else {
                    payload
                })
                .map(|legacy| extend_record(&legacy))
            });
        }
    }

    fn poll(&mut self) -> Result<(), String> {
        self.info = self.transport.info()?;
        if self.supports(CAP_TELEMETRY) {
            let reply = self.transport.command(OP_TELEMETRY, &[]);
            self.telemetry = reply
                .ok()
                .and_then(|reply| Telemetry::parse(reply.checked_payload().ok()?));
        }
        if self
            .telemetry
            .and_then(|telemetry| telemetry.percent)
            .is_none()
        {
            self.battery_percent = self.transport.battery_percent();
        }
        Ok(())
    }

    fn details(&self) -> Vec<ControllerDetail> {
        let active = if self.settings.xbox_ble && self.settings.profile == 3 {
            t("Xbox Bluetooth")
        } else {
            PROFILES
                .get(self.settings.profile as usize)
                .map(|profile| (*profile).to_owned())
                .unwrap_or_else(|| t("Unknown"))
        };
        let connection = self.transport.label();
        let device = self.transport.description();
        let name = device.split_once(" · ").map_or(device, |(name, _)| name);
        let firmware = tf("Version {}.{}", &[&self.info.fw.0, &self.info.fw.1]);
        let saved = if self.unapplied_edit {
            t("Last change could not be applied")
        } else if self
            .diagnostics
            .is_some_and(|[_, _, _, _, ble, classic]| ble != 0 || classic != 0)
        {
            t("Pairings waiting to be saved")
        } else if self.info.nvm_loaded {
            t("Loaded from controller")
        } else {
            t("No saved settings loaded")
        };

        let percent = self
            .telemetry
            .and_then(|telemetry| telemetry.percent)
            .or(self.battery_percent);
        let mut battery = percent.map_or_else(|| t("Unavailable"), |percent| format!("{percent}%"));
        if self.telemetry.and_then(|telemetry| telemetry.charging) == Some(true) {
            battery = if percent.is_some() {
                tf("{} · Charging", &[&battery])
            } else {
                t("Charging")
            };
        }

        let calibration = self.telemetry.map(|reading| match reading.calibration {
            1 => t("Calibrating · keep both sticks centered"),
            2 => tf(
                "Ready · center readings L({},{}) R({},{})",
                &[
                    &reading.centers[0],
                    &reading.centers[1],
                    &reading.centers[2],
                    &reading.centers[3],
                ],
            ),
            _ => tf(
                "Not calibrated · center readings L({},{}) R({},{})",
                &[
                    &reading.centers[0],
                    &reading.centers[1],
                    &reading.centers[2],
                    &reading.centers[3],
                ],
            ),
        });
        let build_rows = match &self.build {
            Some(build) => match build.stamp() {
                Some(stamp) => vec![
                    (
                        t("Firmware build"),
                        format!("{} · {}", stamp.version, stamp.commit),
                    ),
                    (t("Built"), stamp.built),
                ],
                None => vec![(t("Firmware build"), build.id.clone())],
            },
            None => Vec::new(),
        };
        [
            (t("Connection"), crate::gamepad::transport_text(connection)),
            (t("Device"), name.to_owned()),
            (t("Firmware"), firmware),
        ]
        .into_iter()
        .chain(build_rows)
        .chain([
            (t("Profile"), active),
            (t("Saved settings"), saved),
            (t("Battery"), battery),
        ])
        .chain(calibration.map(|value| (t("Stick health"), value)))
        .chain(
            self.telemetry
                .filter(|_| self.supports(CAP_RANGE_CALIBRATION))
                .map(|telemetry| {
                    (
                        t("Stick range"),
                        match telemetry.range {
                            1 => t("Recording · move both sticks around"),
                            2 => t("Calibrated"),
                            _ => t("Factory range"),
                        },
                    )
                }),
        )
        .map(|(label, value)| ControllerDetail {
            label: label.into(),
            value: value.into(),
        })
        .collect()
    }

    /// Write the keys `first..first + values.len()` of `profile` in one
    /// atomic step; returns the record the controller confirmed.
    fn write_record(
        &self,
        profile: u8,
        first: usize,
        values: &[u8],
    ) -> Result<[u8; RECORD_LEN], String> {
        let reply = self
            .transport
            .command(OP_SET_PROFILE_RECORD, &record_write(profile, first, values))?;
        let (confirmed, record) =
            parse_record(reply.checked_payload()?).ok_or_else(|| t("Invalid settings readback"))?;
        if confirmed != profile {
            return Err(t("Controller confirmed a different profile"));
        }
        Ok(record)
    }

    fn tune(&mut self, changes: &[(u8, u8)]) -> Result<(), String> {
        let mut confirmed = self.tuning.ok_or_else(|| t("Live settings unavailable"))?;
        let profile = self.settings.ui_profile_index();
        if changes
            .iter()
            .any(|&(key, _)| usize::from(key) >= self.record_len())
        {
            return Err(t("This setting is not available on this controller yet. Update the firmware from the Firmware tab"));
        }
        if self.supports(CAP_RECORD) {
            // One atomic write over the changed span: the firmware validates the
            // whole result, so ordering (trigger minimum below maximum) is moot.
            let mut target = confirmed;
            for &(key, value) in changes {
                target[usize::from(key)] = value;
            }
            let Some(first) = (0..RECORD_LEN).find(|&i| target[i] != confirmed[i]) else {
                return Ok(());
            };
            let last = (0..RECORD_LEN)
                .rfind(|&i| target[i] != confirmed[i])
                .unwrap_or(first);
            let record = self.write_record(profile, first, &target[first..=last])?;
            self.tuning = Some(record);
            if record[first..=last] != target[first..=last] {
                return Err(t("Controller reported a different value"));
            }
            return Ok(());
        }
        let mut ordered = changes.to_vec();
        if ordered.iter().any(|&(key, _)| key == 3) {
            ordered.sort_by_key(|&(key, _)| if key == 4 { 0 } else { 1 });
        }
        for &(key, value) in &ordered {
            let slot = confirmed
                .get(key as usize)
                .ok_or_else(|| t("Unknown setting"))?;
            if *slot == value {
                continue;
            }
            let (op, payload) = if self.supports(CAP_PROFILE_TUNING) {
                (OP_SET_PROFILE_TUNING, vec![profile, key, value])
            } else {
                (OP_SET_TUNING, vec![key, value])
            };
            let reply = self.transport.command(op, &payload)?;
            let payload = reply.checked_payload()?;
            let record = if self.supports(CAP_PROFILE_TUNING) {
                if payload.first().copied() != Some(profile) {
                    return Err(t("Controller confirmed a different profile"));
                }
                payload
                    .get(1..)
                    .ok_or_else(|| t("Invalid settings readback"))?
            } else {
                payload
            };
            let legacy = parse_tuning(record).ok_or_else(|| t("Invalid settings readback"))?;
            confirmed[..TUNING_LEN].copy_from_slice(&legacy);
            self.tuning = Some(confirmed);
            if confirmed[key as usize] != value {
                return Err(t("Controller reported a different value"));
            }
        }
        Ok(())
    }
}

#[derive(Clone, PartialEq, Eq)]
enum TargetId {
    Usb(std::ffi::CString),
    Ble(String),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FirmwareMode {
    CustomUsb,
    CustomBle,
    SdpUnlocked,
    SdpLocked,
    SdpUnknown,
    Flashloader,
    Stock,
    Bootloader,
    None,
}

impl FirmwareMode {
    fn key(self) -> &'static str {
        match self {
            Self::CustomUsb => "custom_usb",
            Self::CustomBle => "custom_ble",
            Self::SdpUnlocked => "sdp_unlocked",
            Self::SdpLocked => "sdp_locked",
            Self::SdpUnknown => "sdp_unknown",
            Self::Flashloader => "flashloader",
            Self::Stock => "stock",
            Self::Bootloader => "bootloader",
            Self::None => "none",
        }
    }

    fn from_key(value: &str) -> Self {
        match value.trim() {
            "sdp_unlocked" => Self::SdpUnlocked,
            "sdp_locked" => Self::SdpLocked,
            "sdp_unknown" => Self::SdpUnknown,
            "flashloader" => Self::Flashloader,
            "stock" => Self::Stock,
            "bootloader" => Self::Bootloader,
            _ => Self::None,
        }
    }
}

struct Worker {
    weak: slint::Weak<AppWindow>,
    log: Log,
    session: Option<Session>,
    usb: Vec<hid::ConfigTarget>,
    ble: Vec<ble::ConfigTarget>,
    target: Option<TargetId>,
    calibrating_since: Option<Instant>,
    firmware_mode: FirmwareMode,
    /// FIELD_RETURN unlock checks: last observed device and the inputs
    /// SDP itself cannot provide (serial/battery read before update
    /// mode), plus the irreversibility confirmation.
    fuse_device: Option<ObservedDevice>,
    fuse_serial: Option<String>,
    fuse_battery_percent: Option<u8>,
    fuse_charging: Option<bool>,
    fuse_acknowledged: bool,
    fuse_state: UnlockState,
    /// Serial of the controller as last seen locked/unknown (or running
    /// firmware before SDP): the baseline a post-check compares against,
    /// so an FR Blank controller with a different serial cannot confirm
    /// the unlock of the one that was checked. Not updated while the
    /// state reads unlocked.
    fuse_serial_before: Option<String>,
    /// Verdict of the last explicit result check, if any. Kept as the
    /// enum so a language switch re-renders its text.
    fuse_post_check: Option<PostCheck>,
    /// Last published checklist text, so the 2 s probe does not repaint
    /// the UI when nothing changed.
    fuse_published: String,
    /// Msgids of the last static status texts, so a language switch can
    /// re-render them (notably after a failed connect, when there is no
    /// session to republish from). Dynamic texts clear the key.
    status_msgid: Option<&'static str>,
    tools_msgid: Option<&'static str>,
    macro_slot: u8,
    macro_draft: MacroSlot,
}

impl Worker {
    fn status(&mut self, text: impl Into<String>) {
        self.tools_msgid = None;
        let text = text.into();
        post(&self.weak, move |ui| ui.set_tools_status(text.into()));
    }

    /// Remembered for language switches.
    fn status_key(&mut self, msgid: &'static str) {
        self.tools_msgid = Some(msgid);
        let text = t(msgid);
        post(&self.weak, move |ui| ui.set_tools_status(text.into()));
    }

    fn log(&self, text: impl Into<String>) {
        let text = text.into();
        let log = self.log.clone();
        post(&self.weak, move |ui| push_log(&ui, &log, text));
    }

    fn notify(&self, text: impl Into<String>) {
        let text = text.into();
        post(&self.weak, move |ui| {
            ui.invoke_show_notification(text.into())
        });
    }

    /// Short error toast; the full detail goes to the log and status line.
    fn notify_error(&self, text: impl Into<String>) {
        let text = text.into();
        post(&self.weak, move |ui| {
            ui.invoke_show_error_notification(text.into())
        });
    }

    fn reconnect_after_profile_change(&mut self) {
        self.disconnect("Profile changed · reconnecting");
        self.status(t("Checking controller settings after profile change"));
        self.target = None;
        std::thread::sleep(Duration::from_secs(2));
        self.connect(false);
        if self.session.is_none() {
            self.connect(true);
        }
    }

    fn set_flash_state(&self, busy: bool, status: impl Into<String>) {
        let status = status.into();
        post(&self.weak, move |ui| {
            ui.set_flash_busy(busy);
            ui.set_flash_status(status.into());
        });
    }

    fn set_firmware_mode(&mut self, mode: FirmwareMode) {
        if self.firmware_mode == mode {
            return;
        }
        self.firmware_mode = mode;
        post(&self.weak, move |ui| {
            ui.set_firmware_mode(mode.key().into())
        });
    }

    fn refresh_firmware_mode(&mut self) {
        // Capture what SDP cannot report later: serial and battery from
        // the running firmware, for the unlock checks.
        let session_facts = self.session.as_ref().map(|session| {
            (
                session.transport.serial().map(str::to_owned),
                session
                    .telemetry
                    .and_then(|telemetry| telemetry.percent)
                    .or(session.battery_percent),
                session.telemetry.and_then(|t| t.charging),
                session.transport.label() == "USB",
            )
        });
        let mode = if let Some((serial, percent, charging, usb)) = session_facts {
            if let Some(serial) = serial {
                self.remember_fuse_serial(serial);
            }
            if percent.is_some() {
                self.fuse_battery_percent = percent;
            }
            if charging.is_some() {
                self.fuse_charging = charging;
            }
            self.fuse_device = None;
            if usb {
                FirmwareMode::CustomUsb
            } else {
                FirmwareMode::CustomBle
            }
        } else {
            let probe = crate::flasher::probe();
            if let Some(serial) = &probe.serial {
                self.remember_fuse_serial(serial.clone());
            }
            self.fuse_device = probe.device;
            FirmwareMode::from_key(probe.mode)
        };
        self.set_firmware_mode(mode);
        self.publish_fuse_checks();
    }

    /// A different serial means a different controller: an earlier
    /// irreversibility confirmation must not carry over to it.
    fn remember_fuse_serial(&mut self, serial: String) {
        if self.fuse_serial.as_deref() != Some(serial.as_str()) {
            self.fuse_serial = Some(serial);
            self.fuse_acknowledged = false;
            // A confirmed unlock belongs to the previous controller; a
            // different serial starts with no result to show.
            if self.fuse_post_check == Some(PostCheck::ConfirmedUnlocked) {
                self.fuse_post_check = None;
            }
        }
    }

    /// Recompute and publish the FIELD_RETURN unlock checklist. Also the
    /// post-check: a controller that was locked/unknown and now reports
    /// FR Blank in SDP (after the desktop unlock step and a reconnect)
    /// is announced once, as confirmed by the product string.
    fn publish_fuse_checks(&mut self) {
        let report = preflight(&PreflightInput {
            device: self.fuse_device.clone(),
            serial_number: self.fuse_serial.clone(),
            battery_percent: self.fuse_battery_percent,
            charging: self.fuse_charging,
            irreversibility_acknowledged: self.fuse_acknowledged,
        });
        if self.fuse_state == UnlockState::Locked && report.state == UnlockState::Unlocked {
            // Against the pre-unlock baseline, not the current serial:
            // a different FR Blank controller must not confirm this one.
            let serial_before = self
                .fuse_serial_before
                .as_deref()
                .or(self.fuse_serial.as_deref());
            if post_check(serial_before, self.fuse_device.as_ref()) == PostCheck::ConfirmedUnlocked
            {
                let text = t("Unlock confirmed: the controller now reports FR Blank in update mode. No further unlock is needed");
                self.log(text.clone());
                self.status(text);
            }
        }
        if report.state != UnlockState::Locked && report.state != UnlockState::Unknown {
            // Nothing left to confirm for this state; the next locked
            // controller starts unconfirmed.
            self.fuse_acknowledged = false;
        }
        self.fuse_state = report.state;
        if matches!(report.state, UnlockState::Locked | UnlockState::Unknown) {
            if self.fuse_serial.is_some() {
                self.fuse_serial_before = self.fuse_serial.clone();
            }
        }
        let text = fuse_checks_text(&report, self.fuse_serial.as_deref());
        let verdict = report.verdict.key();
        let acknowledged = self.fuse_acknowledged;
        let post_text = self
            .fuse_post_check
            .map(fuse_post_check_text)
            .unwrap_or_default();
        let post_key = self.fuse_post_check.map_or("", PostCheck::key);
        // The post-check verdict is part of the published state: a result
        // press must repaint even when the checklist itself is unchanged.
        let published = format!("{text}\u{1}{verdict}\u{1}{post_key}");
        if published == self.fuse_published {
            // Still republish the confirmation flag: it can change
            // without the checklist text changing (already unlocked).
            post(&self.weak, move |ui| {
                ui.set_unlock_acknowledged(acknowledged)
            });
            return;
        }
        self.fuse_published = published;
        post(&self.weak, move |ui| {
            ui.set_unlock_checks(text.into());
            ui.set_unlock_verdict(verdict.into());
            ui.set_unlock_acknowledged(acknowledged);
            ui.set_unlock_post_check(post_text.into());
            ui.set_unlock_post_verdict(post_key.into());
        });
    }

    /// Burn the FIELD_RETURN eFuse through the embedded `stadia-unlock`
    /// crate. The gate is re-evaluated here, not trusted from the UI: a
    /// controller in SDP is probed fresh, the preflight must report
    /// `Ready`, and the irreversibility acknowledgement must be set.
    fn burn_fuse(&mut self) {
        if self.session.is_some() {
            let message = t(
                "The controller is running custom firmware: put it into update mode (SDP) first",
            );
            self.log(message.clone());
            self.status(message.clone());
            self.notify_error(message);
            return;
        }
        self.refresh_firmware_mode();
        let report = preflight(&PreflightInput {
            device: self.fuse_device.clone(),
            serial_number: self.fuse_serial.clone(),
            battery_percent: self.fuse_battery_percent,
            charging: self.fuse_charging,
            irreversibility_acknowledged: self.fuse_acknowledged,
        });
        if report.verdict != PreflightVerdict::Ready {
            let message = t("Unlock blocked: the checks above must pass first");
            self.log(message.clone());
            self.status(message.clone());
            self.notify_error(message);
            return;
        }

        use stadia_unlock::payload::Mode;
        use stadia_unlock::transport::{HidTransport, Transport};

        let payload = match stadia_unlock::build_payload(&stadia_unlock::RT1060, Mode::FieldReturn)
        {
            Ok(payload) => payload,
            Err(error) => {
                let message = tf("Unlock failed: {}", &[&error.to_string()]);
                self.log(message.clone());
                self.status(message.clone());
                self.notify_error(message);
                return;
            }
        };

        self.status_key("Burning FIELD_RETURN eFuse…");
        self.log(t("Burning FIELD_RETURN eFuse…"));
        // hidapi enumeration/opening is not safe across threads on Windows.
        let opened = {
            let _guard = crate::HID_ENUM_LOCK
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            HidTransport::open()
        };
        let mut transport = match opened {
            Ok(transport) => transport,
            Err(error) => {
                let message = tf("Unlock failed: {}", &[&error.to_string()]);
                self.log(message.clone());
                self.status(message.clone());
                self.notify_error(message);
                return;
            }
        };
        // A short count or an error here does not prove the burn failed: the
        // device resets as soon as the fuse blows, and the write can lose the
        // controller mid-transfer. The result check confirms FR Blank either
        // way, so report an unconfirmed write instead of a hard failure.
        let message = match transport.write(payload.bytes()) {
            Ok(written) if written == payload.len() => t(
                "Unlock written: the controller is restarting into update mode (SDP). Check the result after it reconnects",
            ),
            Ok(written) => tf(
                "Unlock result unconfirmed: sent {} of {} payload bytes. The controller may already be restarting — press Check the result",
                &[&written, &payload.len()],
            ),
            Err(error) => tf(
                "Unlock result unconfirmed: {}. The controller may already be restarting — press Check the result",
                &[&error.to_string()],
            ),
        };
        self.log(message.clone());
        self.status(message.clone());
        self.notify(message);
        self.fuse_published.clear();
        self.publish_fuse_checks();
    }

    /// "Check the result": force a fresh probe instead of trusting the
    /// periodic one, then judge it against the serial captured before
    /// the desktop unlock step ran. A running-firmware session is by
    /// definition not in SDP, so it reports not-reconnected (or a
    /// different controller) without disturbing the session's mode.
    fn check_fuse_result(&mut self) {
        let serial_before = self
            .fuse_serial_before
            .clone()
            .or_else(|| self.fuse_serial.clone());
        let observed = if let Some(session) = &self.session {
            Some(ObservedDevice {
                vendor_id: STOCK_ID.0,
                product_id: STOCK_ID.1,
                product_string: None,
                serial_number: session.transport.serial().map(str::to_owned),
            })
        } else {
            self.refresh_firmware_mode();
            self.fuse_device.clone()
        };
        let verdict = post_check(serial_before.as_deref(), observed.as_ref());
        self.fuse_post_check = Some(verdict);
        let text = fuse_post_check_text(verdict);
        self.log(text.clone());
        self.status(text);
        self.fuse_published.clear();
        self.publish_fuse_checks();
    }

    fn flash_failed(&mut self, status: impl Into<String>, detail: impl Into<String>) {
        let status = status.into();
        let detail = detail.into();
        self.log(format!("Firmware install failed: {detail}"));
        self.notify_error(t("Firmware install failed"));
        self.status(t("Firmware install failed"));
        self.set_flash_state(false, status);
    }

    fn flash_firmware(&mut self, path: PathBuf) {
        let (image, bytes) = match crate::tools_data::validate_flash_image(&path)
            .and_then(|image| std::fs::read(&path).map(|bytes| (image, bytes)))
        {
            Ok(pair) => pair,
            Err(err) => {
                let message = err.to_string();
                self.flash_failed(tf("Install failed: {}", &[&message]), message);
                return;
            }
        };
        // Minimum charge gate, judged on a fresh telemetry read while the
        // running firmware can still report it. Once in SDP/stock there is
        // no reading: warn and allow, SDP flashing is the recovery path.
        if let Some(session) = &mut self.session {
            if session.transport.label() == "USB" {
                let _ = session.poll();
                let percent = session
                    .telemetry
                    .and_then(|telemetry| telemetry.percent)
                    .or(session.battery_percent);
                if let FlashBatteryVerdict::Low(percent) = flash_battery_check(percent) {
                    self.flash_failed(
                        tf(
                            "Battery {}% is below {}%: charge the controller before flashing",
                            &[&percent, &MIN_FLASH_BATTERY_PERCENT],
                        ),
                        format!(
                            "battery {percent}% below minimum {MIN_FLASH_BATTERY_PERCENT}% for flashing"
                        ),
                    );
                    return;
                }
                if percent.is_none() {
                    self.log(
                        "Battery level unknown: flashing anyway, keep the USB cable connected",
                    );
                }
            }
        }
        let session_is_usb = match self.session.as_ref() {
            Some(session) if session.transport.label() != "USB" => {
                self.flash_failed(
                    t("Install failed: USB connection required. Bluetooth cannot be used for flashing"),
                    "session is not USB",
                );
                return;
            }
            Some(_) => true,
            None => false,
        };
        if !session_is_usb {
            // No custom settings session: the controller may be on stock firmware,
            // in SDP, in the flashloader, or merely unplugged. Detect a locked
            // controller now so the irreversible eFuse requirement is explained
            // before anything starts.
            let mode = probe_firmware_mode();
            self.set_firmware_mode(mode);
            if mode == FirmwareMode::SdpLocked && !image.official {
                self.flash_failed(
                    t("Locked controller (SP/SE Blank): unsigned/custom firmware needs a one-time permanent FIELD_RETURN eFuse unlock. Burning the fuse is done only from this desktop app — follow the unlock guide first, then return here. FR Blank controllers need no unlock, and official signed stock images can be flashed without unlocking"),
                    "controller is locked and the selected image is not a known Google-signed stock image",
                );
                return;
            }
            if mode == FirmwareMode::SdpUnknown && !image.official {
                self.flash_failed(
                    t("Lock state unknown: the controller in update mode reports neither SP/SE Blank nor FR Blank, so unsigned/custom firmware is not installed. Power the controller off fully, re-enter update mode, and check the unlock state again"),
                    "controller lock state is unknown and the selected image is not a known Google-signed stock image",
                );
                return;
            }
        }

        self.log(format!(
            "Firmware install requested · {} · SHA-256 {}",
            image.target(),
            image.sha256
        ));
        if session_is_usb {
            self.set_flash_state(true, t("Preparing controller for update mode…"));
            self.action(OP_SDP, &[]);
            if self.session.is_some() {
                self.set_flash_state(
                    false,
                    t("Could not enter update mode. Keep the controller connected over USB and retry"),
                );
                self.refresh_firmware_mode();
                return;
            }
            self.log("Update mode requested · waiting for SDP / flashloader");
            self.set_flash_state(true, t("Controller is restarting into update mode…"));
        } else {
            self.log("No custom settings session · waiting for manual SDP / flashloader mode");
            self.set_flash_state(
                true,
                t("Waiting for SDP mode. Follow the update-mode steps while the app watches for the controller…"),
            );
        }

        let wait = Duration::from_secs(if session_is_usb { 60 } else { 120 });
        let result = {
            let weak = self.weak.clone();
            let log = self.log.clone();
            let mut last = None;
            crate::flasher::install(&bytes, image.official, wait, &mut |step| {
                // Erase/write counters advance quickly: keep every step in the
                // status line, but log each kind of step only when it changes.
                let text = step.text();
                let kind = std::mem::discriminant(&step);
                let first = last != Some(kind);
                last = Some(kind);
                let log = log.clone();
                post(&weak, move |ui| {
                    if first {
                        push_log(&ui, &log, format!("Firmware: {text}"));
                    }
                    ui.set_flash_status(text.into());
                });
            })
        };
        match result {
            Ok(()) => {
                self.set_flash_state(
                    true,
                    t("Firmware written. Waiting for the controller to restart…"),
                );
                let deadline = Instant::now() + Duration::from_secs(15);
                while Instant::now() < deadline {
                    if !hid::config_targets().map(|t| t.is_empty()).unwrap_or(true) {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(500));
                }
                std::thread::sleep(Duration::from_millis(500));
                self.log(format!(
                    "Firmware written successfully · {}",
                    image.target()
                ));
                self.status(t("Firmware installed · reconnecting"));
                self.target = None;
                self.connect(false);
                self.refresh_firmware_mode();
                if self.session.is_some() {
                    self.set_flash_state(
                        false,
                        t("Firmware installed successfully. Controller restarted and connected"),
                    );
                    self.notify(t("Firmware installed"));
                } else {
                    self.set_flash_state(
                        false,
                        t("Firmware written. Reconnect the controller over USB and click Connect to verify"),
                    );
                    self.notify(t("Firmware written · reconnect controller"));
                }
            }
            Err(err) => {
                self.flash_failed(
                    tf(
                        "Install failed. Reconnect the controller over USB and retry. {}",
                        &[&err],
                    ),
                    err,
                );
                self.refresh_firmware_mode();
            }
        }
    }

    fn sync_macro_draft(&mut self) {
        if let Some(slots) = self
            .session
            .as_ref()
            .and_then(|session| session.macros.as_ref())
        {
            self.macro_draft = slots[usize::from(self.macro_slot)].clone();
        }
    }

    fn publish(&self, connection_changed: bool) {
        let Some(session) = &self.session else {
            post(&self.weak, |ui| {
                ui.set_connected(false);
                ui.set_info_text("".into());
                ui.set_tools_details(t("Connect a controller to see its details").into());
                ui.set_tools_detail_rows(slint::ModelRc::default());
                ui.set_tools_settings(tuning_model(None));
                ui.set_tools_can_calibrate(false);
                ui.set_tools_can_rumble(false);
                ui.set_tools_range_status(-1);
                ui.set_tools_options(-1);
                ui.set_tools_options_supported(0);
                ui.set_tools_console_active(false);
                ui.set_tools_macro_supported(false);
            });
            return;
        };
        let details = session.details();
        let len = session.record_len();
        let tuning = session.tuning;
        let calibration = session.supports(CAP_CALIBRATION);
        let rumble = session.supports(CAP_RUMBLE);
        let range = if session.supports(CAP_RANGE_CALIBRATION) {
            session
                .telemetry
                .map_or(0, |telemetry| i32::from(telemetry.range))
        } else {
            -1
        };
        let options = session.options;
        let macro_supported = session.macros.is_some();
        let macro_slot = i32::from(self.macro_slot);
        let macro_enabled = self.macro_draft.enabled;
        let macro_trigger = self.macro_draft.trigger as i32;
        let macro_steps: Vec<slint::SharedString> = self
            .macro_draft
            .steps
            .iter()
            .enumerate()
            .map(|(index, step)| macro_step_summary(index, step).into())
            .collect();
        let (info, settings) = (session.info, session.settings);
        let how = session.transport.label();
        post(&self.weak, move |ui| {
            if connection_changed {
                show_info(&ui, &info, &settings, how);
            }
            let text = details
                .iter()
                .map(|row| format!("{} · {}", row.label, row.value))
                .collect::<Vec<_>>()
                .join("\n");
            ui.set_tools_details(text.into());
            ui.set_tools_detail_rows(slint::ModelRc::new(slint::VecModel::from(details)));
            if connection_changed {
                ui.set_tools_settings(tuning_model(tuning.as_ref().map(|record| &record[..len])));
            }
            ui.set_tools_can_calibrate(calibration);
            ui.set_tools_can_rumble(rumble);
            ui.set_tools_range_status(range);
            ui.set_tools_options(options.map_or(-1, |options| i32::from(options.value)));
            ui.set_tools_options_supported(
                options.map_or(0, |options| i32::from(options.supported)),
            );
            ui.set_tools_console_active(options.is_some_and(|options| options.console_active));
            ui.set_tools_macro_supported(macro_supported);
            ui.set_tools_macro_slot(macro_slot);
            ui.set_tools_macro_enabled(macro_enabled);
            ui.set_tools_macro_trigger(macro_trigger);
            ui.set_tools_macro_steps(slint::ModelRc::new(slint::VecModel::from(macro_steps)));
        });
    }

    fn targets(&self) -> Vec<(TargetId, String)> {
        self.usb
            .iter()
            .map(|target| {
                (
                    TargetId::Usb(target.path.clone()),
                    tf("{} · {}", &[&t("USB"), &target.description]),
                )
            })
            .chain(self.ble.iter().map(|target| {
                (
                    TargetId::Ble(target.id.clone()),
                    tf("{} · {}", &[&t("Bluetooth"), &target.description]),
                )
            }))
            .collect()
    }

    fn publish_targets(&self) {
        let found = self.targets();
        let selected = match &self.target {
            Some(target) => found
                .iter()
                .position(|(id, _)| id == target)
                .map_or(found.len() + 1, |index| index + 1),
            None => 0,
        };
        let mut choices = vec![t("Automatic")];
        choices.extend(found.into_iter().map(|(_, name)| name));
        if selected == choices.len() {
            choices.push(t("Selected controller unavailable"));
        }
        post(&self.weak, move |ui| {
            ui.set_tools_config_sources(strings(choices));
            ui.set_tools_config_index(selected as i32);
        });
    }

    fn usb_targets(&mut self) {
        match hid::config_targets() {
            Ok(usb) => self.usb = usb,
            Err(err) => {
                self.usb.clear();
                self.log(format!("USB discovery: {err}"));
            }
        }
        self.publish_targets();
    }

    fn disconnect(&mut self, status: &'static str) {
        self.session = None;
        self.calibrating_since = None;
        self.status_msgid = Some(status);
        self.publish(false);
        let text = t(status);
        post(&self.weak, move |ui| ui.set_status_text(text.into()));
    }

    fn connect(&mut self, via_ble: bool) {
        self.session = None;
        self.calibrating_since = None;
        self.publish(false);
        post(&self.weak, move |ui| {
            ui.set_ble_busy(via_ble);
            ui.set_status_text(
                if via_ble {
                    t("Scanning BLE")
                } else {
                    t("Opening USB")
                }
                .into(),
            );
        });
        let result: Result<Session, ConnectError> = if via_ble {
            self.connect_ble()
                .and_then(|transport| Session::inspect(transport).map_err(ConnectError::from))
        } else {
            match self.connect_usb().and_then(Session::inspect) {
                Ok(session) => Ok(session),
                Err(usb_error)
                    if should_fallback_to_ble(
                        self.target.as_ref(),
                        crate::gamepad::xinput_available(),
                    ) =>
                {
                    post(&self.weak, |ui| {
                        ui.set_ble_busy(true);
                        ui.set_status_text(
                            t("Xbox USB detected · opening controller settings").into(),
                        );
                    });
                    self.log(format!("USB settings unavailable, trying the Xbox Bluetooth settings channel: {usb_error}"));
                    self.connect_ble()
                        .and_then(|transport| {
                            Session::inspect(transport).map_err(ConnectError::from)
                        })
                        .map_err(|ble_error| {
                            ConnectError {
                                message: tf(
                                    "USB settings unavailable ({}); Bluetooth settings unavailable ({})",
                                    &[&usb_error, &ble_error.message],
                                ),
                                status: ble_error.status,
                            }
                        })
                }
                Err(err) => Err(ConnectError::from(err)),
            }
        };

        post(&self.weak, |ui| ui.set_ble_busy(false));
        match result {
            Ok(session) => {
                self.status(build_status_text(session.build_status));
                self.log(format!(
                    "Settings connected · {} · {}",
                    session.transport.label(),
                    session.transport.description()
                ));
                if let Some(build) = &session.build {
                    self.log(format!("Firmware build: {}", build.id));
                }
                self.session = Some(session);
                self.sync_macro_draft();
                self.publish(true);
                if !via_ble && crate::gamepad::xinput_available() {
                    post(&self.weak, |ui| {
                        ui.set_status_text(t("Xbox USB · settings via Bluetooth").into())
                    });
                }
            }
            Err(err) => {
                let xbox_usb = !via_ble && crate::gamepad::xinput_available();
                self.disconnect(if xbox_usb {
                    "Xbox USB · settings unavailable"
                } else {
                    "Settings disconnected"
                });
                self.log(format!("Connect: {}", err.message));
                self.notify_error(err.message);
                self.status_key(err.status.unwrap_or(if via_ble {
                    "No controller found over Bluetooth"
                } else if xbox_usb {
                    "Xbox USB input is available. Connect Bluetooth to change profiles or settings"
                } else {
                    "No controller settings connection over USB"
                }));
            }
        }
        self.refresh_firmware_mode();
    }

    fn connect_usb(&mut self) -> Result<Transport, String> {
        self.usb_targets();
        let path = match &self.target {
            Some(TargetId::Usb(path)) => path,
            Some(TargetId::Ble(_)) => {
                return Err(t("Select a USB settings target or use Connect BLE"))
            }
            None => match self.usb.as_slice() {
                [target] => &target.path,
                [] => return Err(t("USB settings interface unavailable")),
                _ => return Err(t("Choose a USB settings target in Tools")),
            },
        };
        hid::Controller::open_selected(Some(path)).map(Transport::Usb)
    }

    fn connect_ble(&mut self) -> Result<Transport, ConnectError> {
        #[allow(unused_mut)] // mutated only on Windows
        let mut paired_error: Option<ConnectError> = None;
        if self.target.is_none() {
            #[cfg(windows)]
            match crate::ble_winrt::WinRtController::open_paired() {
                Ok(controller) => return Ok(Transport::WinRtBle(controller)),
                Err(crate::ble_winrt::OpenPairedError::AccessDenied(msgid)) => {
                    return Err(ConnectError {
                        message: t(msgid),
                        status: Some(msgid),
                    });
                }
                Err(error) => {
                    self.log(format!("Paired Bluetooth settings: {}", error.message()));
                    paired_error = Some(ConnectError {
                        status: matches!(error, crate::ble_winrt::OpenPairedError::Unavailable(_))
                            .then_some("Controller is paired, but its Bluetooth settings link is offline. Reconnect it in Windows Bluetooth and retry"),
                        message: error.message(),
                    });
                }
            }
        }
        self.ble = match ble::config_targets() {
            Ok(targets) => targets,
            Err(error) if paired_error.is_some() => {
                let paired = paired_error.unwrap();
                return Err(ConnectError {
                    message: tf("{}; Bluetooth scan: {}", &[&paired.message, &error]),
                    status: paired.status,
                });
            }
            Err(error) => return Err(ConnectError::from(error)),
        };
        self.publish_targets();
        let target = match &self.target {
            Some(TargetId::Ble(id)) => self
                .ble
                .iter()
                .find(|target| target.id == *id)
                .ok_or_else(|| ConnectError::from(t("Selected BLE controller unavailable")))?,
            Some(TargetId::Usb(_)) => {
                return Err(ConnectError::from(t(
                    "Select a BLE settings target or use Connect USB",
                )))
            }
            None => match self.ble.as_slice() {
                [target] => target,
                [] => {
                    return Err(paired_error.unwrap_or_else(|| {
                        ConnectError::from(t("BLE settings controller not found"))
                    }))
                }
                _ => {
                    return Err(ConnectError::from(t(
                        "Choose a BLE settings target in Tools",
                    )))
                }
            },
        };
        ble::BleController::open_target(target)
            .map(Transport::Ble)
            .map_err(ConnectError::from)
    }

    fn tune(&mut self, changes: &[(u8, u8)]) {
        let result = self
            .session
            .as_mut()
            .ok_or_else(|| t("Connect a controller first"))
            .and_then(|session| session.tune(changes));
        if let Some(session) = &mut self.session {
            session.unapplied_edit = result.is_err();
            if result.is_err() {
                session.read_tuning();
            }
        }
        self.publish_tuning();
        match result {
            Ok(()) => self.status(t("Changes applied. Save settings to keep them")),
            Err(err) => {
                self.log(format!("Live setting: {err}"));
                self.status(err);
            }
        }
    }

    fn range_capturing(&self) -> bool {
        self.session
            .as_ref()
            .and_then(|session| session.telemetry)
            .is_some_and(|telemetry| telemetry.range == 1)
    }

    fn publish_tuning(&self) {
        let Some(session) = &self.session else {
            return;
        };
        let len = session.record_len();
        let confirmed = session.tuning;
        post(&self.weak, move |ui| {
            ui.set_tools_settings(tuning_model(
                confirmed.as_ref().map(|record| &record[..len]),
            ))
        });
    }

    /// Preset or import: every key but the global LED level.
    fn apply_record(&mut self, record: [u8; RECORD_LEN]) {
        let Some(session) = &self.session else {
            return;
        };
        let (Some(current), len) = (session.tuning, session.record_len()) else {
            return;
        };
        let changes: Vec<(u8, u8)> = (1..len)
            .filter(|&index| record[index] != current[index])
            .map(|index| (index as u8, record[index]))
            .collect();
        if changes.is_empty() {
            self.notify(t("These settings are already applied"));
            return;
        }
        self.tune(&changes);
        if self
            .session
            .as_ref()
            .is_some_and(|session| !session.unapplied_edit)
        {
            self.notify(t("Settings applied · Save to keep them"));
        }
    }

    fn copy_to_profile(&mut self, target: u8) {
        let result = self
            .session
            .as_ref()
            .ok_or_else(|| t("Connect a controller first"))
            .and_then(|session| {
                if !session.supports(CAP_RECORD) {
                    return Err(t("This setting is not available on this controller yet. Update the firmware from the Firmware tab"));
                }
                let record = session
                    .tuning
                    .ok_or_else(|| t("Live settings unavailable"))?;
                session.write_record(target, 1, &record[1..])
            });
        let name = PROFILES.get(usize::from(target)).copied().unwrap_or("?");
        match result {
            Ok(_) => {
                self.log(format!("Tuning copied to {name}"));
                self.notify(tf("Copied to {} · Save to keep it", &[&name]));
            }
            Err(err) => {
                self.log(format!("Copy to {name}: {err}"));
                self.notify_error(err);
            }
        }
    }

    fn range_calibration(&mut self, step: u8) {
        let result = self
            .session
            .as_ref()
            .ok_or_else(|| t("Connect a controller first"))
            .and_then(|session| {
                if !session.supports(CAP_RANGE_CALIBRATION) {
                    return Err(t("This firmware does not support the action"));
                }
                let reply = session.transport.command(OP_CALIBRATE, &[step])?;
                Ok(reply.checked_payload()?.first().copied().unwrap_or(0))
            });
        match result {
            Ok(status) => {
                if let Some(session) = &mut self.session {
                    if let Some(telemetry) = &mut session.telemetry {
                        telemetry.range = status;
                    }
                }
                self.status(match (step, status) {
                    (RANGE_START, _) => t(
                        "Move both sticks around their full circle a few times, then press Finish",
                    ),
                    (RANGE_FINISH, 2) => t("Stick range calibrated · Save to keep it"),
                    (RANGE_FORGET, _) => t("Stick range calibration removed · Save to keep it"),
                    (CALIBRATION_RESET, _) => t("Calibration reset · Save to keep it"),
                    _ => t("Stick range calibration cancelled"),
                });
                self.publish(false);
            }
            Err(err) => {
                self.log(format!("Range calibration: {err}"));
                let message = if step == RANGE_FINISH {
                    t("Not enough stick movement recorded. Move both sticks to every edge and try again")
                } else {
                    err
                };
                self.status(message.clone());
                self.notify_error(message);
            }
        }
    }

    fn save_macro(&mut self) {
        let slot = self.macro_slot;
        let draft = self.macro_draft.clone();
        let result = self
            .session
            .as_mut()
            .ok_or_else(|| t("Connect a controller first"))
            .and_then(|session| {
                session.write_macro(slot, &draft)?;
                if let Some(slots) = &mut session.macros {
                    slots[usize::from(slot)] = draft.clone();
                }
                Ok(())
            });
        match result {
            Ok(()) => {
                self.status(tf(
                    "Macro {} saved · {} steps",
                    &[&(slot + 1), &draft.steps.len()],
                ));
                self.publish(false);
            }
            Err(err) => {
                self.status(err);
                self.publish(false);
            }
        }
    }

    fn set_option(&mut self, bit: u8, on: bool) {
        let result = self
            .session
            .as_ref()
            .ok_or_else(|| t("Connect a controller first"))
            .and_then(|session| {
                session
                    .transport
                    .command(OP_SET_OPTIONS, &[bit, if on { bit } else { 0 }])?
                    .checked_payload()
                    .map(|_| session.transport.label() == "USB")
            });
        match result {
            Ok(usb) => {
                self.log(format!(
                    "Option {bit:#04x} {}",
                    if on { "on" } else { "off" }
                ));
                if bit == OPTION_DEBUG {
                    // The controller re-enumerates USB with or without the
                    // serial console: reconnect like after a profile change.
                    self.notify(if on {
                        t("Debug mode on · the controller reconnects with a serial console")
                    } else {
                        t("Debug mode off · the controller reconnects")
                    });
                    if usb {
                        self.reconnect_after_profile_change();
                        return;
                    }
                }
                if let Some(session) = &mut self.session {
                    session.read_options();
                }
                self.publish(false);
            }
            Err(err) => {
                self.log(format!("Option: {err}"));
                self.notify_error(err);
            }
        }
    }

    fn host_log(&mut self, clear: bool) {
        let unsupported = || {
            t("The host packet log is not available on this controller yet. Update the firmware from the Firmware tab")
        };
        let result = self
            .session
            .as_ref()
            .ok_or_else(|| t("Connect a controller first"))
            .and_then(|session| {
                if !session.supports(CAP_HOST_LOG) {
                    return Err(unsupported());
                }
                let fetch = |start: u8| {
                    let reply = session.transport.command(OP_HOST_LOG, &[start])?;
                    if reply.is_unsupported() {
                        Err(unsupported())
                    } else {
                        reply.checked_payload().map(<[u8]>::to_vec)
                    }
                };
                if clear {
                    clear_host_log(fetch).map(|()| None)
                } else {
                    read_host_log(fetch).map(Some)
                }
            });
        match result {
            Ok(Some(log)) => {
                let count = log.entries.len();
                self.log(tf(
                    "Host packet log: {} entries · out {} · bad {}",
                    &[&count, &log.out, &log.bad],
                ));
                // The shared formatter's first line repeats out/bad.
                for line in format_host_log(&log.entries, log.out, log.bad)
                    .lines()
                    .skip(1)
                {
                    self.log(line);
                }
                self.status(tf(
                    "Host packet log: {} entries written to the Log tab",
                    &[&count],
                ));
            }
            Ok(None) => {
                self.log("host packet log: cleared");
                self.status(t("Host packet log cleared"));
            }
            Err(err) => {
                self.log(format!("host packet log: {err}"));
                self.status(err.clone());
                self.notify_error(err);
            }
        }
    }

    /// Undo (`defaults == false`) or reset to defaults, as ordinary live edits.
    fn restore_tuning(&mut self, defaults: bool) {
        let Some(session) = &self.session else {
            return;
        };
        let len = session.record_len();
        let target = if defaults {
            Some(DEFAULT_RECORD)
        } else {
            session.baseline
        };
        let (Some(target), Some(current)) = (target, session.tuning) else {
            return;
        };
        let mut changes: Vec<(u8, u8)> = (0..len)
            .filter(|&index| target[index] != current[index])
            .map(|index| (index as u8, target[index]))
            .collect();
        if changes.is_empty() {
            self.notify(t("Nothing to undo"));
            return;
        }
        // The firmware rejects a trigger minimum at or above the maximum, so
        // raise the maximum first and lower it last.
        if target[4] > current[4] {
            changes.sort_by_key(|&(key, _)| key != 4);
        }
        self.tune(&changes);
        self.notify(if defaults {
            t("Tuning reset to defaults")
        } else {
            t("Changes undone")
        });
    }

    fn action(&mut self, op: u8, arguments: &[u8]) {
        // `action` stays English for the log; `action_text` is for the status.
        let action = match op {
            OP_SET_PROFILE => PROFILES[arguments[0] as usize],
            OP_SAVE => "save",
            OP_RESET => "reset",
            OP_SDP => "update mode",
            OP_CALIBRATE => "calibration",
            _ => "rumble test",
        };
        let action_text = match op {
            OP_SET_PROFILE => PROFILES[arguments[0] as usize].to_owned(),
            OP_SAVE => t("save"),
            OP_RESET => t("reset"),
            OP_SDP => t("update mode"),
            OP_CALIBRATE => t("calibration"),
            _ => t("rumble test"),
        };
        let result = self
            .session
            .as_ref()
            .ok_or_else(|| t("Connect a controller first"))
            .and_then(|session| {
                if (op == OP_CALIBRATE && !session.supports(CAP_CALIBRATION))
                    || (op == OP_TEST_RUMBLE && !session.supports(CAP_RUMBLE))
                {
                    return Err(t("This firmware does not support the action"));
                }
                if op == OP_SAVE && session.unapplied_edit {
                    return Err(t(
                        "Resolve the rejected edit or refresh details before saving",
                    ));
                }
                session
                    .transport
                    .command_with_tag(op, arguments, session.build.is_some())?
                    .checked_payload()?;
                Ok(session.transport.label())
            });
        match result {
            Ok(how) => {
                if op == OP_SAVE {
                    self.log(if how == "BLE" {
                        "save (BLE): OK"
                    } else {
                        "save: OK"
                    });
                    self.status(t("Settings saved to the controller"));
                    self.notify(t("Settings saved to the controller"));
                    if let Some(session) = &mut self.session {
                        session.refresh_tools();
                    }
                    self.publish(false);
                } else {
                    self.log(format!("{action}: OK"));
                }
                match op {
                    OP_SET_PROFILE => {
                        self.reconnect_after_profile_change();
                    }
                    OP_RESET => {
                        self.disconnect("Reset requested · reconnect");
                        self.status_key("Controller reset · reconnect to refresh settings");
                    }
                    OP_SDP => self.disconnect("Update mode requested"),
                    OP_CALIBRATE => {
                        self.calibrating_since = Some(Instant::now());
                        self.status(t("Calibrating · Keep both sticks centered"));
                    }
                    OP_TEST_RUMBLE => self.status(t("Vibration test sent")),
                    _ => {}
                }
            }
            Err(err) => {
                self.log(format!("{action}: {err}"));
                if op == OP_SET_PROFILE {
                    self.status(tf(
                        "Profile response interrupted · checking controller: {}",
                        &[&err],
                    ));
                    self.reconnect_after_profile_change();
                } else {
                    self.status(tf("{}: {}", &[&action_text, &err]));
                }
                if op == OP_SAVE {
                    self.notify_error(t("Save failed"));
                }
            }
        }
    }

    fn handle(&mut self, request: Request) {
        match request {
            Request::ConnectUsb => self.connect(false),
            Request::ConnectBle => self.connect(true),
            Request::Refresh => {
                self.usb_targets();
                if let Some(session) = &mut self.session {
                    match session.transport.settings() {
                        Ok(settings) => {
                            session.settings = settings;
                            session.refresh_tools();
                            self.sync_macro_draft();
                            self.publish(true);
                            self.status(t("Controller details refreshed"));
                        }
                        Err(err) => {
                            self.disconnect("Settings disconnected");
                            self.status(err);
                        }
                    }
                } else {
                    self.status_key("Select a target and connect over USB or BLE");
                }
            }
            Request::SelectTarget(index) => {
                self.target = if index == 0 {
                    None
                } else {
                    let Some((id, _)) = self.targets().into_iter().nth((index - 1) as usize) else {
                        return;
                    };
                    Some(id)
                };
                self.disconnect("Settings target changed");
                self.publish_targets();
                self.status_key("Connect to the selected settings target");
            }
            Request::Profile(profile) => self.action(OP_SET_PROFILE, &[profile]),
            Request::Save => self.action(OP_SAVE, &[]),
            Request::Reset => self.action(OP_RESET, &[]),
            Request::UpdateMode => self.action(OP_SDP, &[]),
            Request::Flash(path) => self.flash_firmware(path),
            Request::Calibrate => self.action(OP_CALIBRATE, &[]),
            Request::RangeCalibration(step) => self.range_calibration(step),
            Request::ApplyRecord(record) => self.apply_record(record),
            Request::CopyToProfile(profile) => self.copy_to_profile(profile),
            Request::SetOption(bit, on) => self.set_option(bit, on),
            Request::MacroSelect(slot) => {
                if usize::from(slot) < MACRO_SLOTS {
                    self.macro_slot = slot;
                    self.sync_macro_draft();
                    self.publish(false);
                }
            }
            Request::MacroSetEnabled(on) => {
                self.macro_draft.enabled = on;
                self.publish(false);
            }
            Request::MacroSetTrigger(mask) => {
                self.macro_draft.trigger = mask & !MACRO_FORBIDDEN_BITS;
                self.publish(false);
            }
            Request::MacroAddStep(step) => {
                if self.macro_draft.steps.len() < MACRO_MAX_STEPS {
                    self.macro_draft.steps.push(step);
                    self.publish(false);
                }
            }
            Request::MacroRemoveStep(index) => {
                if index < self.macro_draft.steps.len() {
                    self.macro_draft.steps.remove(index);
                    self.publish(false);
                }
            }
            Request::MacroClearSteps => {
                self.macro_draft.steps.clear();
                self.publish(false);
            }
            Request::MacroSave => self.save_macro(),
            Request::Rumble(motor) => self.action(OP_TEST_RUMBLE, &[motor]),
            Request::HostLog => self.host_log(false),
            Request::ClearHostLog => self.host_log(true),
            Request::FuseAcknowledged(acknowledged) => {
                self.fuse_acknowledged = acknowledged;
                self.fuse_published.clear();
                self.publish_fuse_checks();
            }
            Request::FuseCheckResult => self.check_fuse_result(),
            Request::FuseBurn => self.burn_fuse(),
            Request::LanguageChanged => {
                self.fuse_published.clear();
                self.publish_fuse_checks();
                self.publish_targets();
                if let Some(session) = &self.session {
                    self.status(build_status_text(session.build_status));
                    self.publish(true);
                } else {
                    self.publish(false);
                    if let Some(msgid) = self.status_msgid {
                        let text = t(msgid);
                        post(&self.weak, move |ui| ui.set_status_text(text.into()));
                    }
                    if let Some(msgid) = self.tools_msgid {
                        let text = t(msgid);
                        post(&self.weak, move |ui| ui.set_tools_status(text.into()));
                    }
                }
            }
            Request::RevertTuning => self.restore_tuning(false),
            Request::DefaultTuning => self.restore_tuning(true),
            Request::Tune(..) => unreachable!("tuning requests are batched by the worker"),
        }
    }

    fn poll(&mut self) {
        if let Some(session) = &mut self.session {
            if let Err(err) = session.poll() {
                self.disconnect("Settings disconnected");
                self.log(format!("Controller disconnected: {err}"));
                self.status_key("Reconnect to refresh settings");
                self.refresh_firmware_mode();
            } else {
                let previous_tuning = session.tuning;
                session.read_tuning();
                let tuning_changed = session.tuning != previous_tuning;
                let calibration = session.telemetry.map(|telemetry| telemetry.calibration);
                if tuning_changed {
                    self.publish_tuning();
                }
                if let Some(started) = self.calibrating_since {
                    if calibration == Some(2) {
                        self.calibrating_since = None;
                        self.status(t("Calibration complete · Save to keep the centers"));
                    } else if started.elapsed() >= Duration::from_secs(10) {
                        self.calibrating_since = None;
                        self.status(t("Calibration result unavailable · Refresh details"));
                    }
                }
                self.publish(false);
            }
        }
    }
}

fn should_fallback_to_ble(target: Option<&TargetId>, has_xinput: bool) -> bool {
    target.is_none() && has_xinput
}

fn drain_tuning(receiver: &Receiver<Request>, first: (u8, u8)) -> (Vec<(u8, u8)>, Option<Request>) {
    let mut changes = vec![first];
    let deadline = Instant::now() + SLIDER_SETTLE;
    while let Ok(message) =
        receiver.recv_timeout(deadline.saturating_duration_since(Instant::now()))
    {
        match message {
            Request::Tune(key, value) => {
                if let Some(index) = changes.iter().position(|&(previous, _)| previous == key) {
                    changes.remove(index);
                }
                changes.push((key, value));
            }
            other => return (changes, Some(other)),
        }
        if Instant::now() >= deadline {
            break;
        }
    }
    (changes, None)
}

fn fuse_checks_text(report: &PreflightReport, serial: Option<&str>) -> String {
    let mut lines = vec![match report.verdict {
        PreflightVerdict::Ready => {
            t("Ready to unlock from this desktop app: every check passes. Burning the fuse is a desktop-only step")
        }
        PreflightVerdict::AlreadyUnlocked => {
            t("Already unlocked (FR Blank): no unlock needed, do not burn again")
        }
        PreflightVerdict::Blocked => {
            t("Not ready to unlock: fix the failed checks below first")
        }
        PreflightVerdict::NotInSdpMode => {
            t("Unlock state unknown: enter SDP update mode to check it")
        }
    }];
    for check in &report.checks {
        if check.status == CheckStatus::NotApplicable {
            continue;
        }
        let mark = match check.status {
            CheckStatus::Pass => "✓",
            CheckStatus::Warn => "!",
            CheckStatus::Fail => "✕",
            CheckStatus::NotApplicable => "–",
        };
        let detail = check.detail.as_deref().unwrap_or_default();
        let text = match (check.id, check.status) {
            (CheckId::InSdpMode, CheckStatus::Pass) => {
                t("Update mode (SDP 1FC9:0135) detected")
            }
            (CheckId::InSdpMode, _) => {
                t("Not in update mode (SDP 1FC9:0135): the lock state cannot be read yet")
            }
            (CheckId::LockState, CheckStatus::Pass) => {
                t("Locked (SP/SE Blank): secure boot is on")
            }
            (CheckId::LockState, _) if report.state == UnlockState::Unknown => {
                t("Lock state unknown: the SDP name matches neither SP/SE Blank nor FR Blank")
            }
            (CheckId::LockState, _) => {
                t("Unlocked (FR Blank): FIELD_RETURN is already burned")
            }
            (CheckId::Serial, CheckStatus::Pass) => tf(
                "Serial prefix {} is not an engineering sample (91–94)",
                &[&detail],
            ),
            (CheckId::Serial, _) if classify_serial(serial) == SerialVerdict::Forbidden => tf(
                "Serial prefix {} is an engineering sample (91–94): never unlock this controller",
                &[&detail],
            ),
            (CheckId::Serial, _) => {
                t("Serial could not be read: check the label — 91–94 engineering samples must never be unlocked")
            }
            (CheckId::Battery, CheckStatus::Pass) => {
                tf("Battery {}%", &[&detail])
            }
            (CheckId::Battery, CheckStatus::Warn) if !detail.is_empty() => tf(
                "Battery {}% but charging: keep the USB cable connected",
                &[&detail],
            ),
            (CheckId::Battery, CheckStatus::Warn) => {
                t("Battery level unknown in update mode: charge the controller before unlocking")
            }
            (CheckId::Battery, _) => tf(
                "Battery {}% is below {}%: charge the controller before unlocking",
                &[&detail, &MIN_BATTERY_PERCENT],
            ),
            (CheckId::IrreversibilityAcknowledged, CheckStatus::Pass) => {
                t("Irreversibility confirmed")
            }
            (CheckId::IrreversibilityAcknowledged, _) => {
                t("Confirm below that the unlock is one-time and irreversible")
            }
        };
        lines.push(format!("{mark} {text}"));
    }
    lines.join("\n")
}

/// Only `FR Blank` in SDP confirms the unlock.
fn fuse_post_check_text(verdict: PostCheck) -> String {
    match verdict {
        PostCheck::ConfirmedUnlocked => t(
            "Unlock confirmed: the controller now reports FR Blank in update mode. No further unlock is needed",
        ),
        PostCheck::StillLocked => t(
            "Still locked: the controller reports SP/SE Blank in update mode, so the unlock did not take. You can retry the desktop unlock step; checking damaged nothing",
        ),
        PostCheck::UnknownState => t(
            "Result unknown: the controller is in update mode, but its name matches neither SP/SE Blank nor FR Blank. Power it off fully, re-enter update mode, and check again",
        ),
        PostCheck::NotReconnectedInSdp => t(
            "Not reconnected in update mode: no controller was found in SDP. Reconnect the same controller in update mode (SDP), then check again",
        ),
        PostCheck::DifferentController => t(
            "Different controller: the serial number does not match the controller checked before the unlock, so this result says nothing about it. Reconnect the original controller in update mode and check again",
        ),
    }
}

fn probe_firmware_mode() -> FirmwareMode {
    FirmwareMode::from_key(crate::flasher::probe_mode())
}

pub fn spawn(weak: slint::Weak<AppWindow>, log: Log) -> Sender<Request> {
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let mut worker = Worker {
            weak,
            log,
            session: None,
            usb: Vec::new(),
            ble: Vec::new(),
            target: None,
            calibrating_since: None,
            firmware_mode: FirmwareMode::None,
            fuse_device: None,
            fuse_serial: None,
            fuse_battery_percent: None,
            fuse_charging: None,
            fuse_acknowledged: false,
            fuse_state: UnlockState::Unknown,
            fuse_serial_before: None,
            fuse_post_check: None,
            fuse_published: String::new(),
            status_msgid: None,
            tools_msgid: None,
            macro_slot: 0,
            macro_draft: MacroSlot::default(),
        };
        let mut pending = None;
        let mut last_poll = Instant::now();
        let mut last_probe = Instant::now() - Duration::from_secs(10);
        loop {
            let interval = if worker.session.is_none() {
                Duration::from_secs(2)
            } else if worker.calibrating_since.is_some() || worker.range_capturing() {
                Duration::from_secs(1)
            } else {
                POLL_INTERVAL
            };
            let request = match pending.take().map_or_else(
                || receiver.recv_timeout(interval.saturating_sub(last_poll.elapsed())),
                Ok,
            ) {
                Ok(request) => request,
                Err(RecvTimeoutError::Timeout) => {
                    worker.poll();
                    last_poll = Instant::now();
                    if worker.session.is_none() && last_probe.elapsed() >= Duration::from_secs(2) {
                        worker.refresh_firmware_mode();
                        last_probe = Instant::now();
                    }
                    continue;
                }
                Err(RecvTimeoutError::Disconnected) => break,
            };
            if let Request::Tune(key, value) = request {
                let (changes, next) = drain_tuning(&receiver, (key, value));
                worker.tune(&changes);
                pending = next;
            } else {
                worker.handle(request);
            }
            if last_poll.elapsed() >= interval {
                worker.poll();
                last_poll = Instant::now();
            }
            if worker.session.is_none() && last_probe.elapsed() >= Duration::from_secs(2) {
                worker.refresh_firmware_mode();
                last_probe = Instant::now();
            }
        }
    });
    sender
}

#[cfg(test)]
#[path = "../tests/unit/device_tools.rs"]
mod tests;

/// Canonical macro button names (the remap order), for step summaries.
fn macro_button_name(index: usize) -> String {
    match index {
        8 => t("Menu"),
        9 => t("Options"),
        11 => t("D-pad up"),
        12 => t("D-pad down"),
        13 => t("D-pad left"),
        14 => t("D-pad right"),
        15 => t("Capture"),
        _ => [
            "A",
            "B",
            "X",
            "Y",
            "L1",
            "R1",
            "L3",
            "R3",
            "",
            "",
            "Stadia",
            "",
            "",
            "",
            "",
            "",
            "Assistant",
        ][index]
            .to_owned(),
    }
}

fn macro_step_summary(index: usize, step: &MacroStep) -> String {
    let mut parts: Vec<String> = (0..MACRO_BUTTONS)
        .filter(|&i| step.buttons & (1 << i) != 0)
        .map(macro_button_name)
        .collect();
    if step.lx != 0 || step.ly != 0 {
        parts.push(format!("L({},{})", step.lx, step.ly));
    }
    if step.rx != 0 || step.ry != 0 {
        parts.push(format!("R({},{})", step.rx, step.ry));
    }
    if step.lt != 0 {
        parts.push(format!("LT {}%", step.lt));
    }
    if step.rt != 0 {
        parts.push(format!("RT {}%", step.rt));
    }
    if parts.is_empty() {
        parts.push(t("Wait"));
    }
    format!(
        "{}. {} · {} ms",
        index + 1,
        parts.join(" + "),
        step.duration_ms
    )
}
