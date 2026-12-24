use crate::i18n::{t, tf};
use crate::protocol::*;
use hidapi::{DeviceInfo, HidApi, HidDevice};
use std::ffi::{CStr, CString};

pub struct Controller {
    dev: HidDevice,
    description: String,
    serial: Option<String>,
}

#[derive(Clone)]
pub struct ConfigTarget {
    pub path: CString,
    pub description: String,
    pub serial: Option<String>,
}

pub(crate) fn is_configuration_interface(info: &DeviceInfo) -> bool {
    let known = matches!(
        (info.vendor_id(), info.product_id()),
        (0x18D1, 0x9400)
            | (0x057E, 0x2009)
            | (0x054C, 0x0CE6)
            | (0x045E, 0x028E)
            | (0x045E, 0x5D10)
            | (0x045E, 0x0B13)
            | (0x045E, 0x0B20)
    );
    known && info.usage_page() == 0xFF00 && info.usage() == 0x01
}

fn describe(info: &DeviceInfo) -> String {
    let revision = info.release_number();
    let serial = info.serial_number().filter(|serial| !serial.is_empty());
    tf(
        "{} · {} · HID rev {}{}",
        &[
            &info
                .product_string()
                .map(str::to_owned)
                .unwrap_or_else(|| t("Stadia configuration")),
            &format!("{:04X}:{:04X}", info.vendor_id(), info.product_id()),
            &format!("{revision:04X}"),
            &serial
                .map(|serial| format!(" · S/N {serial}"))
                .unwrap_or_default(),
        ],
    )
}

pub fn config_targets() -> Result<Vec<ConfigTarget>, String> {
    let _guard = crate::HID_ENUM_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let api = HidApi::new().map_err(|e| format!("hidapi: {e}"))?;
    let mut targets: Vec<_> = api
        .device_list()
        .filter(|info| is_configuration_interface(info))
        .map(|info| ConfigTarget {
            path: info.path().to_owned(),
            description: describe(info),
            serial: info
                .serial_number()
                .filter(|serial| !serial.is_empty())
                .map(str::to_owned),
        })
        .collect();
    targets.sort_by(|a, b| {
        a.description
            .cmp(&b.description)
            .then_with(|| a.path.cmp(&b.path))
    });
    Ok(targets)
}

impl Controller {
    /// Find the configuration interface.  The controller exposes it with
    /// usage page 0xFF00 / usage 0x01 regardless of the gamepad profile.
    pub fn open() -> Result<Self, String> {
        Self::open_selected(None)
    }

    pub fn open_selected(path: Option<&CStr>) -> Result<Self, String> {
        let _guard = crate::HID_ENUM_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let api = HidApi::new().map_err(|e| format!("hidapi: {e}"))?;
        for info in api
            .device_list()
            .filter(|info| is_configuration_interface(info))
        {
            if path.is_none_or(|path| path == info.path()) {
                let dev = info.open_device(&api).map_err(|error| match error {
                    hidapi::HidError::IoError { ref error }
                        if error.kind() == std::io::ErrorKind::PermissionDenied =>
                    {
                        t("USB access was denied. Check system permissions for the controller")
                    }
                    _ => format!("open: {error}"),
                })?;
                return Ok(Self {
                    dev,
                    description: describe(info),
                    serial: info
                        .serial_number()
                        .filter(|serial| !serial.is_empty())
                        .map(str::to_owned),
                });
            }
        }
        Err(t("configuration HID interface (0xFF00/0x01) not found"))
    }

    pub fn description(&self) -> &str {
        &self.description
    }

    /// USB serial number, when the device exposes one. Captured before
    /// SDP because the boot ROM may not report it, and the unlock checks
    /// need it to refuse `91`–`94` engineering samples.
    pub fn serial(&self) -> Option<&str> {
        self.serial.as_deref()
    }

    pub fn command(&self, op: u8, payload: &[u8]) -> Result<Response, String> {
        self.command_with_tag(op, payload, false)
    }

