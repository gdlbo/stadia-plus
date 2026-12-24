use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use jni::objects::{JByteArray, JString};
use jni::{jni_sig, jni_str};
use slint::{ComponentHandle, ModelRc, VecModel};
use stadia_core::flasher::{
    load_flashloader, Flashloader, FlashloaderFiles, FlashloaderSlot, Progress, ValidatedImage,
};
use stadia_core::fuse_checks::{
    classify_serial, device_kind, flash_battery_check, post_check, preflight,
    unlock_state_from_product, CheckId, CheckStatus, DeviceKind, FlashBatteryVerdict,
    ObservedDevice, PostCheck, PreflightInput, PreflightVerdict, SerialVerdict, UnlockState,
    FLASHLOADER_ID, MIN_FLASH_BATTERY_PERCENT, SDP_ID,
};

use crate::activity_log::{self, Log};
use crate::i18n::{t, tf};
use crate::jni_bridge::{attach_jvm_thread, java_status, with_java_class, USB_HID_CLASS};
use crate::transport::{usb_controller_attached, usb_enter_sdp, usb_forget, usb_is_open};
use crate::tuning::cancel_pending_tuning;
use crate::worker::toast;
use crate::{AppWindow, BATTERY_PERCENT, UI_WEAK};

pub(crate) static PENDING_FLASH: Mutex<Option<(Vec<u8>, ValidatedImage)>> = Mutex::new(None);
pub(crate) static PENDING_FLASHLOADER: Mutex<FlashloaderFiles> = Mutex::new(FlashloaderFiles {
    flashloader: None,
    fcb_vendor_id: None,
    fcb_w25q128jw: None,
});
pub(crate) static FLASH_BUSY: AtomicBool = AtomicBool::new(false);
pub(crate) static FIRMWARE_PAGE_OPEN: AtomicBool = AtomicBool::new(false);

/// FIELD_RETURN unlock checks (detection only; the burn is desktop-only).
/// The Kotlin side enumerates USB devices; the verdict logic is the shared
/// `stadia_core::fuse_checks`, same as desktop.
pub(crate) static FUSE_ACKNOWLEDGED: AtomicBool = AtomicBool::new(false);
static FUSE_SERIAL: Mutex<Option<String>> = Mutex::new(None);
static FUSE_STATE: Mutex<UnlockState> = Mutex::new(UnlockState::Unknown);

fn fuse_probe() -> Option<ObservedDevice> {
    let raw = java_status(&USB_HID_CLASS, "fuseProbe").ok()??;
    let mut parts = raw.split('\t');
    let vendor_id: u16 = parts.next()?.trim().parse().ok()?;
    let product_id: u16 = parts.next()?.trim().parse().ok()?;
    let product = parts.next().unwrap_or_default().trim().to_string();
    let serial = parts.next().unwrap_or_default().trim().to_string();
    Some(ObservedDevice {
        vendor_id,
        product_id,
        product_string: (!product.is_empty()).then_some(product),
        serial_number: (!serial.is_empty()).then_some(serial),
    })
}

fn detected_mode() -> &'static str {
    let Some(device) = fuse_probe() else {
        return "none";
    };
    match device_kind(device.vendor_id, device.product_id) {
        DeviceKind::Sdp => match unlock_state_from_product(device.product_string.as_deref()) {
            UnlockState::Unlocked => "sdp_unlocked",
            UnlockState::Locked => "sdp_locked",
            UnlockState::Unknown => "sdp_unknown",
        },
        DeviceKind::Flashloader => "flashloader",
        DeviceKind::Bootloader => "bootloader",
        DeviceKind::Stock
            if matches!(
                device.product_string.as_deref(),
                Some("Stadia BLE" | "Stadia Controller Audio" | "Stadia Xbox Audio")
            ) =>
        {
            "usb_detected"
        }
        DeviceKind::Stock => "stock",
        DeviceKind::Other => "usb_detected",
    }
}

