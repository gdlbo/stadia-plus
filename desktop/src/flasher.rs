//! Native firmware installer: NXP SDP boot ROM (`1fc9:0135`) →
//! flashloader (`15a2:0073`) → NOR write, over plain USB HID. Protocol and
//! flashloader blobs live in `stadia_core::flasher`.

use std::time::{Duration, Instant};

use hidapi::{HidApi, HidDevice};

use stadia_core::fuse_checks::{
    unlock_state_from_product, ObservedDevice, UnlockState, BOOTLOADER_ID, FLASHLOADER_ID, SDP_ID,
    STOCK_ID,
};

pub use stadia_core::flasher::{
    load_flashloader, Flashloader, FlashloaderBundle, FlashloaderFiles, FlashloaderSlot, Progress,
    Transport,
};

/// One HID enumeration, for the UI mode key and the FIELD_RETURN unlock
/// checks. Reads enumeration data only; never opens the SDP device.
pub struct Probe {
    pub mode: &'static str,
    pub device: Option<ObservedDevice>,
    /// Serial of the SDP device itself, or — SDP may not expose one — the
    /// single distinct serial among stock/bootloader devices, which is
    /// the same controller before it entered update mode. `None` when
    /// unreadable or ambiguous; the checks then fail closed.
    pub serial: Option<String>,
}

/// Where the controller is in the update sequence, as the UI keys it, plus
/// the observed device behind that key. Priority matches the installer:
/// flashloader first (it is what a running install talks to), then SDP,
/// then stock/bootloader. An SDP device whose product string matches
/// neither Blank family is `sdp_unknown`, not silently "locked".
pub fn probe() -> Probe {
    let _guard = crate::HID_ENUM_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let Ok(api) = HidApi::new() else {
        return Probe {
            mode: "none",
            device: None,
            serial: None,
        };
    };
    let (mut flashloader, mut sdp, mut stock, mut bootloader) = (None, None, None, None);
    let mut configuration_usb = false;
    let mut fallback_serials = Vec::new();
    for info in api.device_list() {
        let id = (info.vendor_id(), info.product_id());
        configuration_usb |= crate::hid::is_configuration_interface(info);
        let observed = ObservedDevice {
            vendor_id: id.0,
            product_id: id.1,
            product_string: info.product_string().map(str::to_owned),
            serial_number: info.serial_number().map(str::to_owned),
        };
        if id == STOCK_ID || id == BOOTLOADER_ID {
            if let Some(serial) = observed.serial_number.as_deref() {
                if !serial.is_empty() && !fallback_serials.iter().any(|s| s == serial) {
                    fallback_serials.push(serial.to_owned());
                }
            }
        }
        match id {
            FLASHLOADER_ID if flashloader.is_none() => flashloader = Some(observed),
            SDP_ID if sdp.is_none() => sdp = Some(observed),
            STOCK_ID if stock.is_none() => stock = Some(observed),
            BOOTLOADER_ID if bootloader.is_none() => bootloader = Some(observed),
            _ => {}
        }
    }
    let fallback_serial = (fallback_serials.len() == 1).then(|| fallback_serials.remove(0));
    let (mode, device) = if let Some(d) = flashloader {
        ("flashloader", Some(d))
    } else if let Some(d) = sdp {
        let mode = match unlock_state_from_product(d.product_string.as_deref()) {
            UnlockState::Unlocked => "sdp_unlocked",
            UnlockState::Locked => "sdp_locked",
            UnlockState::Unknown => "sdp_unknown",
        };
        (mode, Some(d))
    } else if let Some(d) = stock {
        ("stock", Some(d))
    } else if bootloader.is_some() || google_bootloader_present() {
        ("bootloader", bootloader)
    } else if configuration_usb {
        ("usb_detected", None)
    } else {
        ("none", None)
    };
    let serial = device
        .as_ref()
        .and_then(|d| d.serial_number.clone())
        .or(fallback_serial);
    Probe {
        mode,
        device,
        serial,
    }
}

