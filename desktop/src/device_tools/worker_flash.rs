use std::path::PathBuf;
use std::time::{Duration, Instant};

use stadia_core::fuse_checks::{
    flash_battery_check, FlashBatteryVerdict, MIN_FLASH_BATTERY_PERCENT,
};

use crate::hid;
use crate::i18n::{t, tf};
use crate::protocol::status_message;

use super::session::Transport;
use super::worker::Worker;
use super::{post, push_log};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum FirmwareMode {
    CustomUsb,
    CustomBle,
    WaitingForUpdateMode,
    Restarting,
    UsbDetected,
    SdpUnlocked,
    SdpLocked,
    SdpUnknown,
    Flashloader,
    Stock,
    Bootloader,
    None,
}

impl FirmwareMode {
    pub(super) fn key(self) -> &'static str {
        match self {
            Self::CustomUsb => "custom_usb",
            Self::CustomBle => "custom_ble",
            Self::WaitingForUpdateMode => "waiting_for_update_mode",
            Self::Restarting => "restarting",
            Self::UsbDetected => "usb_detected",
            Self::SdpUnlocked => "sdp_unlocked",
            Self::SdpLocked => "sdp_locked",
            Self::SdpUnknown => "sdp_unknown",
            Self::Flashloader => "flashloader",
            Self::Stock => "stock",
            Self::Bootloader => "bootloader",
            Self::None => "none",
        }
    }

    pub(super) fn from_key(value: &str) -> Self {
        match value.trim() {
            "sdp_unlocked" => Self::SdpUnlocked,
            "sdp_locked" => Self::SdpLocked,
            "sdp_unknown" => Self::SdpUnknown,
            "flashloader" => Self::Flashloader,
            "stock" => Self::Stock,
            "usb_detected" => Self::UsbDetected,
            "bootloader" => Self::Bootloader,
            _ => Self::None,
        }
    }
}

pub(super) fn probe_firmware_mode() -> FirmwareMode {
    FirmwareMode::from_key(crate::flasher::probe_mode())
}

impl Worker {
    pub(super) fn set_flash_state(&self, busy: bool, status: impl Into<String>) {
        let status = status.into();
        post(&self.weak, move |ui| {
            ui.set_flash_busy(busy);
            ui.set_flash_status(status.into());
        });
    }

    pub(super) fn set_firmware_mode(&mut self, mode: FirmwareMode) {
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

    pub(super) fn flash_firmware(
        &mut self,
        path: PathBuf,
        files: crate::flasher::FlashloaderFiles,
    ) {
        let Some(bundle) = files.as_refs() else {
            self.flash_failed(
                t("Install failed: choose all 3 flashloader files first"),
                "flashloader files incomplete",
            );
            return;
        };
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
            if let Err(err) = self.enter_usb_update_mode() {
                self.flash_failed(tf("Install failed: {}", &[&err]), err);
                self.refresh_firmware_mode();
                return;
            }
        } else {
            self.log("No custom settings session · waiting for manual SDP / flashloader mode");
            self.set_flash_state(
                true,
                t("Waiting for SDP mode. Follow the update-mode steps while the app watches for the controller…"),
            );
        }

        let wait = Duration::from_secs(if session_is_usb { 60 } else { 120 });
        let mut firmware_mode = self.firmware_mode;
        let result = {
            let weak = self.weak.clone();
            let log = self.log.clone();
            let mut last = None;
            crate::flasher::install(&bytes, image.official, bundle, wait, &mut |step| {
                // Erase/write counters advance quickly: keep every step in the
                // status line, but log each kind of step only when it changes.
                let text = step.text();
                let fraction = step.fraction();
                use crate::flasher::Progress;
                let mode = match step {
                    Progress::UnlockedController => Some(FirmwareMode::SdpUnlocked),
                    Progress::LockedOfficialImage => Some(FirmwareMode::SdpLocked),
                    Progress::UnknownStateOfficialImage => Some(FirmwareMode::SdpUnknown),
                    Progress::FlashloaderReady => Some(FirmwareMode::Flashloader),
                    _ => None,
                };
                if let Some(mode) = mode {
                    firmware_mode = mode;
                }
                let kind = std::mem::discriminant(&step);
                let first = last != Some(kind);
                last = Some(kind);
                let log = log.clone();
                post(&weak, move |ui| {
                    if first {
                        push_log(&ui, &log, format!("Firmware: {text}"));
                    }
                    ui.set_flash_status(text.into());
                    if let Some(mode) = mode {
                        ui.set_firmware_mode(mode.key().into());
                    }
                    if let Some(fraction) = fraction {
                        ui.set_flash_progress(fraction.min(0.95));
                    }
                });
            })
        };
        self.firmware_mode = firmware_mode;
        match result {
            Ok(()) => {
                post(&self.weak, |ui| ui.set_flash_progress(1.0));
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

    pub(super) fn enter_usb_update_mode(&mut self) -> Result<(), String> {
        let Some(Transport::Usb(controller)) =
            self.session.as_ref().map(|session| &session.transport)
        else {
            return Err(t("USB not connected"));
        };
        self.set_flash_state(true, t("Preparing controller for update mode…"));
        match controller.enter_sdp()? {
            Some(0) => self.log("Controller acknowledged the update mode request"),
            Some(status) => return Err(status_message(status)),
            None => self.log("No reply to update mode request · checking USB"),
        }
        self.disconnect("Update mode requested");
        self.set_firmware_mode(FirmwareMode::WaitingForUpdateMode);
        self.set_flash_state(true, t("Waiting for the controller in update mode…"));
        Ok(())
    }

    pub(super) fn finish_mode_action(&mut self, result: Result<(), String>, success: &str) {
        self.refresh_firmware_mode();
        let message = match result {
            Ok(()) => t(success),
            Err(err) => {
                self.notify_error(err.clone());
                err
            }
        };
        self.log(message.clone());
        self.set_flash_state(false, message);
        post(&self.weak, |ui| ui.set_mode_action_busy(false));
    }

    pub(super) fn restart_normally(&mut self) {
        post(&self.weak, |ui| ui.set_mode_action_busy(true));
        self.set_firmware_mode(FirmwareMode::Restarting);
        self.set_flash_state(true, t("Restarting the controller…"));
        let result = crate::flasher::restart_normally();
        if result.is_ok() {
            let deadline = Instant::now() + Duration::from_secs(10);
            while Instant::now() < deadline {
                if hid::config_targets().is_ok_and(|targets| !targets.is_empty()) {
                    self.target = None;
                    self.connect(false);
                    break;
                }
                if probe_firmware_mode() == FirmwareMode::Stock {
                    break;
                }
                std::thread::sleep(Duration::from_millis(250));
            }
        }
        self.finish_mode_action(result, "Restart requested");
    }
}