fn publish_usb_mode(weak: &slint::Weak<AppWindow>) {
    let mode = detected_mode();
    let observed_open = usb_is_open();
    let unplugged = observed_open && !usb_controller_attached();
    if unplugged {
        let _ = usb_forget();
    }
    let weak = weak.clone();
    let _ = slint::invoke_from_event_loop(move || {
        let Some(ui) = weak.upgrade() else { return };
        if FLASH_BUSY.load(Ordering::SeqCst) || ui.get_ble_busy() {
            return;
        }
        ui.set_usb_firmware_mode(mode.into());
        if (unplugged || !usb_is_open()) && ui.get_connected() && ui.get_transport() == "USB HID" {
            ui.set_connected(false);
        }
    });
}

pub(crate) fn watch_usb_mode(ui: &AppWindow, stop: std::sync::Arc<AtomicBool>) {
    let weak = ui.as_weak();
    std::thread::spawn(move || {
        attach_jvm_thread();
        while !stop.load(Ordering::Relaxed) {
            if !FLASH_BUSY.load(Ordering::SeqCst) {
                publish_usb_mode(&weak);
            }
            std::thread::sleep(Duration::from_millis(750));
        }
    });
}

pub(crate) fn refresh_usb_mode(ui: &AppWindow) {
    let weak = ui.as_weak();
    std::thread::spawn(move || {
        attach_jvm_thread();
        publish_usb_mode(&weak);
    });
}

