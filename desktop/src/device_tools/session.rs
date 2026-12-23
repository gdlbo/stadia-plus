use crate::i18n::{t, tf};
use crate::protocol::*;
use crate::{ble, hid};

use super::ControllerDetail;

pub(super) enum Transport {
    Usb(hid::Controller),
    Ble(ble::BleController),
    #[cfg(windows)]
    WinRtBle(crate::ble_winrt::WinRtController),
}

impl Transport {
    pub(super) fn command(&self, op: u8, payload: &[u8]) -> Result<Response, String> {
        self.command_with_tag(op, payload, false)
    }

    pub(super) fn command_with_tag(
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

    pub(super) fn label(&self) -> &'static str {
        match self {
            Self::Usb(_) => "USB",
            Self::Ble(_) => "Bluetooth",
            #[cfg(windows)]
            Self::WinRtBle(_) => "Bluetooth",
        }
    }

    pub(super) fn description(&self) -> &str {
        match self {
            Self::Usb(controller) => controller.description(),
            Self::Ble(controller) => controller.description(),
            #[cfg(windows)]
            Self::WinRtBle(controller) => controller.description(),
        }
    }

    pub(super) fn info(&self) -> Result<Info, String> {
        match self {
            Self::Usb(controller) => controller.info(),
            Self::Ble(controller) => controller.info(),
            #[cfg(windows)]
            Self::WinRtBle(controller) => controller.info(),
        }
    }

    pub(super) fn settings(&self) -> Result<Settings, String> {
        match self {
            Self::Usb(controller) => controller.settings(),
            Self::Ble(controller) => controller.settings(),
            #[cfg(windows)]
            Self::WinRtBle(controller) => controller.settings(),
        }
    }

    pub(super) fn serial(&self) -> Option<&str> {
        match self {
            Self::Usb(controller) => controller.serial(),
            Self::Ble(_) => None,
            #[cfg(windows)]
            Self::WinRtBle(_) => None,
        }
    }

    pub(super) fn battery_percent(&self) -> Option<u8> {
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
pub(super) fn build_status_text(status: &str) -> String {
    match status {
        "This controller supports profile changes" => t("This controller supports profile changes"),
        "Controller settings are ready" => t("Controller settings are ready"),
        "Only profile settings could be read" => t("Only profile settings could be read"),
        other => other.to_owned(),
    }
}

pub(super) struct Session {
    pub(super) transport: Transport,
    pub(super) info: Info,
    pub(super) settings: Settings,
    pub(super) build: Option<BuildInfo>,
    pub(super) build_status: &'static str,
    /// The edited profile's record. Without CAP_RECORD only the first
    /// TUNING_LEN keys are real; the rest are the firmware's defaults.
    pub(super) tuning: Option<[u8; RECORD_LEN]>,
    /// Tuning as last read from the controller (connect or save): the Undo target.
    pub(super) baseline: Option<[u8; RECORD_LEN]>,
    pub(super) options: Option<Options>,
    pub(super) macros: Option<[MacroSlot; MACRO_SLOTS]>,
    pub(super) diagnostics: Option<[u8; 6]>,
    pub(super) telemetry: Option<Telemetry>,
    pub(super) battery_percent: Option<u8>,
    pub(super) unapplied_edit: bool,
}

impl Session {
    pub(super) fn inspect(transport: Transport) -> Result<Self, String> {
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

    pub(super) fn supports(&self, capability: u16) -> bool {
        self.build
            .as_ref()
            .is_some_and(|build| build.supports(capability))
    }

    /// Keys the firmware accepts: v2 needs CAP_TUNING_V2, v1 needs CAP_RECORD.
    pub(super) fn record_len(&self) -> usize {
        if self.supports(CAP_TUNING_V2) {
            RECORD_LEN
        } else if self.supports(CAP_RECORD) {
            LEGACY_RECORD_LEN
        } else {
            TUNING_LEN
        }
    }

    pub(super) fn read_options(&mut self) {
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

    pub(super) fn write_macro(&self, slot: u8, value: &MacroSlot) -> Result<(), String> {
        if !value.valid() {
            return Err(t("This macro cannot be saved: check the trigger and steps"));
        }
        for payload in macro_write_payloads(slot, &value.encode()) {
            let reply = self.transport.command(OP_SET_MACRO, &payload)?;
            reply.checked_payload()?;
        }
        Ok(())
    }

    pub(super) fn refresh_tools(&mut self) {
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
        let op = if self.supports(CAP_TUNING_V2) {
            OP_GET_PROFILE_RECORD_V2
        } else {
            OP_GET_PROFILE_RECORD
        };
        let reply = self.transport.command(op, &[profile]).ok()?;
        let (confirmed, record) = parse_record(reply.checked_payload().ok()?)?;
        (confirmed == profile).then_some(record)
    }

    pub(super) fn read_tuning(&mut self) {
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

    pub(super) fn poll(&mut self) -> Result<(), String> {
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

    pub(super) fn details(&self) -> Vec<ControllerDetail> {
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
    pub(super) fn write_record(
        &self,
        profile: u8,
        first: usize,
        values: &[u8],
    ) -> Result<[u8; RECORD_LEN], String> {
        let op = if self.supports(CAP_TUNING_V2) {
            OP_SET_PROFILE_RECORD_V2
        } else {
            OP_SET_PROFILE_RECORD
        };
        let reply = self
            .transport
            .command(op, &record_write(profile, first, values))?;
        let (confirmed, record) =
            parse_record(reply.checked_payload()?).ok_or_else(|| t("Invalid settings readback"))?;
        if confirmed != profile {
            return Err(t("Controller confirmed a different profile"));
        }
        Ok(record)
    }

    pub(super) fn tune(&mut self, changes: &[(u8, u8)]) -> Result<(), String> {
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
