use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use jni::objects::{JByteArray, JString};
use jni::{jni_sig, jni_str};
use slint::ComponentHandle;
use stadia_core::flasher::{
    load_flashloader, Flashloader, Progress, ValidatedImage, FLASHLOADER_IMAGE,
};
use stadia_core::fuse_checks::{
    classify_serial, flash_battery_check, post_check, preflight, unlock_state_from_product,
    CheckId, CheckStatus, FlashBatteryVerdict, ObservedDevice, PostCheck, PreflightInput,
    PreflightVerdict, SerialVerdict, UnlockState, FLASHLOADER_ID, MIN_FLASH_BATTERY_PERCENT,
    SDP_ID,
};
use stadia_core::protocol::OP_SDP;

use crate::activity_log::{self, Log};
use crate::i18n::{t, tf};
use crate::jni_bridge::{attach_jvm_thread, java_status, with_java_class, USB_HID_CLASS};
use crate::transport::{usb_cmd, usb_forget, usb_is_open};
use crate::tuning::cancel_pending_tuning;
use crate::worker::toast;
use crate::{AppWindow, BATTERY_PERCENT, UI_WEAK};

pub(crate) static PENDING_FLASH: Mutex<Option<(Vec<u8>, ValidatedImage)>> = Mutex::new(None);
pub(crate) static FLASH_BUSY: AtomicBool = AtomicBool::new(false);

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

/// Localized checklist + verdict key for the Bootloader status card.
/// Also the post-check: a locked -> FR Blank transition is announced once
/// as confirmed, which is how the result of the desktop unlock is verified.
pub(crate) fn fuse_checks_text() -> (String, &'static str) {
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
        // SDP exposes no telemetry; the card tells the user to charge first.
        battery_percent: None,
        charging: None,
        irreversibility_acknowledged: FUSE_ACKNOWLEDGED.load(Ordering::SeqCst),
    });
    let mut lines = Vec::new();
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
        // No ✓/✗ dingbats: Roboto has no glyphs for them and the
        // Skia font fallback on Android does not reach a symbol font,
        // so they rendered as tofu boxes. +/!/× are in Roboto.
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
    }
    (lines.join("\n"), report.verdict.key())
}

fn raw_hid_has(vid: u16, pid: u16) -> bool {
    with_java_class(&USB_HID_CLASS, |env, class| {
        Ok(env
            .call_static_method(
                class,
                jni_str!("hasUsbDevice"),
                jni_sig!("(II)Z"),
                &[i32::from(vid).into(), i32::from(pid).into()],
            )?
            .z()?)
    })
    .unwrap_or(false)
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
        Ok(env.cast_local::<JString>(s)?.try_to_string(env)?)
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
        Ok(env.cast_local::<JString>(s)?.try_to_string(env)?)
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
        Ok(env.cast_local::<JString>(s)?.try_to_string(env)?)
    })?;
    if status == "OK" {
        Ok(())
    } else {
        Err(t(&status))
    }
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
            Ok(env.cast_local::<JString>(s)?.try_to_string(env)?)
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

pub(crate) fn handle_picked_firmware(filename: String, raw: Vec<u8>) {
    if raw.is_empty() {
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

pub(crate) fn start_firmware_install(ui: &AppWindow, log: &Log) {
    if FLASH_BUSY.load(Ordering::SeqCst) {
        return;
    }
    let Some((image, meta)) = PENDING_FLASH.lock().unwrap().clone() else {
        toast(ui, &t("Select a firmware file first"), true);
        return;
    };
    let percent = BATTERY_PERCENT.load(Ordering::Relaxed);
    if percent >= 0 && flash_battery_check(Some(percent as u8)) != FlashBatteryVerdict::Ok {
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
        let set_status = |text: String, progress: Option<f32>| {
            let weak = weak.clone();
            let _ = slint::invoke_from_event_loop(move || {
                let Some(ui) = weak.upgrade() else { return };
                ui.set_flash_status(text.into());
                if let Some(p) = progress {
                    ui.set_flash_progress(p);
                }
            });
        };
        let result: Result<(), String> = (|| {
            if was_usb {
                let _ = usb_cmd(OP_SDP, &[]);
                let _ = usb_forget();
                std::thread::sleep(Duration::from_millis(600));
            }
            let deadline = Instant::now() + Duration::from_secs(60);
            while !raw_hid_has(FLASHLOADER_ID.0, FLASHLOADER_ID.1)
                && !raw_hid_has(SDP_ID.0, SDP_ID.1)
            {
                if Instant::now() >= deadline {
                    return Err(t(
                        "The controller did not enter update mode. Keep it connected over USB and retry",
                    ));
                }
                std::thread::sleep(Duration::from_millis(500));
            }
            if !raw_hid_has(FLASHLOADER_ID.0, FLASHLOADER_ID.1) {
                raw_hid_request_access(SDP_ID.0, SDP_ID.1)?;
                let product = raw_hid_product(SDP_ID.0, SDP_ID.1);
                let state =
                    unlock_state_from_product((!product.is_empty()).then_some(product.as_str()));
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
                );
                set_status(Progress::LoadingFlashloader.text(), Some(0.04));
                raw_hid_open(SDP_ID.0, SDP_ID.1)?;
                let mut sdp = AndroidRawHidTransport;
                load_flashloader(&mut sdp, FLASHLOADER_IMAGE)?;
                drop(sdp);
                let fl_deadline = Instant::now() + Duration::from_secs(30);
                while !raw_hid_has(FLASHLOADER_ID.0, FLASHLOADER_ID.1) {
                    if Instant::now() >= fl_deadline {
                        return Err(t("The flashloader did not appear after loading it"));
                    }
                    std::thread::sleep(Duration::from_millis(500));
                }
                std::thread::sleep(Duration::from_millis(600));
            }
            set_status(Progress::FlashloaderReady.text(), Some(0.05));
            raw_hid_request_access(FLASHLOADER_ID.0, FLASHLOADER_ID.1)?;
            raw_hid_open(FLASHLOADER_ID.0, FLASHLOADER_ID.1)?;
            let mut fl = AndroidRawHidTransport;
            Flashloader::new(&mut fl).flash(&image, &mut |p| {
                set_status(p.text(), p.fraction());
            })
        })();
        FLASH_BUSY.store(false, Ordering::SeqCst);
        let _ = slint::invoke_from_event_loop(move || {
            let Some(ui) = weak.upgrade() else { return };
            ui.set_flash_busy(false);
            match result {
                Ok(()) => {
                    let msg = t(
                        "Firmware installed. Wait for the controller to restart, then reconnect",
                    );
                    ui.set_flash_progress(1.0);
                    ui.set_flash_status(msg.clone().into());
                    toast(&ui, &msg, false);
                    activity_log::push(&ui, &log, msg, false);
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