    pub(crate) fn command_with_tag(
        &self,
        op: u8,
        payload: &[u8],
        tagged_save: bool,
    ) -> Result<Response, String> {
        self.exchange(op, payload, tagged_save, false)?
            .ok_or_else(|| tf("no reply for op {}", &[&format!("0x{op:02X}")]))
    }

    fn exchange(
        &self,
        op: u8,
        payload: &[u8],
        tagged_save: bool,
        may_disconnect: bool,
    ) -> Result<Option<Response>, String> {
        let (f, tag) = request_frame(op, payload, tagged_save);
        let mut out = Vec::with_capacity(REPORT_SIZE + 1);
        out.push(REPORT_ID);
        out.extend_from_slice(&f);
        // The firmware stages the command and answers from its main loop, so a
        // reply can still be the previous frame. Retry the whole exchange with
        // a short poll per attempt; never return a reply for a different op.
        let attempts = if may_disconnect {
            3
        } else if matches!(
            op,
            OP_CALIBRATE | OP_TEST_RUMBLE | OP_SAVE | OP_RESET | OP_SDP
        ) {
            1
        } else {
            3
        };
        let reply_ms = if may_disconnect {
            500
        } else if matches!(op, OP_SAVE | OP_RESET) {
            900
        } else {
            150
        };
        for attempt in 0..attempts {
            if let Err(e) = self.dev.send_feature_report(&out) {
                if may_disconnect && attempt > 0 {
                    // A previous SDP request may already have replaced this interface.
                    return Ok(None);
                }
                return Err(format!("set_report: {e}"));
            }
            // Give the main loop a moment before the first GET.
            std::thread::sleep(std::time::Duration::from_millis(6));
            let deadline = std::time::Instant::now() + std::time::Duration::from_millis(reply_ms);
            loop {
                let mut rsp = [0u8; REPORT_SIZE + 1];
                rsp[0] = REPORT_ID;
                let n = match self.dev.get_feature_report(&mut rsp) {
                    Ok(n) => n,
                    // SDP can replace the USB interface before GET_REPORT.
                    Err(_) if may_disconnect => return Ok(None),
                    Err(e) => return Err(format!("get_report: {e}")),
                };
                let data: &[u8] = if n > REPORT_SIZE && rsp[0] == REPORT_ID {
                    &rsp[1..REPORT_SIZE + 1]
                } else {
                    &rsp[..n.min(REPORT_SIZE)]
                };
                if let Ok(r) = parse(data) {
                    if r.matches(op, tag) {
                        return Ok(Some(r));
                    }
                }
                if std::time::Instant::now() >= deadline {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
        }
        Ok(None)
    }

    pub fn info(&self) -> Result<Info, String> {
        let r = self.command(OP_INFO, &[])?;
        if r.status != 0 {
            return Err(status_message(r.status));
        }
        let i = Info::parse(&r.payload).ok_or_else(|| t("short INFO payload"))?;
        if i.proto != 1 || i.profile_count == 0 || i.profile >= i.profile_count {
            return Err(tf(
                "invalid INFO (proto {}, profile {}/{})",
                &[&i.proto, &i.profile, &i.profile_count],
            ));
        }
        Ok(i)
    }

    pub fn settings(&self) -> Result<Settings, String> {
        let r = self.command(OP_GET, &[])?;
        if r.status != 0 {
            return Err(status_message(r.status));
        }
        Settings::parse(&r.payload).ok_or_else(|| t("short SETTINGS payload"))
    }

    pub fn set_profile(&self, profile: u8) -> Result<u8, String> {
        Ok(self.command(OP_SET_PROFILE, &[profile])?.status)
    }

    pub fn save(&self) -> Result<u8, String> {
        Ok(self.command(OP_SAVE, &[])?.status)
    }

    pub fn reset(&self) -> Result<u8, String> {
        Ok(self.command(OP_RESET, &[])?.status)
    }

    pub fn enter_sdp(&self) -> Result<Option<u8>, String> {
        Ok(self.exchange(OP_SDP, &[], false, true)?.map(|r| r.status))
    }
}
