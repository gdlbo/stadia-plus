use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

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
    Calibrate,
    Rumble(u8),
    /// UI language changed: republish translated models and status.
    LanguageChanged,
}

/// Connection failure plus whether a paired controller exists but its
/// Bluetooth settings link is offline. Matched structurally, never by
/// comparing (localized) message text.
struct ConnectError {
    message: String,
    paired_unavailable: bool,
}

impl From<String> for ConnectError {
    fn from(message: String) -> Self {
        Self {
            message,
            paired_unavailable: false,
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

    fn battery_percent(&self) -> Option<u8> {
        match self {
            Self::Usb(_) => None,
            Self::Ble(controller) => controller.battery_percent(),
            #[cfg(windows)]
            Self::WinRtBle(_) => None,
        }
    }
}

/// Build status for display. The stored status stays the English key so a
/// language switch can re-render it.
fn build_status_text(status: &str) -> String {
    match status {
        "This controller supports profile changes." => {
            t("This controller supports profile changes.")
        }
        "Controller settings are ready." => t("Controller settings are ready."),
        "Only profile settings could be read." => t("Only profile settings could be read."),
        other => other.to_owned(),
    }
}

struct Session {
    transport: Transport,
    info: Info,
    settings: Settings,
    build: Option<BuildInfo>,
    build_status: &'static str,
    tuning: Option<[u8; TUNING_LEN]>,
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
                (None, "This controller supports profile changes.")
            }
            Ok(reply) => match reply.checked_payload().ok().and_then(BuildInfo::parse) {
                Some(build) => (Some(build), "Controller settings are ready."),
                None => (None, "Only profile settings could be read."),
            },
            Err(_) => (None, "Only profile settings could be read."),
        };
        let mut session = Self {
            transport,
            info,
            settings,
            build,
            build_status,
            tuning: None,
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

    fn refresh_tools(&mut self) {
        self.read_tuning();
        if self.tuning.is_some() {
            self.unapplied_edit = false;
        }
        self.diagnostics = self
            .transport
            .command(OP_NVM_DIAGNOSTICS, &[])
            .ok()
            .and_then(|reply| reply.checked_payload().ok()?.get(..6)?.try_into().ok());
        let _ = self.poll();
    }

    fn read_tuning(&mut self) {
        if self.supports(CAP_TUNING) {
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
        let mut battery =
            percent.map_or_else(|| t("Unavailable"), |percent| format!("{percent}%"));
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
        [
            (t("Connection"), crate::gamepad::transport_text(connection)),
            (t("Device"), name.to_owned()),
            (t("Firmware"), firmware),
            (t("Profile"), active),
            (t("Saved settings"), saved),
            (t("Battery"), battery),
        ]
        .into_iter()
        .chain(calibration.map(|value| (t("Stick health"), value)))
        .map(|(label, value)| ControllerDetail {
            label: label.into(),
            value: value.into(),
        })
        .collect()
    }

    fn tune(&mut self, changes: &[(u8, u8)]) -> Result<(), String> {
        let mut confirmed = self.tuning.ok_or_else(|| t("Live settings unavailable"))?;
        let profile = self.settings.ui_profile_index();
        for &(key, value) in changes {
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
            confirmed =
                parse_tuning(record).ok_or_else(|| t("Invalid settings readback"))?;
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
    /// Msgids of the last static status texts, so a language switch can
    /// re-render them (notably after a failed connect, when there is no
    /// session to republish from). Dynamic texts clear the key.
    status_msgid: Option<&'static str>,
    tools_msgid: Option<&'static str>,
}

impl Worker {
    fn status(&mut self, text: impl Into<String>) {
        self.tools_msgid = None;
        let text = text.into();
        post(&self.weak, move |ui| ui.set_tools_status(text.into()));
    }

    /// Tools status from a static msgid; remembered for language switches.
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
        let mode = if let Some(session) = self.session.as_ref() {
            if session.transport.label() == "USB" {
                FirmwareMode::CustomUsb
            } else {
                FirmwareMode::CustomBle
            }
        } else {
            probe_firmware_mode()
        };
        self.set_firmware_mode(mode);
    }

    fn flash_failed(&mut self, status: impl Into<String>, detail: impl Into<String>) {
        let status = status.into();
        let detail = detail.into();
        self.log(format!("Firmware install failed: {detail}"));
        self.notify_error(t("Firmware install failed"));
        self.status(t("Firmware install failed"));
        self.set_flash_state(false, status);
    }

    /// Flash the selected image entirely on Windows: vendor HID enters SDP,
    /// then `flash_win.py` uses WinUSB/HID and hidapi (no WSL or usbipd).
    fn flash_firmware(&mut self, path: PathBuf) {
        let image = match crate::tools_data::validate_flash_image(&path) {
            Ok(image) => image,
            Err(err) => {
                let message = err.to_string();
                self.flash_failed(tf("Install failed: {}", &[&message]), message);
                return;
            }
        };
        let Some(helper) = find_flash_helper() else {
            self.flash_failed(
                t("Install failed: firmware helper was not found. Build the app inside the repository (firmware/tools/flash_win.py is required)."),
                "firmware/tools/flash_win.py not found near the executable or working directory",
            );
            return;
        };
        let session_is_usb = match self.session.as_ref() {
            Some(session) if session.transport.label() != "USB" => {
                self.flash_failed(
                    t("Install failed: USB connection required. Bluetooth cannot be used for flashing."),
                    "session is not USB",
                );
                return;
            }
            Some(_) => true,
            None => false,
        };
        if !session_is_usb {
            // No custom settings session: the controller may be on stock firmware,
            // in SDP, in the flashloader, or merely unplugged. The helper will
            // wait for SDP/flashloader; detect a locked controller now so we can
            // explain the irreversible eFuse requirement before starting.
            let mode = probe_firmware_mode();
            self.set_firmware_mode(mode);
            if mode == FirmwareMode::SdpLocked && !image.official {
                self.flash_failed(
                    t("Locked controller (SP/SE Blank): unsigned/custom firmware needs a one-time permanent FIELD_RETURN eFuse unlock. This app does not burn fuses — use a trusted fuse tool first, then return here. FR Blank controllers need no unlock, and official signed stock images can be flashed without unlocking."),
                    "controller is locked and the selected image is not a known Google-signed stock image",
                );
                return;
            }
        }
        let python = flash_python();
        match Command::new(&python)
            .arg(&helper)
            .arg("--self-test")
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .output()
        {
            Ok(output) if output.status.success() => {}
            Ok(output) => {
                let err = String::from_utf8_lossy(&output.stderr).trim().to_string();
                self.flash_failed(
                    tf(
                        "Install failed: Windows flash dependencies are unavailable. {}",
                        &[&err],
                    ),
                    format!("helper self-test failed: {err}"),
                );
                return;
            }
            Err(err) => {
                self.flash_failed(
                    tf(
                        "Install failed: Python could not be started ({}). Install Python 3 with pyusb and hidapi.",
                        &[&err],
                    ),
                    format!("python launch failed: {err}"),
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
                    t("Could not enter update mode. Keep the controller connected over USB and retry."),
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

        let mut cmd = Command::new(&python);
        cmd.arg("-u")
            .arg(&helper)
            .arg(&path)
            .arg("--wait")
            .arg(if session_is_usb { "60" } else { "120" })
            .current_dir(helper.parent().unwrap_or(Path::new(".")))
            .env("PYTHONUNBUFFERED", "1")
            .env("PYTHONIOENCODING", "utf-8")
            .env("PYTHONUTF8", "1")
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        let mut child = match cmd.spawn() {
            Ok(child) => child,
            Err(err) => {
                self.flash_failed(
                    tf("Install failed: could not start the flash helper: {}", &[&err]),
                    format!("helper launch failed: {err}"),
                );
                return;
            }
        };
        let stdout = child.stdout.take().expect("piped stdout");
        let stderr = child.stderr.take().expect("piped stderr");
        let err_weak = self.weak.clone();
        let err_log = self.log.clone();
        let stderr_handle = std::thread::spawn(move || {
            let mut last = String::new();
            read_helper_lines(BufReader::new(stderr), |line| {
                last = line.clone();
                let log = err_log.clone();
                post(&err_weak, move |ui| {
                    push_log(&ui, &log, format!("Firmware helper: {line}"));
                    ui.set_flash_status(line.into());
                });
            });
            last
        });
        let mut last_line = String::new();
        read_helper_lines(BufReader::new(stdout), |line| {
            last_line = line.clone();
            self.log(format!("Firmware helper: {line}"));
            self.set_flash_state(true, line);
        });
        let exit = child.wait();
        let last_error = stderr_handle.join().unwrap_or_default();
        match exit {
            Ok(status) if status.success() => {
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
                        t("Firmware installed successfully. Controller restarted and connected."),
                    );
                    self.notify(t("Firmware installed"));
                } else {
                    self.set_flash_state(
                        false,
                        t("Firmware written. Reconnect the controller over USB and click Connect to verify."),
                    );
                    self.notify(t("Firmware written · reconnect controller"));
                }
            }
            Ok(status) => {
                let detail = if last_error.is_empty() {
                    last_line
                } else {
                    last_error
                };
                self.flash_failed(
                    tf(
                        "Install failed. Reconnect the controller over USB and retry. {}",
                        &[&detail],
                    ),
                    format!("helper exit {status}: {detail}"),
                );
                self.refresh_firmware_mode();
            }
            Err(err) => {
                self.flash_failed(
                    tf("Install failed while waiting for the helper: {}", &[&err]),
                    err.to_string(),
                );
                self.refresh_firmware_mode();
            }
        }
    }

    fn publish(&self, connection_changed: bool) {
        let Some(session) = &self.session else {
            post(&self.weak, |ui| {
                ui.set_connected(false);
                ui.set_info_text("".into());
                ui.set_tools_details(t("Connect a controller to see its details.").into());
                ui.set_tools_detail_rows(slint::ModelRc::default());
                ui.set_tools_settings(tuning_model(None));
                ui.set_tools_can_calibrate(false);
                ui.set_tools_can_rumble(false);
            });
            return;
        };
        let details = session.details();
        let tuning = session.tuning;
        let calibration = session.supports(CAP_CALIBRATION);
        let rumble = session.supports(CAP_RUMBLE);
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
                ui.set_tools_settings(tuning_model(tuning.as_ref()));
            }
            ui.set_tools_can_calibrate(calibration);
            ui.set_tools_can_rumble(rumble);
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
                            ConnectError::from(tf(
                                "USB settings unavailable ({}); Bluetooth settings unavailable ({})",
                                &[&usb_error, &ble_error.message],
                            ))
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
                self.notify_error(t("Could not connect to the controller"));
                self.status_key(if via_ble {
                    if err.paired_unavailable {
                        "Controller is paired, but its Bluetooth settings link is offline. Reconnect it in Windows Bluetooth and retry."
                    } else {
                        "No controller found over Bluetooth."
                    }
                } else if xbox_usb {
                    "Xbox USB input is available. Connect Bluetooth to change profiles or settings."
                } else {
                    "No controller settings connection over USB."
                });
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
                Err(error) => {
                    self.log(format!("Paired Bluetooth settings: {}", error.message()));
                    paired_error = Some(ConnectError {
                        paired_unavailable: matches!(
                            error,
                            crate::ble_winrt::OpenPairedError::Unavailable(_)
                        ),
                        message: error.message().to_owned(),
                    });
                }
            }
        }
        self.ble = match ble::config_targets() {
            Ok(targets) => targets,
            Err(error) if paired_error.is_some() => {
                let paired = paired_error.unwrap();
                return Err(ConnectError {
                    message: tf(
                        "{}; Bluetooth scan: {}",
                        &[&paired.message, &error],
                    ),
                    paired_unavailable: paired.paired_unavailable,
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
        let confirmed = self.session.as_ref().and_then(|session| session.tuning);
        post(&self.weak, move |ui| {
            ui.set_tools_settings(tuning_model(confirmed.as_ref()))
        });
        match result {
            Ok(()) => self.status(t("Changes applied. Save settings to keep them.")),
            Err(err) => {
                self.log(format!("Live setting: {err}"));
                self.status(err);
            }
        }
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
                    self.status(t("Settings saved to the controller."));
                    self.notify(t("Settings saved to the controller."));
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
                    OP_TEST_RUMBLE => self.status(t("Vibration test sent.")),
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
            Request::Rumble(motor) => self.action(OP_TEST_RUMBLE, &[motor]),
            Request::LanguageChanged => {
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
                if session.tuning != previous_tuning {
                    let confirmed = session.tuning;
                    post(&self.weak, move |ui| {
                        ui.set_tools_settings(tuning_model(confirmed.as_ref()))
                    });
                }
                let calibration = session.telemetry.map(|telemetry| telemetry.calibration);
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

fn flash_python() -> PathBuf {
    if let Some(path) = std::env::var_os("STADIA_FLASH_PYTHON") {
        let path = PathBuf::from(path);
        if path.is_file() {
            return path;
        }
    }
    PathBuf::from(if cfg!(windows) { "python" } else { "python3" })
}

/// Read a helper's pipe as raw bytes so a non-UTF-8 console encoding or an
/// em dash can never make the reader exit early and close the pipe.
fn read_helper_lines<R: BufRead>(mut reader: R, mut on_line: impl FnMut(String)) {
    let mut raw = Vec::new();
    loop {
        raw.clear();
        match reader.read_until(b'\n', &mut raw) {
            Ok(0) | Err(_) => break,
            Ok(_) => {
                let line = String::from_utf8_lossy(&raw).trim().to_string();
                if !line.is_empty() {
                    on_line(line);
                }
            }
        }
    }
}

/// Ask the Python helper which USB mode the controller is in.  Only called
/// when no custom settings session exists; the worker maps an active session
/// to custom_usb/custom_ble itself.
fn probe_firmware_mode() -> FirmwareMode {
    let Some(helper) = find_flash_helper() else {
        return FirmwareMode::None;
    };
    let python = flash_python();
    match Command::new(&python)
        .arg(&helper)
        .arg("--probe")
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
    {
        Ok(output) if output.status.success() => {
            FirmwareMode::from_key(&String::from_utf8_lossy(&output.stdout))
        }
        _ => FirmwareMode::None,
    }
}

/// Locate the repository helper next to an ancestor of the running executable
/// (or the current directory), allowing the app to be launched from any cwd.
fn find_flash_helper() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("STADIA_FLASH_HELPER") {
        let path = PathBuf::from(path);
        if path.is_file() {
            return Some(path);
        }
    }
    let mut starts = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            starts.push(dir.to_path_buf());
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        starts.push(cwd);
    }
    for start in starts {
        for ancestor in start.ancestors() {
            let candidate = ancestor.join("firmware").join("tools").join("flash_win.py");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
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
            status_msgid: None,
            tools_msgid: None,
        };
        let mut pending = None;
        let mut last_poll = Instant::now();
        let mut last_probe = Instant::now() - Duration::from_secs(10);
        loop {
            let interval = if worker.session.is_none() {
                Duration::from_secs(2)
            } else if worker.calibrating_since.is_some() {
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
mod tests {
    use super::*;

    #[test]
    fn xbox_usb_without_a_settings_target_uses_the_ble_settings_channel() {
        assert!(should_fallback_to_ble(None, true));
        assert!(!should_fallback_to_ble(None, false));

        let explicit_usb = TargetId::Usb(std::ffi::CString::new("usb-path").unwrap());
        assert!(!should_fallback_to_ble(Some(&explicit_usb), true));

        let explicit_ble = TargetId::Ble("ble-id".into());
        assert!(!should_fallback_to_ble(Some(&explicit_ble), true));
    }

    #[test]
    fn slider_values_coalesce_without_reordering_save() {
        let (send, receive) = mpsc::channel();
        send.send(Request::Tune(0, 2)).unwrap();
        send.send(Request::Tune(1, 10)).unwrap();
        send.send(Request::Tune(0, 4)).unwrap();
        send.send(Request::Save).unwrap();
        send.send(Request::Tune(0, 3)).unwrap();
        let (changes, pending) = drain_tuning(&receive, (0, 1));
        assert_eq!(changes, [(1, 10), (0, 4)]);
        assert!(matches!(pending, Some(Request::Save)));
        assert!(matches!(receive.try_recv(), Ok(Request::Tune(0, 3))));
    }
}