#[cfg(windows)]
fn google_bootloader_present() -> bool {
    use windows::core::w;
    use windows::Win32::Devices::DeviceAndDriverInstallation::{
        CM_Get_Device_ID_ListW, CM_Get_Device_ID_List_SizeW, CM_GETIDLIST_FILTER_ENUMERATOR,
        CM_GETIDLIST_FILTER_PRESENT, CR_SUCCESS,
    };

    let flags = CM_GETIDLIST_FILTER_ENUMERATOR | CM_GETIDLIST_FILTER_PRESENT;
    let mut len = 0;
    // The size API counts UTF-16 code units including the terminating NULs.
    unsafe {
        if CM_Get_Device_ID_List_SizeW(&mut len, w!("USB"), flags) != CR_SUCCESS {
            return false;
        }
        let mut ids = vec![0; len as usize];
        CM_Get_Device_ID_ListW(w!("USB"), &mut ids, flags) == CR_SUCCESS
            && ids.split(|&c| c == 0).any(|id| {
                let id = String::from_utf16_lossy(id);
                id.split('\\')
                    .nth(1)
                    .is_some_and(|hardware| hardware.eq_ignore_ascii_case("VID_18D1&PID_946B"))
            })
    }
}

#[cfg(not(windows))]
fn google_bootloader_present() -> bool {
    std::fs::read_dir("/sys/bus/usb/devices")
        .into_iter()
        .flatten()
        .flatten()
        .any(|entry| {
            let path = entry.path();
            std::fs::read_to_string(path.join("idVendor")).is_ok_and(|s| s.trim() == "18d1")
                && std::fs::read_to_string(path.join("idProduct")).is_ok_and(|s| s.trim() == "946b")
        })
}

pub fn probe_mode() -> &'static str {
    probe().mode
}

struct HidTransport {
    dev: HidDevice,
}

impl Transport for HidTransport {
    fn write(&mut self, report: &[u8]) -> Result<(), String> {
        let mut last = String::new();
        for attempt in 0..3 {
            match self.dev.write(report) {
                Ok(_) => return Ok(()),
                Err(err) => {
                    last = err.to_string();
                    if attempt < 2 {
                        std::thread::sleep(Duration::from_millis(200));
                    }
                }
            }
        }
        Err(format!("HID write failed: {last}"))
    }

    fn read(&mut self, timeout: Duration) -> Result<Option<Vec<u8>>, String> {
        let attempts = if timeout >= Duration::from_secs(1) {
            3
        } else {
            1
        };
        let mut buffer = vec![0u8; 4096];
        for attempt in 0..attempts {
            match self
                .dev
                .read_timeout(&mut buffer, timeout.as_millis().max(1) as i32)
            {
                Ok(0) => return Ok(None),
                Ok(n) => return Ok(Some(buffer[..n].to_vec())),
                // Windows can surface a transient transfer failure as an
                // error; a real disconnect fails every attempt.
                Err(err) => {
                    if attempt + 1 == attempts {
                        return Err(format!("HID read failed: {err}"));
                    }
                    std::thread::sleep(Duration::from_millis(250));
                }
            }
        }
        Ok(None)
    }
}

