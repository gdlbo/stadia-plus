mod fuse_ui;
mod session;
mod worker;
mod worker_flash;
mod worker_tuning;

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

#[cfg(test)]
use stadia_core::fuse_checks::PostCheck;
use stadia_core::fuse_checks::UnlockState;

use crate::i18n::t;
use crate::protocol::*;

use super::{post, push_log, show_info, strings, tuning_model, AppWindow, ControllerDetail, Log};

#[cfg(test)]
use fuse_ui::fuse_post_check_text;
use worker::Worker;
#[cfg(test)]
use worker::{should_fallback_to_ble, should_retry_ble_after_profile_change, TargetId};
use worker_flash::FirmwareMode;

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
    RefreshFirmwareMode,
    RestartNormally,
    Flash {
        image: PathBuf,
        files: crate::flasher::FlashloaderFiles,
    },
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

#[cfg(test)]
#[path = "../../tests/unit/device_tools.rs"]
mod tests;
