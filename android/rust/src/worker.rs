use std::sync::atomic::Ordering;
use std::sync::Mutex;
use std::time::Duration;

use slint::{ComponentHandle, ModelRc, VecModel};
use stadia_core::protocol::MACRO_SLOTS;

use crate::activity_log::{self, Log};
use crate::i18n::{t, tf};
use crate::jni_bridge::{attach_jvm_thread, perform_haptic};
use crate::transport::BleOutcome;
use crate::tuning::{
    load_macro_draft_from_session, sync_macro_ui, sync_session_caps_ui, tuning_from_ui,
};
use crate::{
    AppWindow, BATTERY_CHARGING, BATTERY_PERCENT, MACRO_SLOT, PENDING_DESTINATION, SAVED_TUNING,
    SESSION_CAPS, SESSION_MACROS, SESSION_OPTIONS,
};

fn capitalize(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

pub(crate) fn toast(ui: &AppWindow, text: &str, error: bool) {
    perform_haptic(if error { 5 } else { 1 });
    ui.invoke_show_toast(capitalize(text).into(), error);
}

pub(crate) fn sync_battery(ui: &AppWindow) {
    ui.set_battery_percent(BATTERY_PERCENT.load(Ordering::Relaxed));
    ui.set_battery_charging(BATTERY_CHARGING.load(Ordering::Relaxed));
}

pub(crate) fn apply_pending_destination(ui: &AppWindow) {
    let destination = PENDING_DESTINATION.swap(-1, Ordering::Relaxed);
    if !(0..=2).contains(&destination) {
        return;
    }
    // Sheets/dialogs draw above the pages, so a destination opened
    // under one would stay invisible: close every overlay first.
    ui.set_connect_open(false);
    ui.set_calibrate_open(false);
    ui.set_info_open(false);
    ui.set_report_open(false);
    ui.set_host_log_open(false);
    ui.set_reset_armed(false);
    ui.set_reset_defaults_armed(false);
    ui.set_sdp_armed(false);
    match destination {
        0 => {
            ui.set_settings_open(false);
            ui.set_activity_log_open(true);
        }
        1 => {
            ui.set_activity_log_open(false);
            ui.set_settings_open(true);
        }
        _ => {
            ui.set_activity_log_open(false);
            ui.set_settings_open(false);
            ui.invoke_navigate_tab(2);
        }
    }
}

/// Serializes controller operations so frames never interleave.
static CONTROLLER_OP_LOCK: Mutex<()> = Mutex::new(());

/// Runs a blocking controller operation on a worker thread; UI updates
/// happen on the Slint event loop, so the UI never hits the ANR watchdog.
pub(crate) fn spawn_ble<F>(ui: &AppWindow, log: &Log, f: F)
where
    F: FnOnce() -> Result<BleOutcome, String> + Send + 'static,
{
    spawn_with_access(ui, log, || Ok(()), f);
}

pub(crate) fn spawn_with_access<F>(
    ui: &AppWindow,
    log: &Log,
    prepare: fn() -> Result<(), String>,
    f: F,
) where
    F: FnOnce() -> Result<BleOutcome, String> + Send + 'static,
{
    let weak = ui.as_weak();
    let log = log.clone();
    ui.set_ble_busy(true);
    std::thread::spawn(move || {
        let access = prepare();
        let started_transport = access.is_ok();
        // Operations that must observe queued tuning edits flush them
        // inside their own worker instead of relying on lock order.
        let res = access.and_then(|()| {
            let _guard = CONTROLLER_OP_LOCK
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            run_transport(f)
        });
        let _ = slint::invoke_from_event_loop(move || {
            let Some(ui) = weak.upgrade() else { return };
            ui.set_ble_busy(false);
            match res {
                Ok(BleOutcome::Connected(b, transport, tuning, diagnostics)) => {
                    SESSION_CAPS.store(u32::from(b.caps), Ordering::Relaxed);
                    *SESSION_OPTIONS.lock().unwrap() = b.options;
                    *SESSION_MACROS.lock().unwrap() = b.macros;
                    load_macro_draft_from_session(
                        MACRO_SLOT
                            .load(Ordering::Relaxed)
                            .clamp(0, (MACRO_SLOTS - 1) as i32) as usize,
                    );
                    ui.set_connected(true);
                    ui.set_transport(transport.into());
                    ui.set_info_text(b.info.into());
                    ui.set_current_profile(b.profile);
                    ui.set_tuning_values(ModelRc::new(VecModel::from(
                        tuning
                            .map(|values| values.into_iter().map(i32::from).collect::<Vec<_>>())
                            .unwrap_or_default(),
                    )));
                    ui.set_diagnostics_text(diagnostics.into());
                    sync_session_caps_ui(&ui);
                    sync_battery(&ui);
                    *SAVED_TUNING.lock().unwrap() = tuning_from_ui(&ui);
                    let message = tf("connected ({})", &[&transport]);
                    toast(&ui, &message, false);
                    activity_log::push(&ui, &log, message, false);
                }
                Ok(BleOutcome::Profile(idx, msg, tuning, diagnostics, caps, options, macros)) => {
                    SESSION_CAPS.store(u32::from(caps), Ordering::Relaxed);
                    *SESSION_OPTIONS.lock().unwrap() = options;
                    *SESSION_MACROS.lock().unwrap() = macros;
                    load_macro_draft_from_session(
                        MACRO_SLOT
                            .load(Ordering::Relaxed)
                            .clamp(0, (MACRO_SLOTS - 1) as i32) as usize,
                    );
                    ui.set_current_profile(idx);
                    ui.set_tuning_values(ModelRc::new(VecModel::from(
                        tuning
                            .map(|values| values.into_iter().map(i32::from).collect::<Vec<_>>())
                            .unwrap_or_default(),
                    )));
                    ui.set_diagnostics_text(diagnostics.into());
                    sync_session_caps_ui(&ui);
                    sync_battery(&ui);
                    *SAVED_TUNING.lock().unwrap() = tuning_from_ui(&ui);
                    toast(&ui, &msg, false);
                    activity_log::push(&ui, &log, msg, false);
                }
                Ok(BleOutcome::Options(options, message)) => {
                    *SESSION_OPTIONS.lock().unwrap() = options;
                    sync_session_caps_ui(&ui);
                    if let Some(msg) = message {
                        toast(&ui, &msg, false);
                        activity_log::push(&ui, &log, msg, false);
                    }
                }
                Ok(BleOutcome::MacroSaved(slot, slots, message)) => {
                    *SESSION_MACROS.lock().unwrap() = Some(slots);
                    load_macro_draft_from_session(usize::from(slot));
                    sync_macro_ui(&ui);
                    toast(&ui, &message, false);
                    activity_log::push(&ui, &log, message, false);
                }
                Ok(BleOutcome::Diagnostics(text)) => {
                    ui.set_diagnostics_text(text.clone().into());
                    sync_battery(&ui);
                    activity_log::push(&ui, &log, text, false);
                }
                Ok(BleOutcome::HostLog(text, summary, error)) => {
                    ui.set_host_log_text(text.clone().into());
                    ui.set_host_log_open(true);
                    toast(&ui, &summary, error);
                    // One multi-line entry: the activity log's copy/share
                    // actions then copy the whole host packet log at once.
                    activity_log::push(&ui, &log, text, error);
                }
                Ok(BleOutcome::Tuning(tuning, profile)) => {
                    // A stale profile's record must not overwrite the
                    // current profile's tuning view.
                    if profile.is_none_or(|p| p == ui.get_current_profile()) {
                        if let Some(values) = tuning {
                            ui.set_tuning_values(ModelRc::new(VecModel::from(
                                values.into_iter().map(i32::from).collect::<Vec<_>>(),
                            )));
                        }
                    }
                }
                Ok(BleOutcome::TuningFailed(error)) => {
                    // The flushing action was aborted and its entries
                    // parked; restore the Save bar the click hid.
                    ui.set_unsaved(true);
                    toast(&ui, &error, true);
                    activity_log::push(&ui, &log, error, true);
                }
                Ok(BleOutcome::Log(msg)) => {
                    toast(&ui, &msg, false);
                    activity_log::push(&ui, &log, msg, false);
                }
                Ok(BleOutcome::Reverted(values)) => {
                    ui.set_tuning_values(ModelRc::new(VecModel::from(
                        values.into_iter().map(i32::from).collect::<Vec<_>>(),
                    )));
                    ui.set_unsaved(false);
                    let msg = t("Changes undone");
                    toast(&ui, &msg, false);
                    activity_log::push(&ui, &log, msg, false);
                }
                Err(e) => {
                    // Refusing access to a new transport leaves an existing session usable.
                    if started_transport {
                        SESSION_CAPS.store(0, Ordering::Relaxed);
                        *SESSION_OPTIONS.lock().unwrap() = None;
                        *SESSION_MACROS.lock().unwrap() = None;
                        ui.set_connected(false);
                        ui.set_transport("".into());
                        BATTERY_PERCENT.store(-1, Ordering::Relaxed);
                        sync_session_caps_ui(&ui);
                        sync_battery(&ui);
                    }
                    toast(&ui, &e, true);
                    activity_log::push(&ui, &log, e, true);
                }
            }
        });
    });
}

fn run_transport<F>(f: F) -> Result<BleOutcome, String>
where
    F: FnOnce() -> Result<BleOutcome, String> + Send + 'static,
{
    // Run the blocking GATT work in an inner thread so a system-owned
    // connection (e.g. HID gamepad) cannot leave the UI stuck forever.
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        // Keep the worker attached to the JVM for the whole operation
        // (connect + discover + write/read), not just ble_open().
        attach_jvm_thread();
        // A panic here must not take the whole app down.
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f))
            .unwrap_or_else(|_| Err(t("Unexpected error while talking to the controller")));
        let _ = tx.send(result);
    });
    match rx.recv_timeout(Duration::from_secs(30)) {
        Ok(r) => r,
        Err(_) => Err(t("timeout (controller busy / connected as gamepad?)")),
    }
}
