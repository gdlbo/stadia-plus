use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use slint::{ModelRc, SharedString, VecModel};
use stadia_core::protocol::{MacroSlot, Options, MACRO_SLOTS, OP_SAVE, PROFILES};

mod activity_log;
mod callbacks;
mod flasher;
mod host_log;
mod i18n;
mod jni_bridge;
mod transport;
mod tuning;
mod worker;

use activity_log::Log;
use i18n::{t, tf};
use jni_bridge::{
    copy_text, local_timestamp, open_url, perform_haptic, pick_firmware_file,
    pick_flashloader_files, push_back_enabled, save_pref, set_language_choice,
};
use transport::{
    ble_access, ble_action, ble_open, ble_read_info, ble_set_profile, calibration_step,
    host_log_with, read_diagnostics, usb_access, usb_action, usb_cmd, usb_forget, usb_is_open,
    usb_open, usb_read_info, usb_set_profile, BleOutcome,
};
use tuning::{
    cancel_pending_tuning, drain_pending_tuning, flush_pending_tuning, flush_tuning_first,
    get_profile_tuning, take_expired_tuning, tuning_from_ui, TuningRecord,
};
use worker::{apply_pending_destination, spawn_ble, spawn_with_access, toast};

slint::include_modules!();

/// libc++ 19 internal referenced by Skia's prebuilt static libraries. NDK r27
/// does not export it yet (`std::__ndk1::__hash_memory`). Hash values are not
/// persisted anywhere, so a stable 64-bit mix is sufficient; containers still
/// handle collisions.
///
/// # Safety
/// `p` must be valid for reads of `n` bytes (or `n == 0`).
#[no_mangle]
#[allow(non_snake_case)]
pub unsafe extern "C" fn _ZNSt6__ndk113__hash_memoryEPKvm(p: *const u8, n: usize) -> usize {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for i in 0..n {
        h ^= *p.add(i) as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h ^= h >> 33;
    h = h.wrapping_mul(0xff51_afd7_ed55_8ccd);
    h ^= h >> 33;
    h as usize
}

pub(crate) static PAD_CONNECTED: AtomicBool = AtomicBool::new(false);
pub(crate) static PAD_DIRTY: AtomicBool = AtomicBool::new(true);
pub(crate) static PAD_AXES: [AtomicU32; 6] = [
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
];
pub(crate) static PAD_BUTTONS: AtomicU64 = AtomicU64::new(0);
/// Median report interval, data age and latency estimate in ms (f32 bits,
/// negative while measuring), computed in Kotlin from event times.
pub(crate) static PAD_LATENCY: [AtomicU32; 3] =
    [AtomicU32::new(0), AtomicU32::new(0), AtomicU32::new(0)];

/// Weak handle to the live Slint window: back and language events
/// arrive on the Android main thread, UI work runs in the event loop.
pub(crate) static UI_WEAK: Mutex<Option<slint::Weak<AppWindow>>> = Mutex::new(None);
/// Last can-go-back state pushed to Kotlin (-1 = not pushed yet).
pub(crate) static BACK_ENABLED_PUSHED: AtomicI32 = AtomicI32::new(-1);
pub(crate) static BACK_PUSH_TICKS: AtomicU32 = AtomicU32::new(0);
pub(crate) static BACK_PUSH_ERROR_LOGGED: AtomicBool = AtomicBool::new(false);
/// App-shortcut destination queued by Kotlin (-1 = none, 0 = activity
/// log, 1 = settings, 2 = test page), applied by the UI timer so both
/// cold start and onNewIntent work.
pub(crate) static PENDING_DESTINATION: AtomicI32 = AtomicI32::new(-1);
pub(crate) static PENDING_USB_AUTOCONNECT: AtomicBool = AtomicBool::new(false);
pub(crate) static BONDED_ADDR: Mutex<Option<String>> = Mutex::new(None);
static SESSION_LOG: OnceLock<Log> = OnceLock::new();

pub(crate) static SESSION_CAPS: AtomicU32 = AtomicU32::new(0);
pub(crate) static SESSION_OPTIONS: Mutex<Option<Options>> = Mutex::new(None);
pub(crate) static SESSION_MACROS: Mutex<Option<[MacroSlot; MACRO_SLOTS]>> = Mutex::new(None);
pub(crate) static MACRO_SLOT: AtomicI32 = AtomicI32::new(0);
pub(crate) static MACRO_DRAFT: Mutex<Option<MacroSlot>> = Mutex::new(None);

/// Battery level from the last telemetry read (-1 when unknown) and charging state,
/// published by `read_diagnostics` and copied to the UI by `sync_battery`.
pub(crate) static BATTERY_PERCENT: AtomicI32 = AtomicI32::new(-1);
pub(crate) static BATTERY_CHARGING: AtomicBool = AtomicBool::new(false);
pub(crate) static SYSTEM_DARK: AtomicBool = AtomicBool::new(true);
pub(crate) static FONT_SCALE: AtomicU32 = AtomicU32::new(1.0f32.to_bits());
/// Saved UI preferences pushed by Kotlin before the UI starts. Language
/// choice: 0 = English, 1 = Russian, 2 = Simplified Chinese; Kotlin
/// resolves it (first start: device language) before pushing.
pub(crate) static SAVED_THEME: AtomicI32 = AtomicI32::new(0);
pub(crate) static SAVED_ACCENT: AtomicI32 = AtomicI32::new(0);
static LAST_THEME: AtomicI32 = AtomicI32::new(0);
pub(crate) static SAVED_LANG: AtomicI32 = AtomicI32::new(0);
/// Language index last seen in the UI by the input timer. The selector
/// only writes the Slint property (like the theme selector); the timer
/// applies and persists a change, so a tap never waits on Rust/JNI.
pub(crate) static LAST_LANGUAGE_UI: AtomicI32 = AtomicI32::new(-1);
/// Tuning of the current profile as last read from, or saved to, the controller.
pub(crate) static SAVED_TUNING: Mutex<Option<TuningRecord>> = Mutex::new(None);
pub(crate) static SYSTEM_ACCENTS: Mutex<Vec<u32>> = Mutex::new(Vec::new());
pub(crate) static ACCENTS_DIRTY: AtomicBool = AtomicBool::new(false);

pub(crate) fn current_cmd(
    op: u8,
    payload: &[u8],
) -> Result<stadia_core::protocol::Response, String> {
    if usb_is_open() {
        usb_cmd(op, payload)
    } else {
        ble_open()?.cmd(op, payload)
    }
}

#[no_mangle]
fn android_main(app: i_slint_backend_android_activity::AndroidApp) {
    slint::platform::set_platform(Box::new(
        i_slint_backend_android_activity::AndroidPlatform::new(app),
    ))
    .expect("slint android init");

    let ui = AppWindow::new().expect("ui");
    *UI_WEAK.lock().unwrap() = Some(ui.as_weak());
    // Read after publishing the window so a concurrent Android locale
    // update cannot be lost between startup's read and window creation.
    let language_choice = SAVED_LANG.load(Ordering::Relaxed).clamp(0, 2);
    set_language_choice(language_choice);
    // Slint requires a component to exist before a bundled language is selected.
    let _ = slint::select_bundled_translation(i18n::language());
    LAST_LANGUAGE_UI.store(language_choice, Ordering::Relaxed);
    ui.set_language_index(language_choice);
    ui.set_app_version(
        format!(
            "{}-{}",
            env!("CARGO_PKG_VERSION").rsplit_once('.').map_or(env!("CARGO_PKG_VERSION"), |(v, _)| v),
            env!("STADIA_COMMIT")
        )
        .into(),
    );
    ui.global::<M3Theme>()
        .set_system_dark(SYSTEM_DARK.load(Ordering::Relaxed));
    ui.global::<M3Haptics>().on_perform(perform_haptic);
    ui.global::<M3Theme>()
        .set_mode(SAVED_THEME.load(Ordering::Relaxed).clamp(0, 2));
    ui.global::<M3Theme>()
        .set_use_system_colors(SAVED_ACCENT.load(Ordering::Relaxed) == 1);
    ui.on_dynamic_color_changed({
        let weak = ui.as_weak();
        move |enabled| {
            let Some(ui) = weak.upgrade() else { return };
            ui.global::<M3Theme>().set_use_system_colors(enabled);
            let accent = i32::from(enabled);
            SAVED_ACCENT.store(accent, Ordering::Relaxed);
            save_pref("accent", accent);
        }
    });
    ui.on_open_github(|| open_url("https://github.com/kr3st1k/stadia-plus"));
    ui.on_open_url(|url| open_url(url.as_str()));
    ui.on_unlock_guide_clicked(|| {
        open_url("https://github.com/kr3st1k/stadia-plus/blob/main/docs/install-firmware.md")
    });
    ui.on_unlock_acknowledged_changed(|acknowledged| {
        flasher::FUSE_ACKNOWLEDGED.store(acknowledged, Ordering::SeqCst);
    });
    ui.on_unlock_check_clicked({
        let weak = ui.as_weak();
        move || {
            let weak = weak.clone();
            std::thread::spawn(move || {
                let (text, verdict, items) = flasher::fuse_checks_data();
                let _ = slint::invoke_from_event_loop(move || {
                    let Some(ui) = weak.upgrade() else { return };
                    ui.set_unlock_text(text.into());
                    ui.set_unlock_verdict(verdict.into());
                    ui.set_unlock_check_items(ModelRc::new(VecModel::from(items)));
                    ui.set_unlock_acknowledged(flasher::FUSE_ACKNOWLEDGED.load(Ordering::SeqCst));
                });
            });
        }
    });
    let log = SESSION_LOG.get_or_init(Log::default).clone();
    let usb_mode_stop = std::sync::Arc::new(AtomicBool::new(false));
    flasher::watch_usb_mode(&ui, usb_mode_stop.clone());
    activity_log::refresh(&ui, &log);
    ui.on_refresh_firmware_mode({
        let weak = ui.as_weak();
        move || {
            if let Some(ui) = weak.upgrade() {
                flasher::refresh_usb_mode(&ui);
            }
        }
    });
    ui.on_restart_normally({
        let weak = ui.as_weak();
        let log = log.clone();
        move || {
            if let Some(ui) = weak.upgrade() {
                flasher::start_mode_action(&ui, &log, true);
            }
        }
    });
    ui.on_pick_firmware_clicked(|| {
        if !flasher::FLASH_BUSY.load(Ordering::SeqCst) {
            pick_firmware_file();
        }
    });
    ui.on_pick_flashloader_clicked(|slot| {
        if !flasher::FLASH_BUSY.load(Ordering::SeqCst) {
            pick_flashloader_files(slot);
        }
    });
    ui.on_install_firmware_clicked({
        let weak = ui.as_weak();
        let log = log.clone();
        move || {
            let Some(ui) = weak.upgrade() else { return };
            flasher::start_firmware_install(&ui, &log);
        }
    });
    let profiles: Vec<SharedString> = PROFILES.iter().map(|s| (*s).into()).collect();
    ui.set_profiles(ModelRc::new(VecModel::from(profiles)));
    let details: Vec<SharedString> = stadia_core::protocol::profile_details()
        .into_iter()
        .map(SharedString::from)
        .collect();
    ui.set_profile_details(ModelRc::new(VecModel::from(details)));
    let input_timer = slint::Timer::default();
    let input_ui = ui.as_weak();
    let timer_log = log.clone();
    input_timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(33),
        move || {
            let Some(ui) = input_ui.upgrade() else { return };
            flasher::FIRMWARE_PAGE_OPEN.store(
                ui.get_page() == 0 && ui.get_controller_sub() == 2,
                Ordering::Relaxed,
            );
            push_back_enabled(&ui);
            apply_pending_destination(&ui);
            if PENDING_USB_AUTOCONNECT.swap(false, Ordering::Relaxed)
                && !flasher::FLASH_BUSY.load(Ordering::SeqCst)
                && !ui.get_ble_busy()
                && !(ui.get_connected()
                    && ui.get_transport() == "USB HID"
                    && transport::usb_controller_attached())
            {
                ui.set_connect_open(false);
                ui.invoke_connect_clicked();
            }
            if let Some(entries) = take_expired_tuning(ui.get_ble_busy()) {
                spawn_ble(&ui, &timer_log, move || {
                    match flush_pending_tuning(entries) {
                        Ok((profile, record)) => {
                            Ok(BleOutcome::Tuning(Some(record), Some(profile)))
                        }
                        Err(error) => Ok(BleOutcome::TuningFailed(error)),
                    }
                });
            }
            if ACCENTS_DIRTY.swap(false, Ordering::Relaxed) {
                let raw = SYSTEM_ACCENTS.lock().unwrap();
                let low_chroma = raw.first().is_some_and(|argb| {
                    let r = ((argb >> 16) & 0xFF) as i32;
                    let g = ((argb >> 8) & 0xFF) as i32;
                    let b = (argb & 0xFF) as i32;
                    r.max(g).max(b) - r.min(g).min(b) < 28
                });
                let colors: Vec<slint::Color> = raw
                    .iter()
                    .map(|argb| slint::Color::from_argb_encoded(*argb))
                    .collect();
                drop(raw);
                ui.global::<M3Theme>().set_dynamic_low_chroma(low_chroma);
                ui.global::<M3Theme>()
                    .set_system_accents(ModelRc::new(VecModel::from(colors)));
            }
            let mode = ui.global::<M3Theme>().get_mode();
            if LAST_THEME.swap(mode, Ordering::Relaxed) != mode {
                save_pref("theme", mode);
            }
            let language = ui.get_language_index().clamp(0, 2);
            if LAST_LANGUAGE_UI.swap(language, Ordering::Relaxed) != language {
                SAVED_LANG.store(language, Ordering::Relaxed);
                set_language_choice(language);
                let _ = slint::select_bundled_translation(i18n::language());
                save_pref("lang", language);
                let details: Vec<SharedString> = stadia_core::protocol::profile_details()
                    .into_iter()
                    .map(SharedString::from)
                    .collect();
                ui.set_profile_details(ModelRc::new(VecModel::from(details)));
            }
            let dark = SYSTEM_DARK.load(Ordering::Relaxed);
            if ui.global::<M3Theme>().get_system_dark() != dark {
                ui.global::<M3Theme>().set_system_dark(dark);
            }
            let font_scale = f32::from_bits(FONT_SCALE.load(Ordering::Relaxed));
            if (ui.global::<M3Type>().get_font_scale() - font_scale).abs() > f32::EPSILON {
                ui.global::<M3Type>().set_font_scale(font_scale);
            }
            if PAD_DIRTY.swap(false, Ordering::Relaxed) {
                let axes = std::array::from_fn::<_, 6, _>(|index| {
                    f32::from_bits(PAD_AXES[index].load(Ordering::Relaxed))
                });
                let buttons = PAD_BUTTONS.load(Ordering::Relaxed);
                let pad_connected = PAD_CONNECTED.load(Ordering::Relaxed);
                ui.set_pad_connected(pad_connected);
                ui.set_pad_lx(axes[0]);
                ui.set_pad_ly(axes[1]);
                ui.set_pad_rx(axes[2]);
                ui.set_pad_ry(axes[3]);
                ui.set_pad_lt(axes[4]);
                ui.set_pad_rt(axes[5]);
                ui.set_pad_a(buttons & (1 << 0) != 0);
                ui.set_pad_b(buttons & (1 << 1) != 0);
                ui.set_pad_x(buttons & (1 << 2) != 0);
                ui.set_pad_y(buttons & (1 << 3) != 0);
                ui.set_pad_lb(buttons & (1 << 4) != 0);
                ui.set_pad_rb(buttons & (1 << 5) != 0);
                ui.set_pad_ls(buttons & (1 << 6) != 0);
                ui.set_pad_rs(buttons & (1 << 7) != 0);
                ui.set_pad_start(buttons & (1 << 8) != 0);
                ui.set_pad_back(buttons & (1 << 9) != 0);
                ui.set_pad_guide(buttons & (1 << 10) != 0);
                ui.set_pad_up(buttons & (1 << 11) != 0);
                ui.set_pad_down(buttons & (1 << 12) != 0);
                ui.set_pad_left(buttons & (1 << 13) != 0);
                ui.set_pad_right(buttons & (1 << 14) != 0);
                ui.set_pad_capture(buttons & (1 << 15) != 0);
                let names = [
                    "A", "B", "X", "Y", "LB", "RB", "L3", "R3", "Start", "Back", "Guide", "Up",
                    "Down", "Left", "Right", "Capture",
                ];
                let latency: [f32; 3] = std::array::from_fn(|index| {
                    f32::from_bits(PAD_LATENCY[index].load(Ordering::Relaxed))
                });
                ui.set_pad_latency(
                    if !pad_connected {
                        String::new()
                    } else if latency[2] >= 0.0 {
                        tf(
                            "Latency estimate ~{} ms · interval {} ms · data age {} ms",
                            &[
                                &format!("{:.1}", latency[2]),
                                &format!("{:.0}", latency[0]),
                                &format!("{:.0}", latency[1]),
                            ],
                        )
                    } else {
                        t("Latency estimate: measuring… move a stick")
                    }
                    .into(),
                );
                ui.set_pad_buttons(
                    names
                        .iter()
                        .enumerate()
                        .filter_map(|(index, name)| (buttons & (1 << index) != 0).then_some(*name))
                        .collect::<Vec<_>>()
                        .join(" · ")
                        .into(),
                );
            }
        },
    );

    ui.on_connect_clicked({
        let weak = ui.as_weak();
        let log = log.clone();
        move || {
            let Some(ui) = weak.upgrade() else { return };
            if flasher::FLASH_BUSY.load(Ordering::SeqCst) {
                return;
            }
            cancel_pending_tuning();
            spawn_with_access(
                &ui,
                &log,
                || usb_access("requestAccess"),
                || {
                    usb_open()?;
                    let b = usb_read_info()?;
                    let tuning = get_profile_tuning(usb_cmd, b.profile as u8);
                    let diagnostics = read_diagnostics(usb_cmd)
                        .unwrap_or_else(|e| tf("Diagnostics unavailable: {}", &[&e]));
                    Ok(BleOutcome::Connected(
                        b,
                        "USB HID",
                        tuning.ok(),
                        diagnostics,
                    ))
                },
            );
        }
    });
    ui.on_ble_connect_clicked({
        let weak = ui.as_weak();
        let log = log.clone();
        move || {
            let Some(ui) = weak.upgrade() else { return };
            cancel_pending_tuning();
            spawn_with_access(
                &ui,
                &log,
                || ble_access("requestBluetoothAccess"),
                || {
                    usb_forget()?;
                    let c = ble_open()?;
                    let b = ble_read_info(&c)?;
                    let tuning = get_profile_tuning(|op, p| c.cmd(op, p), b.profile as u8);
                    let diagnostics = read_diagnostics(|op, p| c.cmd(op, p))
                        .unwrap_or_else(|e| tf("Diagnostics unavailable: {}", &[&e]));
                    Ok(BleOutcome::Connected(b, "BLE", tuning.ok(), diagnostics))
                },
            );
        }
    });
    ui.on_profile_chosen({
        let weak = ui.as_weak();
        let log = log.clone();
        move |idx: i32| {
            let Some(ui) = weak.upgrade() else { return };
            let pending = drain_pending_tuning();
            if usb_is_open() {
                spawn_ble(&ui, &log, move || {
                    if let Err(error) = flush_tuning_first(pending) {
                        return Ok(BleOutcome::TuningFailed(error));
                    }
                    usb_set_profile(idx)
                });
            } else {
                spawn_ble(&ui, &log, move || {
                    if let Err(error) = flush_tuning_first(pending) {
                        return Ok(BleOutcome::TuningFailed(error));
                    }
                    ble_set_profile(idx)
                });
            }
        }
    });
    ui.on_save_clicked({
        let weak = ui.as_weak();
        let log = log.clone();
        move || {
            let Some(ui) = weak.upgrade() else { return };
            let pending = drain_pending_tuning();
            let mut snapshot = tuning_from_ui(&ui);
            if let Some(record) = snapshot.as_mut() {
                let profile = ui.get_current_profile();
                for entry in pending.iter().filter(|entry| entry.profile == profile) {
                    record[entry.key as usize] = entry.value as u8;
                    if entry.key == 3
                        && entry.value > entry.current_max
                        && !pending
                            .iter()
                            .any(|other| other.profile == profile && other.key == 4)
                    {
                        record[4] = entry.value as u8;
                    }
                }
            }
            let use_usb = usb_is_open();
            spawn_ble(&ui, &log, move || {
                if let Err(error) = flush_tuning_first(pending) {
                    return Ok(BleOutcome::TuningFailed(error));
                }
                let result = if use_usb {
                    usb_action(OP_SAVE, "save: OK")
                } else {
                    ble_action(OP_SAVE, "save: OK")
                };
                if result.is_ok() {
                    *SAVED_TUNING.lock().unwrap() = snapshot;
                }
                result
            });
        }
    });
    ui.on_diagnostics_clicked({
        let weak = ui.as_weak();
        let log = log.clone();
        move || {
            let Some(ui) = weak.upgrade() else { return };
            let pending = drain_pending_tuning();
            spawn_ble(&ui, &log, move || {
                if let Err(error) = flush_tuning_first(pending) {
                    return Ok(BleOutcome::TuningFailed(error));
                }
                read_diagnostics(current_cmd).map(BleOutcome::Diagnostics)
            });
        }
    });
    ui.on_host_log_clicked({
        let weak = ui.as_weak();
        let log = log.clone();
        move || {
            let Some(ui) = weak.upgrade() else { return };
            spawn_ble(&ui, &log, || host_log_with(current_cmd, false));
        }
    });
    ui.on_clear_host_log_clicked({
        let weak = ui.as_weak();
        let log = log.clone();
        move || {
            let Some(ui) = weak.upgrade() else { return };
            spawn_ble(&ui, &log, || host_log_with(current_cmd, true));
        }
    });
    ui.on_copy_host_log({
        let weak = ui.as_weak();
        move || {
            let Some(ui) = weak.upgrade() else { return };
            let text = ui.get_host_log_text();
            if !text.is_empty() {
                copy_text(&text);
                toast(&ui, &t("Host packet log copied"), false);
            }
        }
    });
    ui.on_calibrate_clicked({
        let weak = ui.as_weak();
        let log = log.clone();
        move || {
            let Some(ui) = weak.upgrade() else { return };
            spawn_ble(&ui, &log, || {
                calibration_step(
                    &[],
                    "stick calibration completed; keep sticks centered during the operation",
                )
            });
        }
    });
    ui.on_range_calibration_clicked({
        let weak = ui.as_weak();
        let log = log.clone();
        move |step: i32| {
            let Some(ui) = weak.upgrade() else { return };
            if !(1..=3).contains(&step) {
                return;
            }
            spawn_ble(&ui, &log, move || {
                calibration_step(
                    &[step as u8],
                    match step {
                        1 => "range calibration started; roll both sticks around their edges",
                        2 => "range calibration completed; save to keep it",
                        _ => "range calibration cancelled",
                    },
                )
            });
        }
    });
    ui.on_reset_calibration_clicked({
        let weak = ui.as_weak();
        let log = log.clone();
        move || {
            let Some(ui) = weak.upgrade() else { return };
            spawn_ble(&ui, &log, || {
                calibration_step(&[5], "calibration reset; save to keep it")
            });
        }
    });

    callbacks::bind_tuning_and_log(&ui, &log);
    let result = ui.run();
    usb_mode_stop.store(true, Ordering::Relaxed);
    flasher::FIRMWARE_PAGE_OPEN.store(false, Ordering::Relaxed);
    result.expect("ui run");
}

#[cfg(test)]
#[path = "../tests/unit/lib.rs"]
mod tests;
