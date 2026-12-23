use std::path::PathBuf;
use std::time::{Duration, Instant};

use stadia_core::fuse_checks::{
    flash_battery_check, FlashBatteryVerdict, ObservedDevice, PostCheck, UnlockState,
    MIN_FLASH_BATTERY_PERCENT,
};

use crate::i18n::{t, tf};
use crate::protocol::*;
use crate::{ble, hid};

use super::session::{build_status_text, Session, Transport};
use super::{
    macro_step_summary, post, push_log, show_info, strings, tuning_model, AppWindow, Log, Request,
};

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

#[derive(Clone, PartialEq, Eq)]
pub(super) enum TargetId {
    Usb(std::ffi::CString),
    Ble(String),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum FirmwareMode {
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

pub(super) struct Worker {
    pub(super) weak: slint::Weak<AppWindow>,
    pub(super) log: Log,
    pub(super) session: Option<Session>,
    pub(super) usb: Vec<hid::ConfigTarget>,
    pub(super) ble: Vec<ble::ConfigTarget>,
    pub(super) target: Option<TargetId>,
    pub(super) calibrating_since: Option<Instant>,
    pub(super) firmware_mode: FirmwareMode,
    /// FIELD_RETURN unlock checks: last observed device and the inputs
    /// SDP itself cannot provide (serial/battery read before update
    /// mode), plus the irreversibility confirmation.
    pub(super) fuse_device: Option<ObservedDevice>,
    pub(super) fuse_serial: Option<String>,
    pub(super) fuse_battery_percent: Option<u8>,
    pub(super) fuse_charging: Option<bool>,
    pub(super) fuse_acknowledged: bool,
    pub(super) fuse_state: UnlockState,
    /// Serial of the controller as last seen locked/unknown (or running
    /// firmware before SDP): the baseline a post-check compares against,
    /// so an FR Blank controller with a different serial cannot confirm
    /// the unlock of the one that was checked. Not updated while the
    /// state reads unlocked.
    pub(super) fuse_serial_before: Option<String>,
    /// Verdict of the last explicit result check, if any. Kept as the
    /// enum so a language switch re-renders its text.
    pub(super) fuse_post_check: Option<PostCheck>,
    /// Last published checklist text, so the 2 s probe does not repaint
    /// the UI when nothing changed.
    pub(super) fuse_published: String,
    /// Msgids of the last static status texts, so a language switch can
    /// re-render them (notably after a failed connect, when there is no
    /// session to republish from). Dynamic texts clear the key.
    pub(super) status_msgid: Option<&'static str>,
    pub(super) tools_msgid: Option<&'static str>,
    pub(super) macro_slot: u8,
    pub(super) macro_draft: MacroSlot,
}

impl Worker {
    pub(super) fn status(&mut self, text: impl Into<String>) {
        self.tools_msgid = None;
        let text = text.into();
        post(&self.weak, move |ui| ui.set_tools_status(text.into()));
    }

    /// Remembered for language switches.
    pub(super) fn status_key(&mut self, msgid: &'static str) {
        self.tools_msgid = Some(msgid);
        let text = t(msgid);
        post(&self.weak, move |ui| ui.set_tools_status(text.into()));
    }

    pub(super) fn log(&self, text: impl Into<String>) {
        let text = text.into();
        let log = self.log.clone();
        post(&self.weak, move |ui| push_log(&ui, &log, text));
    }

    pub(super) fn notify(&self, text: impl Into<String>) {
        let text = text.into();
        post(&self.weak, move |ui| {
            ui.invoke_show_notification(text.into())
        });
    }

    /// Short error toast; the full detail goes to the log and status line.
    pub(super) fn notify_error(&self, text: impl Into<String>) {
        let text = text.into();
        post(&self.weak, move |ui| {
            ui.invoke_show_error_notification(text.into())
        });
    }

    pub(super) fn reconnect_after_profile_change(&mut self) {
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

    pub(super) fn refresh_firmware_mode(&mut self) {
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

    pub(super) fn publish(&self, connection_changed: bool) {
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
                ui.set_tools_socd_supported(false);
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
        let socd_supported = session.supports(CAP_TUNING_V2);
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
            ui.set_tools_socd_supported(socd_supported);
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

    pub(super) fn action(&mut self, op: u8, arguments: &[u8]) {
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

    pub(super) fn handle(&mut self, request: Request) {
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

    pub(super) fn poll(&mut self) {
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

pub(super) fn should_fallback_to_ble(target: Option<&TargetId>, has_xinput: bool) -> bool {
    target.is_none() && has_xinput
}

fn probe_firmware_mode() -> FirmwareMode {
    FirmwareMode::from_key(crate::flasher::probe_mode())
}