fn open_hid(id: (u16, u16), wait: Duration) -> Result<HidTransport, String> {
    let deadline = Instant::now() + wait;
    let mut open_deadline: Option<Instant> = None;
    loop {
        let attempt = {
            let _guard = crate::HID_ENUM_LOCK
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            let api = HidApi::new().map_err(|e| format!("hidapi: {e}"))?;
            let mut entries: Vec<_> = api
                .device_list()
                .filter(|d| d.vendor_id() == id.0 && d.product_id() == id.1)
                .collect();
            entries.sort_by_key(|d| d.usage_page() != 0xFF00);
            entries.first().map(|entry| api.open_path(entry.path()))
        };
        match attempt {
            None => {
                if Instant::now() >= deadline {
                    return Err(format!("device {:04x}:{:04x} not found", id.0, id.1));
                }
            }
            Some(Ok(dev)) => return Ok(HidTransport { dev }),
            Some(Err(err)) => {
                // Right after a USB re-enumeration the OS can briefly reject
                // a path that enumeration already lists.
                let limit = *open_deadline.get_or_insert(Instant::now() + Duration::from_secs(5));
                if Instant::now() >= limit {
                    return Err(format!(
                        "could not open {:04x}:{:04x} after re-enumeration: {err}",
                        id.0, id.1
                    ));
                }
            }
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

fn device_present(id: (u16, u16)) -> bool {
    let _guard = crate::HID_ENUM_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    HidApi::new()
        .map(|api| {
            api.device_list()
                .any(|d| d.vendor_id() == id.0 && d.product_id() == id.1)
        })
        .unwrap_or(false)
}

fn sdp_product() -> Option<String> {
    let _guard = crate::HID_ENUM_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let api = HidApi::new().ok()?;
    let product = api
        .device_list()
        .find(|d| d.vendor_id() == SDP_ID.0 && d.product_id() == SDP_ID.1)
        .map(|d| d.product_string().unwrap_or_default().to_owned());
    product
}

pub fn wait_for_update_mode(wait: Duration) -> Result<(), String> {
    let deadline = Instant::now() + wait;
    loop {
        if device_present(FLASHLOADER_ID) || device_present(SDP_ID) {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(crate::i18n::t(
                "The controller did not enter update mode. Keep it connected over USB and retry",
            ));
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

pub fn restart_normally() -> Result<(), String> {
    let sdp_present = device_present(SDP_ID);
    let loader_present = device_present(FLASHLOADER_ID);
    if sdp_present && loader_present {
        return Err(crate::i18n::t(
            "Connect one controller in update mode at a time",
        ));
    }
    if sdp_present {
        let loader =
            include_bytes!("../../firmware/tools/stadiatool/data/restricted_ivt_flashloader.bin");
        let mut sdp = open_hid(SDP_ID, Duration::from_secs(5))?;
        load_flashloader(&mut sdp, loader)?;
    } else if !loader_present {
        return Err(crate::i18n::t("No controller in update mode on USB"));
    }
    let mut transport = open_hid(FLASHLOADER_ID, Duration::from_secs(15))?;
    Flashloader::new(&mut transport).reset()
}

/// `official` marks a known Google-signed stock image, the only kind a locked
/// (SP/SE Blank) controller accepts without the one-time FIELD_RETURN unlock.
pub fn install(
    image: &[u8],
    official: bool,
    files: FlashloaderBundle<'_>,
    wait: Duration,
    progress: &mut dyn FnMut(Progress),
) -> Result<(), String> {
    use crate::i18n::t;

    if !device_present(FLASHLOADER_ID) {
        progress(Progress::WaitingForUpdateMode);
        wait_for_update_mode(wait)?;
    }
    if !device_present(FLASHLOADER_ID) {
        // Fail closed on an unreadable lock state too: only FR Blank
        // proves the fuse is burned, so unknown + custom image stops here
        // exactly like locked + custom image.
        let state = unlock_state_from_product(sdp_product().as_deref());
        if state != UnlockState::Unlocked && !official {
            return Err(if state == UnlockState::Locked {
                t("Controller is locked (SP/SE Blank). Unsigned or custom firmware needs the one-time, permanent FIELD_RETURN eFuse unlock first")
            } else {
                t("Lock state unknown: the controller in update mode reports neither SP/SE Blank nor FR Blank. Unsigned or custom firmware is not installed until the state can be read")
            });
        }
        progress(match state {
            UnlockState::Unlocked => Progress::UnlockedController,
            UnlockState::Locked => Progress::LockedOfficialImage,
            UnlockState::Unknown => Progress::UnknownStateOfficialImage,
        });
        progress(Progress::LoadingFlashloader);
        let mut sdp = open_hid(SDP_ID, Duration::from_secs(5))?;
        load_flashloader(&mut sdp, files.flashloader)?;
        drop(sdp);
        let deadline = Instant::now() + wait.max(Duration::from_secs(30));
        while !device_present(FLASHLOADER_ID) {
            if Instant::now() >= deadline {
                return Err(t("The flashloader did not appear after loading it"));
            }
            std::thread::sleep(Duration::from_millis(500));
        }
        std::thread::sleep(Duration::from_millis(600));
    }
    progress(Progress::FlashloaderReady);
    let mut transport = open_hid(FLASHLOADER_ID, Duration::from_secs(30))?;
    Flashloader::new(&mut transport).flash(
        image,
        files.fcb_vendor_id,
        files.fcb_w25q128jw,
        progress,
    )
}

#[cfg(test)]
#[path = "../tests/unit/flasher.rs"]
mod tests;