/// Localized checklist + verdict key + icon-backed check items for the
/// Bootloader status screen.
pub(crate) fn fuse_checks_data() -> (String, &'static str, Vec<crate::UnlockCheckItem>) {
    let device = fuse_probe();
    if let Some(serial) = device.as_ref().and_then(|d| d.serial_number.clone()) {
        let mut known = FUSE_SERIAL.lock().unwrap();
        if known.as_deref() != Some(serial.as_str()) {
            *known = Some(serial);
            FUSE_ACKNOWLEDGED.store(false, Ordering::SeqCst);
        }
    }
    let serial = FUSE_SERIAL.lock().unwrap().clone();
    let report = preflight(&PreflightInput {
        device: device.clone(),
        serial_number: serial.clone(),
        battery_percent: None,
        charging: None,
        irreversibility_acknowledged: FUSE_ACKNOWLEDGED.load(Ordering::SeqCst),
    });
    let mut lines = Vec::new();
    let mut items = Vec::new();
    {
        let mut previous = FUSE_STATE.lock().unwrap();
        if *previous == UnlockState::Locked
            && post_check(serial.as_deref(), device.as_ref()) == PostCheck::ConfirmedUnlocked
        {
            lines.push(t(
                "Unlock confirmed: the controller now reports FR Blank in update mode. No further unlock is needed",
            ));
        }
        *previous = report.state;
    }
    lines.push(match report.verdict {
        PreflightVerdict::Ready => {
            t("Checks pass. To burn the fuse, connect the controller to the Stadia+ desktop app — Android and web only check the state")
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
    });
    for check in &report.checks {
        if check.status == CheckStatus::NotApplicable {
            continue;
        }
        let status = match check.status {
            CheckStatus::Pass => 0,
            CheckStatus::Warn => 1,
            _ => 2,
        };
        let mark = match check.status {
            CheckStatus::Pass => "+",
            CheckStatus::Warn => "!",
            _ => "×",
        };
        let text = match check.id {
            CheckId::InSdpMode => match &device {
                Some(d) => tf(
                    "Update mode (SDP): {}",
                    &[&format!("{:04X}:{:04X}", d.vendor_id, d.product_id)],
                ),
                None => t("No controller in update mode on USB"),
            },
            CheckId::LockState => match report.state {
                UnlockState::Locked => t("Locked (SP/SE Blank): secure boot is on"),
                UnlockState::Unlocked => t("Unlocked (FR Blank): FIELD_RETURN is already burned"),
                UnlockState::Unknown => {
                    t("Lock state unknown: the product string matches neither SP/SE Blank nor FR Blank")
                }
            },
            CheckId::Serial => match classify_serial(serial.as_deref()) {
                SerialVerdict::Allowed => t("Serial is not a 91–94 engineering sample"),
                SerialVerdict::Forbidden => {
                    t("Serial starts with 91–94: engineering sample, never unlock this controller")
                }
                SerialVerdict::Unknown => {
                    t("Serial could not be read: check the label — 91–94 engineering samples must never be unlocked")
                }
            },
            CheckId::Battery => {
                t("Battery level unknown in update mode: charge the controller before unlocking")
            }
            CheckId::IrreversibilityAcknowledged => {
                if FUSE_ACKNOWLEDGED.load(Ordering::SeqCst) {
                    t("Irreversibility confirmed")
                } else {
                    t("Confirm below that the unlock is one-time and irreversible")
                }
            }
        };
        lines.push(format!("{mark} {text}"));
        items.push(crate::UnlockCheckItem {
            status,
            text: text.into(),
        });
    }
    (lines.join("\n"), report.verdict.key(), items)
}

fn raw_hid_has(vid: u16, pid: u16) -> bool {
    with_java_class(&USB_HID_CLASS, |env, class| {
        env.call_static_method(
            class,
            jni_str!("hasUsbDevice"),
            jni_sig!("(II)Z"),
            &[i32::from(vid).into(), i32::from(pid).into()],
        )?
        .z()
    })
    .unwrap_or(false)
}

fn usb_controller_present() -> bool {
    with_java_class(&USB_HID_CLASS, |env, class| {
        env.call_static_method(
            class,
            jni_str!("hasControllerCandidate"),
            jni_sig!("()Z"),
            &[],
        )?
        .z()
    })
    .unwrap_or(false)
}

fn wait_for_normal_usb() -> bool {
    let deadline = Instant::now() + Duration::from_secs(15);
    while Instant::now() < deadline {
        match detected_mode() {
            "usb_detected" if usb_controller_present() => return true,
            "stock" => return false,
            _ => std::thread::sleep(Duration::from_millis(500)),
        }
    }
    false
}

fn wait_for_hid(devices: &[(u16, u16)], wait: Duration, timeout: &str) -> Result<(), String> {
    let deadline = Instant::now() + wait;
    loop {
        if devices.iter().any(|&(vid, pid)| raw_hid_has(vid, pid)) {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(t(timeout));
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

fn wait_for_update_mode(wait: Duration) -> Result<(), String> {
    wait_for_hid(
        &[FLASHLOADER_ID, SDP_ID],
        wait,
        "The controller did not enter update mode. Keep it connected over USB and retry",
    )
}

fn enter_update_mode(weak: &slint::Weak<AppWindow>) -> Result<(), String> {
    usb_enter_sdp()?;
    usb_forget()?;
    let weak = weak.clone();
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(ui) = weak.upgrade() {
            ui.set_connected(false);
            ui.set_usb_firmware_mode("waiting_for_update_mode".into());
        }
    });
    Ok(())
}

fn restart_normally() -> Result<(), String> {
    let sdp_present = raw_hid_has(SDP_ID.0, SDP_ID.1);
    let loader_present = raw_hid_has(FLASHLOADER_ID.0, FLASHLOADER_ID.1);
    if sdp_present && loader_present {
        return Err(t("Connect one controller in update mode at a time"));
    }
    if sdp_present {
        let loader = include_bytes!(
            "../../../firmware/tools/stadiatool/data/restricted_ivt_flashloader.bin"
        );
        open_raw_with_access(SDP_ID.0, SDP_ID.1)?;
        load_flashloader(&mut AndroidRawHidTransport, loader)?;
        wait_for_hid(
            &[FLASHLOADER_ID],
            Duration::from_secs(15),
            "The flashloader did not appear after loading it",
        )?;
    } else if !loader_present {
        return Err(t("No controller in update mode on USB"));
    }
    open_raw_with_access(FLASHLOADER_ID.0, FLASHLOADER_ID.1)?;
    Flashloader::new(&mut AndroidRawHidTransport).reset()
}

pub(crate) fn start_mode_action(ui: &AppWindow, log: &Log, reboot_normally: bool) {
    if ui.get_ble_busy() || FLASH_BUSY.swap(true, Ordering::SeqCst) {
        return;
    }
    cancel_pending_tuning();
    ui.set_mode_action_busy(true);
    ui.set_flash_busy(true);
    ui.set_flash_progress(0.0);
    if reboot_normally {
        ui.set_usb_firmware_mode("restarting".into());
    }
    ui.set_flash_status(
        t(if reboot_normally {
            "Restarting the controller…"
        } else {
            "Controller is restarting into update mode…"
        })
        .into(),
    );
    let weak = ui.as_weak();
    let log = log.clone();
    std::thread::spawn(move || {
        attach_jvm_thread();
        let result = if reboot_normally {
            restart_normally().map(|_| t("Restart requested"))
        } else {
            enter_update_mode(&weak)
                .and_then(|_| wait_for_update_mode(Duration::from_secs(15)))
                .map(|_| t("Update mode (SDP)"))
        };
        let reconnect = reboot_normally && result.is_ok() && wait_for_normal_usb();
        let mode = detected_mode();
        let _ = slint::invoke_from_event_loop(move || {
            FLASH_BUSY.store(false, Ordering::SeqCst);
            let Some(ui) = weak.upgrade() else { return };
            ui.set_mode_action_busy(false);
            ui.set_flash_busy(false);
            ui.set_usb_firmware_mode(mode.into());
            let failed = result.is_err();
            let message = result.unwrap_or_else(|err| err);
            ui.set_flash_status(message.clone().into());
            toast(&ui, &message, failed);
            activity_log::push(&ui, &log, message, failed);
            if reconnect {
                ui.invoke_connect_clicked();
            }
        });
    });
}

fn raw_hid_product(vid: u16, pid: u16) -> String {
    with_java_class(&USB_HID_CLASS, |env, class| {
        let s = env
            .call_static_method(
                class,
                jni_str!("usbDeviceProduct"),
                jni_sig!("(II)Ljava/lang/String;"),
                &[i32::from(vid).into(), i32::from(pid).into()],
            )?
            .l()?;
        if s.is_null() {
            return Ok(String::new());
        }
        env.cast_local::<JString>(s)?.try_to_string(env)
    })
    .unwrap_or_default()
}

fn raw_hid_request_access(vid: u16, pid: u16) -> Result<(), String> {
    let status = with_java_class(&USB_HID_CLASS, |env, class| {
        let s = env
            .call_static_method(
                class,
                jni_str!("requestFlashAccess"),
                jni_sig!("(II)Ljava/lang/String;"),
                &[i32::from(vid).into(), i32::from(pid).into()],
            )?
            .l()?;
        if s.is_null() {
            return Ok(String::new());
        }
        env.cast_local::<JString>(s)?.try_to_string(env)
    })?;
    if status == "OK" {
        Ok(())
    } else {
        Err(t(&status))
    }
}

fn raw_hid_open(vid: u16, pid: u16) -> Result<(), String> {
    let status = with_java_class(&USB_HID_CLASS, |env, class| {
        let s = env
            .call_static_method(
                class,
                jni_str!("openRawHid"),
                jni_sig!("(II)Ljava/lang/String;"),
                &[i32::from(vid).into(), i32::from(pid).into()],
            )?
            .l()?;
        if s.is_null() {
            return Ok(String::new());
        }
        env.cast_local::<JString>(s)?.try_to_string(env)
    })?;
    if status == "OK" {
        Ok(())
    } else {
        Err(t(&status))
    }
}

/// The controller re-enumerates at every mode change, so a permission
/// granted for one enumeration can be stale by the time we open the
/// next; re-request against the fresh device instead of failing.
fn open_raw_with_access(vid: u16, pid: u16) -> Result<(), String> {
    let mut last = String::new();
    for attempt in 0..5 {
        if attempt > 0 {
            std::thread::sleep(Duration::from_millis(500));
        }
        wait_for_hid(
            &[(vid, pid)],
            Duration::from_secs(15),
            "Stadia controller not found in update mode",
        )?;
        if (vid, pid) == FLASHLOADER_ID {
            std::thread::sleep(Duration::from_millis(600));
        }
        match raw_hid_request_access(vid, pid).and_then(|()| raw_hid_open(vid, pid)) {
            Ok(()) => return Ok(()),
            Err(err) => last = err,
        }
    }
    Err(last)
}

fn raw_hid_close() {
    let _ = with_java_class(&USB_HID_CLASS, |env, class| {
        env.call_static_method(class, jni_str!("closeRawHid"), jni_sig!("()V"), &[])?;
        Ok(())
    });
}

struct AndroidRawHidTransport;

impl Drop for AndroidRawHidTransport {
    fn drop(&mut self) {
        raw_hid_close();
    }
}

impl stadia_core::flasher::Transport for AndroidRawHidTransport {
    fn write(&mut self, report: &[u8]) -> Result<(), String> {
        let status = with_java_class(&USB_HID_CLASS, |env, class| {
            let arg = env.byte_array_from_slice(report)?;
            let s = env
                .call_static_method(
                    class,
                    jni_str!("writeRawHid"),
                    jni_sig!("([B)Ljava/lang/String;"),
                    &[(&arg).into()],
                )?
                .l()?;
            if s.is_null() {
                return Ok(String::new());
            }
            env.cast_local::<JString>(s)?.try_to_string(env)
        })?;
        if status == "OK" {
            Ok(())
        } else {
            Err(status)
        }
    }

    fn read(&mut self, timeout: Duration) -> Result<Option<Vec<u8>>, String> {
        let timeout_ms = timeout.as_millis().clamp(1, i32::MAX as u128) as i32;
        with_java_class(&USB_HID_CLASS, |env, class| {
            let reply = env
                .call_static_method(
                    class,
                    jni_str!("readRawHid"),
                    jni_sig!("(I)[B"),
                    &[timeout_ms.into()],
                )?
                .l()?;
            if reply.is_null() {
                return Ok(None);
            }
            let arr = env.cast_local::<JByteArray>(reply)?;
            Ok(Some(env.convert_byte_array(&arr)?))
        })
    }
}

pub(crate) fn handle_picked_update_files(files: Vec<(String, Vec<u8>)>) {
    let _ = slint::invoke_from_event_loop(move || {
        if FLASH_BUSY.load(Ordering::SeqCst) {
            return;
        }
        let Some(ui) = UI_WEAK.lock().unwrap().as_ref().and_then(|w| w.upgrade()) else {
            return;
        };
        let mut images = Vec::new();
        for (name, bytes) in files {
            if FlashloaderSlot::from_filename(&name).is_some() {
                handle_picked_flashloader(-1, name, bytes);
            } else if std::path::Path::new(&name)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("bin"))
            {
                images.push((name, bytes));
            } else {
                toast(&ui, &tf("Ignored unknown file: {}", &[&name]), true);
            }
        }
        if images.len() > 1 {
            toast(&ui, &t("Drop one firmware image at a time"), true);
        } else if let Some((name, bytes)) = images.pop() {
            ui.set_flash_armed(false);
            handle_picked_firmware(name, bytes);
        }
    });
}

fn handle_picked_firmware(filename: String, raw: Vec<u8>) {
    if raw.is_empty() {
        *PENDING_FLASH.lock().unwrap() = None;
        let _ = slint::invoke_from_event_loop(move || {
            let Some(ui) = UI_WEAK.lock().unwrap().as_ref().and_then(|w| w.upgrade()) else {
                return;
            };
            ui.set_flash_image_ready(false);
            ui.set_flash_image_official(false);
            ui.set_flash_image_name(filename.into());
            ui.set_flash_image_report(
                t("Could not read firmware file (empty or too large)").into(),
            );
        });
        return;
    }
    match stadia_core::flasher::validate_image(&raw, filename.clone()) {
        Ok(validated) => {
            let report = validated.report();
            let official = validated.official;
            *PENDING_FLASH.lock().unwrap() = Some((raw, validated));
            let _ = slint::invoke_from_event_loop(move || {
                let Some(ui) = UI_WEAK.lock().unwrap().as_ref().and_then(|w| w.upgrade()) else {
                    return;
                };
                ui.set_flash_image_name(filename.into());
                ui.set_flash_image_report(report.into());
                ui.set_flash_image_ready(true);
                ui.set_flash_image_official(official);
                ui.set_flash_status("".into());
                ui.set_flash_progress(0.0);
            });
        }
        Err(err) => {
            *PENDING_FLASH.lock().unwrap() = None;
            let _ = slint::invoke_from_event_loop(move || {
                let Some(ui) = UI_WEAK.lock().unwrap().as_ref().and_then(|w| w.upgrade()) else {
                    return;
                };
                ui.set_flash_image_name(filename.into());
                ui.set_flash_image_report(err.into());
                ui.set_flash_image_ready(false);
                ui.set_flash_image_official(false);
            });
        }
    }
}

pub(crate) fn handle_picked_flashloader(slot: i32, filename: String, raw: Vec<u8>) {
    let force_slot = if slot >= 0 {
        FlashloaderSlot::from_index(slot as usize)
    } else {
        None
    };
    let result = PENDING_FLASHLOADER
        .lock()
        .unwrap()
        .accept(&filename, raw, force_slot);
    let snapshot = PENDING_FLASHLOADER.lock().unwrap();
    let flags = snapshot.loaded_flags();
    let ready = snapshot.is_complete();
    drop(snapshot);
    let _ = slint::invoke_from_event_loop(move || {
        let Some(ui) = UI_WEAK.lock().unwrap().as_ref().and_then(|w| w.upgrade()) else {
            return;
        };
        ui.set_flashloader_loaded(ModelRc::new(VecModel::from(flags.to_vec())));
        ui.set_flashloader_ready(ready);
        if let Err(err) = result {
            toast(&ui, &err, true);
        }
    });
}

pub(crate) fn start_firmware_install(ui: &AppWindow, log: &Log) {
    if FLASH_BUSY.load(Ordering::SeqCst) || ui.get_ble_busy() {
        return;
    }
    let Some((image, meta)) = PENDING_FLASH.lock().unwrap().clone() else {
        toast(ui, &t("Select a firmware file first"), true);
        return;
    };
    let files = PENDING_FLASHLOADER.lock().unwrap().clone();
    if !files.is_complete() {
        toast(ui, &t("Choose all 3 flashloader files first"), true);
        return;
    }
    let percent = BATTERY_PERCENT.load(Ordering::Relaxed);
    if usb_is_open()
        && percent >= 0
        && flash_battery_check(Some(percent as u8)) != FlashBatteryVerdict::Ok
    {
        toast(
            ui,
            &tf(
                "Battery {}% is below {}%: charge the controller before flashing",
                &[&percent, &MIN_FLASH_BATTERY_PERCENT],
            ),
            true,
        );
        return;
    }
    cancel_pending_tuning();
    let weak = ui.as_weak();
    let log = log.clone();
    let was_usb = usb_is_open();
    FLASH_BUSY.store(true, Ordering::SeqCst);
    ui.set_flash_busy(true);
    ui.set_flash_progress(0.0);
    ui.set_flash_status(t("Waiting for the controller in update mode…").into());
    std::thread::spawn(move || {
        attach_jvm_thread();
        let set_status = |text: String, progress: Option<f32>, mode: Option<&'static str>| {
            let weak = weak.clone();
            let _ = slint::invoke_from_event_loop(move || {
                let Some(ui) = weak.upgrade() else { return };
                ui.set_flash_status(text.into());
                if let Some(p) = progress {
                    ui.set_flash_progress(p);
                }
                if let Some(mode) = mode {
                    ui.set_usb_firmware_mode(mode.into());
                }
            });
        };
        let result: Result<(), String> = (|| {
            if was_usb {
                set_status(t("Controller is restarting into update mode…"), None, None);
                enter_update_mode(&weak)?;
                set_status(Progress::WaitingForUpdateMode.text(), None, None);
            }
            wait_for_update_mode(Duration::from_secs(if was_usb { 60 } else { 120 }))?;
            if !raw_hid_has(FLASHLOADER_ID.0, FLASHLOADER_ID.1) {
                raw_hid_request_access(SDP_ID.0, SDP_ID.1)?;
                let product = raw_hid_product(SDP_ID.0, SDP_ID.1);
                let state =
                    unlock_state_from_product((!product.is_empty()).then_some(product.as_str()));
                let mode = match state {
                    UnlockState::Unlocked => "sdp_unlocked",
                    UnlockState::Locked => "sdp_locked",
                    UnlockState::Unknown => "sdp_unknown",
                };
                if state != UnlockState::Unlocked && !meta.official {
                    return Err(if state == UnlockState::Locked {
                        t("Controller is locked (SP/SE Blank). Unsigned or custom firmware needs the one-time, permanent FIELD_RETURN eFuse unlock on desktop first")
                    } else {
                        t("Lock state unknown: the controller in update mode reports neither SP/SE Blank nor FR Blank. Unsigned or custom firmware is not installed until the state can be read")
                    });
                }
                set_status(
                    match state {
                        UnlockState::Unlocked => Progress::UnlockedController.text(),
                        UnlockState::Locked => Progress::LockedOfficialImage.text(),
                        UnlockState::Unknown => Progress::UnknownStateOfficialImage.text(),
                    },
                    Some(0.02),
                    Some(mode),
                );
                let Some(bundle) = files.as_refs() else {
                    return Err(t("Choose all 3 flashloader files first"));
                };
                set_status(Progress::LoadingFlashloader.text(), Some(0.04), None);
                open_raw_with_access(SDP_ID.0, SDP_ID.1)?;
                let mut sdp = AndroidRawHidTransport;
                load_flashloader(&mut sdp, bundle.flashloader)?;
                drop(sdp);
                wait_for_hid(
                    &[FLASHLOADER_ID],
                    Duration::from_secs(30),
                    "The flashloader did not appear after loading it",
                )?;
            }
            let Some(bundle) = files.as_refs() else {
                return Err(t("Choose all 3 flashloader files first"));
            };
            set_status(
                Progress::FlashloaderReady.text(),
                Some(0.05),
                Some("flashloader"),
            );
            open_raw_with_access(FLASHLOADER_ID.0, FLASHLOADER_ID.1)?;
            let mut fl = AndroidRawHidTransport;
            Flashloader::new(&mut fl).flash(
                &image,
                bundle.fcb_vendor_id,
                bundle.fcb_w25q128jw,
                &mut |p| {
                    let mode = matches!(p, Progress::Restarting).then_some("restarting");
                    set_status(
                        p.text(),
                        p.fraction().map(|fraction| fraction.min(0.95)),
                        mode,
                    );
                },
            )
        })();
        let mut reconnect = false;
        if result.is_ok() && !meta.official {
            let deadline = Instant::now() + Duration::from_secs(15);
            while Instant::now() < deadline {
                if usb_controller_present() {
                    reconnect = true;
                    break;
                }
                std::thread::sleep(Duration::from_millis(500));
            }
        }
        let mode = detected_mode();
        let _ = slint::invoke_from_event_loop(move || {
            FLASH_BUSY.store(false, Ordering::SeqCst);
            let Some(ui) = weak.upgrade() else { return };
            ui.set_flash_busy(false);
            ui.set_usb_firmware_mode(mode.into());
            match result {
                Ok(()) => {
                    let msg = if reconnect {
                        t("Firmware installed")
                    } else {
                        t("Firmware installed. Wait for the controller to restart, then reconnect")
                    };
                    ui.set_flash_progress(1.0);
                    ui.set_flash_status(msg.clone().into());
                    toast(&ui, &msg, false);
                    activity_log::push(&ui, &log, msg, false);
                    if reconnect {
                        ui.invoke_connect_clicked();
                    }
                }
                Err(err) => {
                    ui.set_flash_status(err.clone().into());
                    toast(&ui, &err, true);
                    activity_log::push(&ui, &log, err, true);
                }
            }
        });
    });
}
