use std::sync::atomic::Ordering;
use std::time::Duration;

use slint::ComponentHandle;
use stadia_core::protocol::{
    export_record, import_record, key as tkey, macro_write_payloads, MacroSlot, MacroStep,
    CAP_RECORD, CAP_RUMBLE, CAP_TUNING_V2, DEFAULT_RECORD, LEGACY_RECORD_LEN, MACRO_FORBIDDEN_BITS,
    MACRO_MAX_STEPS, MACRO_SLOTS, OPTION_DEBUG, OPTION_TOURNAMENT_LOCK, OP_INFO, OP_RESET, OP_SDP,
    OP_SET_MACRO, OP_SET_OPTIONS, OP_TEST_RUMBLE, RECORD_LEN, TUNING_LEN,
};

use crate::activity_log::{self, Log};
use crate::i18n::{t, tf};
use crate::jni_bridge::{bridge_string_action, copy_text, paste_text};
use crate::transport::{
    ble_action, read_macros_with, read_options_with, usb_action, usb_is_open, BleOutcome,
};
use crate::tuning::{
    cancel_pending_tuning, drain_pending_tuning, flush_tuning_first, load_macro_draft_from_session,
    queue_tuning, set_profile_tuning, sync_macro_ui, tuning_from_ui, write_record_span,
    PendingTuning,
};
use crate::worker::{spawn_ble, toast};
use crate::{
    current_cmd, AppWindow, BATTERY_PERCENT, MACRO_DRAFT, MACRO_SLOT, SAVED_TUNING, SESSION_CAPS,
};

pub(crate) fn bind_tuning_and_log(ui: &AppWindow, log: &Log) {
    ui.on_rumble_clicked({
        let weak = ui.as_weak();
        let log = log.clone();
        move |motor: i32| {
            let Some(ui) = weak.upgrade() else { return };
            if !(0..=2).contains(&motor) {
                return;
            }
            spawn_ble(&ui, &log, move || {
                let info = current_cmd(OP_INFO, &[])?;
                if info.status != 0 || info.payload.len() < 8 {
                    return Err(t("firmware INFO unavailable"));
                }
                let caps = u16::from_le_bytes([info.payload[6], info.payload[7]]);
                if caps & CAP_RUMBLE == 0 {
                    return Err(t("Firmware does not support rumble tests"));
                }
                let motors: &[u8] = if motor == 2 { &[0, 1] } else { &[motor as u8] };
                for (index, m) in motors.iter().enumerate() {
                    let reply = current_cmd(OP_TEST_RUMBLE, &[*m])?;
                    if reply.status != 0 {
                        return Err(tf("rumble status {}", &[&reply.status]));
                    }
                    if motors.len() > 1 && index == 0 {
                        std::thread::sleep(Duration::from_millis(250));
                    }
                }
                Ok(BleOutcome::Log(t(match motor {
                    0 => "left rumble test sent",
                    1 => "right rumble test sent",
                    _ => "rumble test sent",
                })))
            });
        }
    });
    ui.on_tuning_changed({
        let weak = ui.as_weak();
        move |key: i32, value: i32| {
            let Some(ui) = weak.upgrade() else { return };
            let profile = ui.get_current_profile();
            if !(0..5).contains(&profile)
                || !(0..RECORD_LEN as i32).contains(&key)
                || !(0..=u8::MAX as i32).contains(&value)
            {
                return;
            }
            let record = tuning_from_ui(&ui);
            queue_tuning(PendingTuning {
                profile,
                key,
                value,
                current_min: record.map(|record| i32::from(record[3])).unwrap_or(0),
                current_max: record.map(|record| i32::from(record[4])).unwrap_or(100),
            });
        }
    });
    ui.on_set_option_clicked({
        let weak = ui.as_weak();
        let log = log.clone();
        move |bit: i32, on: bool| {
            let Some(ui) = weak.upgrade() else { return };
            let bit = bit as u8;
            spawn_ble(&ui, &log, move || {
                let reply = current_cmd(OP_SET_OPTIONS, &[bit, if on { bit } else { 0 }])?;
                if reply.status != 0 {
                    return Err(tf("option write status {}", &[&reply.status]));
                }
                let caps = SESSION_CAPS.load(Ordering::Relaxed) as u16;
                let mut cmd = current_cmd;
                let opts = read_options_with(&mut cmd, caps);
                let msg = if bit == OPTION_DEBUG {
                    Some(if on {
                        t("Debug mode on · the controller reconnects with a serial console")
                    } else {
                        t("Debug mode off · the controller reconnects")
                    })
                } else if bit == OPTION_TOURNAMENT_LOCK && on {
                    Some(t(
                        "Tournament lock on · hold Capture + Options + Menu for 2 s on the controller to unlock",
                    ))
                } else {
                    None
                };
                Ok(BleOutcome::Options(opts, msg))
            });
        }
    });
    ui.on_reset_buttons_clicked({
        let weak = ui.as_weak();
        let log = log.clone();
        move || {
            let Some(ui) = weak.upgrade() else { return };
            let profile = ui.get_current_profile();
            if !(0..5).contains(&profile) {
                return;
            }
            let Some(record) = tuning_from_ui(&ui) else {
                return;
            };
            let pending = drain_pending_tuning();
            spawn_ble(&ui, &log, move || {
                if let Err(error) = flush_tuning_first(pending) {
                    return Ok(BleOutcome::TuningFailed(error));
                }
                let caps = SESSION_CAPS.load(Ordering::Relaxed) as u16;
                let mut target = record;
                for i in 0..16 {
                    target[tkey::REMAP + i] = i as u8;
                }
                let mut cmd = current_cmd;
                let updated = if caps & (CAP_TUNING_V2 | CAP_RECORD) != 0 {
                    write_record_span(
                        &mut cmd,
                        profile as u8,
                        caps,
                        tkey::REMAP,
                        &target[tkey::REMAP..tkey::REMAP + 16],
                    )?
                } else {
                    let mut last = target;
                    for i in 0..16 {
                        last = set_profile_tuning(
                            &mut cmd,
                            profile as u8,
                            (tkey::REMAP + i) as u8,
                            i as u8,
                        )?;
                    }
                    last
                };
                Ok(BleOutcome::Tuning(Some(updated), Some(profile)))
            });
        }
    });
    ui.on_swap_buttons({
        let weak = ui.as_weak();
        let log = log.clone();
        move |a: i32, b: i32| {
            let Some(ui) = weak.upgrade() else { return };
            let profile = ui.get_current_profile();
            if !(0..5).contains(&profile) || !(0..16).contains(&a) || !(0..16).contains(&b) {
                return;
            }
            let Some(record) = tuning_from_ui(&ui) else {
                return;
            };
            let va = record[tkey::REMAP + a as usize];
            let vb = record[tkey::REMAP + b as usize];
            let pending = drain_pending_tuning();
            spawn_ble(&ui, &log, move || {
                if let Err(error) = flush_tuning_first(pending) {
                    return Ok(BleOutcome::TuningFailed(error));
                }
                let caps = SESSION_CAPS.load(Ordering::Relaxed) as u16;
                let updated = if caps & (CAP_TUNING_V2 | CAP_RECORD) != 0 {
                    let mut target = record;
                    target[tkey::REMAP + a as usize] = vb;
                    target[tkey::REMAP + b as usize] = va;
                    let first = tkey::REMAP + a.min(b) as usize;
                    let last = tkey::REMAP + a.max(b) as usize;
                    let mut cmd = current_cmd;
                    write_record_span(&mut cmd, profile as u8, caps, first, &target[first..=last])?
                } else {
                    let mut cmd = current_cmd;
                    let _ = set_profile_tuning(
                        &mut cmd,
                        profile as u8,
                        (tkey::REMAP + a as usize) as u8,
                        vb,
                    )?;
                    set_profile_tuning(
                        &mut cmd,
                        profile as u8,
                        (tkey::REMAP + b as usize) as u8,
                        va,
                    )?
                };
                Ok(BleOutcome::Tuning(Some(updated), Some(profile)))
            });
        }
    });
    ui.on_export_tuning_code({
        let weak = ui.as_weak();
        move || {
            let Some(ui) = weak.upgrade() else { return };
            let Some(record) = tuning_from_ui(&ui) else {
                return;
            };
            let code = export_record(&record);
            copy_text(&code);
            toast(&ui, &t("Settings code copied"), false);
        }
    });
    ui.on_import_tuning_code({
        let weak = ui.as_weak();
        let log = log.clone();
        move || {
            let Some(ui) = weak.upgrade() else { return };
            let profile = ui.get_current_profile();
            if !(0..5).contains(&profile) {
                return;
            }
            let text = paste_text();
            let Some(imported) = import_record(&text) else {
                toast(
                    &ui,
                    &t("Clipboard does not contain a valid settings code"),
                    true,
                );
                return;
            };
            cancel_pending_tuning();
            spawn_ble(&ui, &log, move || {
                let caps = SESSION_CAPS.load(Ordering::Relaxed) as u16;
                let mut cmd = current_cmd;
                let record = if caps & CAP_TUNING_V2 != 0 {
                    write_record_span(&mut cmd, profile as u8, caps, 0, &imported)?
                } else if caps & CAP_RECORD != 0 {
                    write_record_span(
                        &mut cmd,
                        profile as u8,
                        caps,
                        0,
                        &imported[..LEGACY_RECORD_LEN],
                    )?
                } else {
                    let mut r = imported;
                    for (k, &v) in imported[..TUNING_LEN].iter().enumerate() {
                        r = set_profile_tuning(&mut cmd, profile as u8, k as u8, v)?;
                    }
                    r
                };
                Ok(BleOutcome::Tuning(Some(record), Some(profile)))
            });
            toast(&ui, &t("Settings code applied; save to keep it"), false);
        }
    });
    ui.on_macro_select({
        let weak = ui.as_weak();
        move |slot: i32| {
            let Some(ui) = weak.upgrade() else { return };
            let clamped = slot.clamp(0, (MACRO_SLOTS - 1) as i32);
            MACRO_SLOT.store(clamped, Ordering::Relaxed);
            load_macro_draft_from_session(clamped as usize);
            sync_macro_ui(&ui);
        }
    });
    ui.on_macro_set_enabled({
        let weak = ui.as_weak();
        move |on: bool| {
            let Some(ui) = weak.upgrade() else { return };
            let mut guard = MACRO_DRAFT.lock().unwrap();
            let draft = guard.get_or_insert_with(MacroSlot::default);
            draft.enabled = on;
            drop(guard);
            sync_macro_ui(&ui);
        }
    });
    ui.on_macro_toggle_trigger({
        let weak = ui.as_weak();
        move |bit: i32| {
            let Some(ui) = weak.upgrade() else { return };
            if !(0..17).contains(&bit) {
                return;
            }
            let mask = 1u32 << bit;
            if mask & MACRO_FORBIDDEN_BITS != 0 {
                return;
            }
            let mut guard = MACRO_DRAFT.lock().unwrap();
            let draft = guard.get_or_insert_with(MacroSlot::default);
            draft.trigger = (draft.trigger ^ mask) & !MACRO_FORBIDDEN_BITS;
            drop(guard);
            sync_macro_ui(&ui);
        }
    });
    ui.on_macro_add_step({
        let weak = ui.as_weak();
        move |buttons: i32,
              lx: i32,
              ly: i32,
              rx: i32,
              ry: i32,
              lt: i32,
              rt: i32,
              duration_ms: i32| {
            let Some(ui) = weak.upgrade() else { return };
            let mut guard = MACRO_DRAFT.lock().unwrap();
            let draft = guard.get_or_insert_with(MacroSlot::default);
            if draft.steps.len() >= MACRO_MAX_STEPS {
                drop(guard);
                toast(&ui, &t("Macro step limit reached (32)"), true);
                return;
            }
            draft.steps.push(MacroStep {
                buttons: (buttons as u32) & !MACRO_FORBIDDEN_BITS,
                lx: lx.clamp(-100, 100) as i8,
                ly: ly.clamp(-100, 100) as i8,
                rx: rx.clamp(-100, 100) as i8,
                ry: ry.clamp(-100, 100) as i8,
                lt: lt.clamp(0, 100) as u8,
                rt: rt.clamp(0, 100) as u8,
                duration_ms: ((duration_ms.clamp(10, 2550) / 10) * 10) as u16,
            });
            drop(guard);
            sync_macro_ui(&ui);
        }
    });
    ui.on_macro_remove_step({
        let weak = ui.as_weak();
        move |index: i32| {
            let Some(ui) = weak.upgrade() else { return };
            let mut guard = MACRO_DRAFT.lock().unwrap();
            let draft = guard.get_or_insert_with(MacroSlot::default);
            if let Ok(i) = usize::try_from(index) {
                if i < draft.steps.len() {
                    draft.steps.remove(i);
                }
            }
            drop(guard);
            sync_macro_ui(&ui);
        }
    });
    ui.on_macro_clear_steps({
        let weak = ui.as_weak();
        move || {
            let Some(ui) = weak.upgrade() else { return };
            let mut guard = MACRO_DRAFT.lock().unwrap();
            let draft = guard.get_or_insert_with(MacroSlot::default);
            draft.steps.clear();
            drop(guard);
            sync_macro_ui(&ui);
        }
    });
    ui.on_macro_save({
        let weak = ui.as_weak();
        let log = log.clone();
        move || {
            let Some(ui) = weak.upgrade() else { return };
            let slot = MACRO_SLOT
                .load(Ordering::Relaxed)
                .clamp(0, (MACRO_SLOTS - 1) as i32) as u8;
            let draft = MACRO_DRAFT.lock().unwrap().clone().unwrap_or_default();
            if !draft.valid() {
                toast(
                    &ui,
                    &t("This macro cannot be saved: check the trigger and steps"),
                    true,
                );
                return;
            }
            spawn_ble(&ui, &log, move || {
                for payload in macro_write_payloads(slot, &draft.encode()) {
                    let reply = current_cmd(OP_SET_MACRO, &payload)?;
                    if reply.status != 0 {
                        return Err(tf("macro write status {}", &[&reply.status]));
                    }
                }
                let caps = SESSION_CAPS.load(Ordering::Relaxed) as u16;
                let mut cmd = current_cmd;
                let slots = read_macros_with(&mut cmd, caps).unwrap_or_default();
                let msg = tf(
                    "Macro {} saved · {} steps",
                    &[&(slot + 1), &draft.steps.len()],
                );
                Ok(BleOutcome::MacroSaved(slot, slots, msg))
            });
        }
    });
    ui.on_tuning_revert({
        let weak = ui.as_weak();
        let log = log.clone();
        move || {
            let Some(ui) = weak.upgrade() else { return };
            let profile = ui.get_current_profile();
            if !(0..5).contains(&profile) {
                return;
            }
            cancel_pending_tuning();
            let Some(saved) = *SAVED_TUNING.lock().unwrap() else {
                return;
            };
            let current = tuning_from_ui(&ui);
            spawn_ble(&ui, &log, move || {
                let caps = SESSION_CAPS.load(Ordering::Relaxed) as u16;
                let mut cmd = current_cmd;
                let mut record = saved;
                if caps & CAP_TUNING_V2 != 0 {
                    record = write_record_span(&mut cmd, profile as u8, caps, 0, &saved)?;
                } else if caps & CAP_RECORD != 0 {
                    record = write_record_span(
                        &mut cmd,
                        profile as u8,
                        caps,
                        0,
                        &saved[..LEGACY_RECORD_LEN],
                    )?;
                } else {
                    let mut keys: Vec<usize> = (0..TUNING_LEN).collect();
                    if saved[4] > saved[3] {
                        keys.sort_by_key(|&key| if key == 4 { 0 } else { 1 });
                    }
                    for key in keys {
                        if current.is_none_or(|c| c[key] != saved[key]) {
                            record =
                                set_profile_tuning(&mut cmd, profile as u8, key as u8, saved[key])?;
                        }
                    }
                }
                Ok(BleOutcome::Reverted(record))
            });
        }
    });
    ui.on_copy_log({
        let log = log.clone();
        let weak = ui.as_weak();
        move || {
            let Some(ui) = weak.upgrade() else { return };
            let text = activity_log::export_results(&ui, &log);
            if !text.is_empty() {
                copy_text(&text);
                ui.invoke_log_feedback(t("Results copied").into(), false);
            }
        }
    });
    ui.on_copy_log_entry({
        let weak = ui.as_weak();
        move |entry| {
            copy_text(&activity_log::format_entry(&entry));
            if let Some(ui) = weak.upgrade() {
                ui.invoke_log_feedback(t("Entry copied").into(), false);
            }
        }
    });
    ui.on_share_log({
        let weak = ui.as_weak();
        let log = log.clone();
        move || {
            let Some(ui) = weak.upgrade() else { return };
            let text = activity_log::export_results(&ui, &log);
            if !text.is_empty() {
                bridge_string_action("shareLog", &text);
            }
        }
    });
    ui.on_log_filter_changed({
        let weak = ui.as_weak();
        let log = log.clone();
        move || {
            if let Some(ui) = weak.upgrade() {
                activity_log::refresh(&ui, &log);
            }
        }
    });
    ui.on_tuning_reset({
        let weak = ui.as_weak();
        let log = log.clone();
        move || {
            let Some(ui) = weak.upgrade() else { return };
            let profile = ui.get_current_profile();
            if !(0..5).contains(&profile) {
                return;
            }
            cancel_pending_tuning();
            spawn_ble(&ui, &log, move || {
                let caps = SESSION_CAPS.load(Ordering::Relaxed) as u16;
                let mut cmd = current_cmd;
                let record = if caps & CAP_TUNING_V2 != 0 {
                    write_record_span(&mut cmd, profile as u8, caps, 0, &DEFAULT_RECORD)?
                } else if caps & CAP_RECORD != 0 {
                    write_record_span(
                        &mut cmd,
                        profile as u8,
                        caps,
                        0,
                        &DEFAULT_RECORD[..LEGACY_RECORD_LEN],
                    )?
                } else {
                    let defaults: [u8; 8] = [4, 0, 0, 0, 100, 100, 3, 10];
                    let mut record = None;
                    for (key, value) in defaults.iter().enumerate() {
                        record = Some(set_profile_tuning(
                            &mut cmd,
                            profile as u8,
                            key as u8,
                            *value,
                        )?);
                    }
                    for button in 0..17u8 {
                        record = Some(set_profile_tuning(
                            &mut cmd,
                            profile as u8,
                            button + 8,
                            button,
                        )?);
                    }
                    record.ok_or_else(|| t("firmware INFO unavailable"))?
                };
                Ok(BleOutcome::Tuning(Some(record), Some(profile)))
            });
        }
    });
    ui.on_remap_changed({
        let weak = ui.as_weak();
        let log = log.clone();
        move |button: i32, target: i32| {
            let Some(ui) = weak.upgrade() else { return };
            let profile = ui.get_current_profile();
            if !(0..5).contains(&profile)
                || !(0..17).contains(&target)
                || !(0..17).contains(&button)
            {
                return;
            }
            let pending = drain_pending_tuning();
            spawn_ble(&ui, &log, move || {
                if let Err(error) = flush_tuning_first(pending) {
                    return Ok(BleOutcome::TuningFailed(error));
                }
                let mut cmd = current_cmd;
                let record =
                    set_profile_tuning(&mut cmd, profile as u8, (button + 8) as u8, target as u8)?;
                Ok(BleOutcome::Tuning(Some(record), Some(profile)))
            });
        }
    });
    ui.on_reset_clicked({
        let weak = ui.as_weak();
        let log = log.clone();
        move || {
            let Some(ui) = weak.upgrade() else { return };
            cancel_pending_tuning();
            if usb_is_open() {
                spawn_ble(&ui, &log, || usb_action(OP_RESET, "reset: OK"));
            } else {
                spawn_ble(&ui, &log, || ble_action(OP_RESET, "reset: OK"));
            }
        }
    });
    ui.on_sdp_clicked({
        let weak = ui.as_weak();
        let log = log.clone();
        move || {
            let Some(ui) = weak.upgrade() else { return };
            let percent = BATTERY_PERCENT.load(Ordering::Relaxed);
            if percent >= 0
                && stadia_core::fuse_checks::flash_battery_check(Some(percent as u8))
                    != stadia_core::fuse_checks::FlashBatteryVerdict::Ok
            {
                toast(
                    &ui,
                    &tf(
                        "Battery {}% is below {}%: charge the controller before flashing",
                        &[
                            &percent,
                            &stadia_core::fuse_checks::MIN_FLASH_BATTERY_PERCENT,
                        ],
                    ),
                    true,
                );
                return;
            }
            cancel_pending_tuning();
            if usb_is_open() {
                crate::flasher::start_mode_action(&ui, &log, false);
            } else {
                spawn_ble(&ui, &log, || ble_action(OP_SDP, "reboot to SDP"));
            }
        }
    });

    ui.on_clear_log_clicked({
        let weak = ui.as_weak();
        let log = log.clone();
        move || {
            let Some(ui) = weak.upgrade() else { return };
            log.lock().unwrap().clear();
            activity_log::refresh(&ui, &log);
            ui.invoke_log_feedback(t("Log cleared").into(), false);
        }
    });
}
