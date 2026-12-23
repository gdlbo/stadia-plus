use std::collections::BTreeMap;
use std::sync::atomic::Ordering;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use slint::{ModelRc, SharedString, VecModel};
use stadia_core::protocol::{
    extend_record, key as tkey, parse_record, record_write, MacroStep, Response as Rsp,
    CAP_PROFILE_TUNING, CAP_RECORD, CAP_TUNING, CAP_TUNING_V2, LEGACY_RECORD_LEN, MACRO_SLOTS,
    OP_GET_PROFILE_RECORD, OP_GET_PROFILE_RECORD_V2, OP_GET_PROFILE_TUNING, OP_GET_TUNING, OP_INFO,
    OP_SET_PROFILE_RECORD, OP_SET_PROFILE_RECORD_V2, OP_SET_PROFILE_TUNING, OP_SET_TUNING,
    RECORD_LEN, TUNING_LEN,
};

use crate::i18n::{t, tf};
use crate::transport::{ble_open, usb_cmd, usb_is_open};
use crate::{AppWindow, MACRO_DRAFT, MACRO_SLOT, SESSION_CAPS, SESSION_MACROS, SESSION_OPTIONS};

/// Full tuning record for the UI model. Legacy firmware only carries
/// the first `TUNING_LEN` keys; `extend_record` fills the rest, with
/// the right stick inheriting the single deadzone and curve.
pub(crate) type TuningRecord = [u8; RECORD_LEN];

fn macro_step_summary(index: usize, step: &MacroStep) -> String {
    const NAMES: [&str; 17] = [
        "A",
        "B",
        "X",
        "Y",
        "LB",
        "RB",
        "LS",
        "RS",
        "Start",
        "Back",
        "Stadia",
        "Up",
        "Down",
        "Left",
        "Right",
        "Capture",
        "Assistant",
    ];
    let buttons: Vec<&str> = NAMES
        .iter()
        .enumerate()
        .filter_map(|(bit, name)| (step.buttons & (1u32 << bit) != 0).then_some(*name))
        .collect();
    let label = if buttons.is_empty() {
        "−".to_string()
    } else {
        buttons.join("+")
    };
    format!("{}. {} · {} ms", index + 1, label, step.duration_ms)
}

pub(crate) fn sync_macro_ui(ui: &AppWindow) {
    let slot = MACRO_SLOT
        .load(Ordering::Relaxed)
        .clamp(0, (MACRO_SLOTS - 1) as i32) as usize;
    let supported = SESSION_MACROS.lock().unwrap().is_some();
    let draft = MACRO_DRAFT.lock().unwrap().clone().unwrap_or_default();
    let steps: Vec<SharedString> = draft
        .steps
        .iter()
        .enumerate()
        .map(|(i, s)| macro_step_summary(i, s).into())
        .collect();
    ui.set_has_macros(supported);
    ui.set_macro_slot(slot as i32);
    ui.set_macro_enabled(draft.enabled);
    ui.set_macro_trigger(draft.trigger as i32);
    ui.set_macro_steps(ModelRc::new(VecModel::from(steps)));
}

pub(crate) fn load_macro_draft_from_session(slot: usize) {
    let next = SESSION_MACROS
        .lock()
        .unwrap()
        .as_ref()
        .and_then(|slots| slots.get(slot).cloned())
        .unwrap_or_default();
    *MACRO_DRAFT.lock().unwrap() = Some(next);
}

pub(crate) fn sync_session_caps_ui(ui: &AppWindow) {
    let caps = SESSION_CAPS.load(Ordering::Relaxed) as u16;
    let options = *SESSION_OPTIONS.lock().unwrap();
    ui.set_has_extended_tuning(caps & CAP_RECORD != 0 || caps & CAP_TUNING_V2 != 0);
    ui.set_has_socd(caps & CAP_TUNING_V2 != 0);
    ui.set_options(options.map_or(-1, |o| i32::from(o.value)));
    ui.set_options_supported(options.map_or(0, |o| i32::from(o.supported)));
    ui.set_console_active(options.is_some_and(|o| o.console_active));
    sync_macro_ui(ui);
}

/// Whole record of one profile, preferring schema v2 (50 keys) when
/// supported, then schema v1 (36 keys). `None` when the firmware has no
/// record op or the reply does not parse; callers fall back to legacy keys.
fn read_profile_record_with_caps(
    cmd: &mut impl FnMut(u8, &[u8]) -> Result<Rsp, String>,
    profile: u8,
    caps: u16,
) -> Option<TuningRecord> {
    if caps & CAP_TUNING_V2 != 0 {
        if let Ok(reply) = cmd(OP_GET_PROFILE_RECORD_V2, &[profile]) {
            if reply.status == 0 {
                if let Some((confirmed, record)) = parse_record(&reply.payload) {
                    if confirmed == profile {
                        return Some(record);
                    }
                }
            }
        }
    }
    let reply = cmd(OP_GET_PROFILE_RECORD, &[profile]).ok()?;
    if reply.status != 0 {
        return None;
    }
    let (confirmed, record) = parse_record(&reply.payload)?;
    (confirmed == profile).then_some(record)
}

pub(crate) fn write_record_span(
    cmd: &mut impl FnMut(u8, &[u8]) -> Result<Rsp, String>,
    profile: u8,
    caps: u16,
    first: usize,
    values: &[u8],
) -> Result<TuningRecord, String> {
    let op = if caps & CAP_TUNING_V2 != 0 {
        OP_SET_PROFILE_RECORD_V2
    } else {
        OP_SET_PROFILE_RECORD
    };
    let reply = cmd(op, &record_write(profile, first, values))?;
    if reply.status != 0 {
        return Err(tf("tuning write status {}", &[&reply.status]));
    }
    let (confirmed, record) =
        parse_record(&reply.payload).ok_or_else(|| t("invalid profile tuning confirmation"))?;
    if confirmed != profile {
        return Err(t("Controller confirmed a different profile"));
    }
    Ok(record)
}

pub(crate) fn get_profile_tuning(
    mut cmd: impl FnMut(u8, &[u8]) -> Result<Rsp, String>,
    profile: u8,
) -> Result<TuningRecord, String> {
    let info = cmd(OP_INFO, &[])?;
    if info.status != 0 || info.payload.len() < 8 {
        return Err(t("firmware INFO unavailable"));
    }
    let caps = u16::from_le_bytes([info.payload[6], info.payload[7]]);
    let profile_tuning = info.payload[5] & 0x10 != 0 || caps & CAP_PROFILE_TUNING != 0;
    if profile_tuning {
        if let Some(record) = read_profile_record_with_caps(&mut cmd, profile, caps) {
            return Ok(record);
        }
    }
    let (op, payload) = if profile_tuning {
        (OP_GET_PROFILE_TUNING, vec![profile])
    } else if caps & CAP_TUNING != 0 {
        (OP_GET_TUNING, Vec::new())
    } else {
        return Err(t("Firmware does not support tuning"));
    };
    let r = cmd(op, &payload)?;
    if r.status != 0 {
        return Err(tf("tuning read status {}", &[&r.status]));
    }
    let bytes = if op == OP_GET_PROFILE_TUNING {
        if r.payload.len() != TUNING_LEN + 1 || r.payload[0] != profile {
            return Err(t("invalid profile tuning response"));
        }
        &r.payload[1..]
    } else {
        r.payload.as_slice()
    };
    let legacy: [u8; TUNING_LEN] = bytes
        .try_into()
        .map_err(|_| "invalid tuning record".to_string())?;
    Ok(extend_record(&legacy))
}

pub(crate) fn set_profile_tuning(
    mut cmd: impl FnMut(u8, &[u8]) -> Result<Rsp, String>,
    profile: u8,
    key: u8,
    value: u8,
) -> Result<TuningRecord, String> {
    let info = cmd(OP_INFO, &[])?;
    if info.status != 0 || info.payload.len() < 8 {
        return Err(t("firmware INFO unavailable"));
    }
    let caps = u16::from_le_bytes([info.payload[6], info.payload[7]]);
    if caps & CAP_TUNING_V2 != 0 || caps & CAP_RECORD != 0 {
        let max_len = if caps & CAP_TUNING_V2 != 0 {
            RECORD_LEN
        } else {
            LEGACY_RECORD_LEN
        };
        if usize::from(key) < max_len {
            return write_record_span(&mut cmd, profile, caps, usize::from(key), &[value]);
        }
    }
    let profile_tuning = info.payload[5] & 0x10 != 0 || caps & CAP_PROFILE_TUNING != 0;
    let (op, payload) = if profile_tuning {
        (OP_SET_PROFILE_TUNING, vec![profile, key, value])
    } else if caps & CAP_TUNING != 0 {
        (OP_SET_TUNING, vec![key, value])
    } else {
        return Err(t("Firmware does not support tuning"));
    };
    let r = cmd(op, &payload)?;
    if r.status != 0 {
        return Err(tf("tuning write status {}", &[&r.status]));
    }
    let bytes = if op == OP_SET_PROFILE_TUNING {
        if r.payload.len() != TUNING_LEN + 1 || r.payload[0] != profile {
            return Err(t("invalid profile tuning confirmation"));
        }
        &r.payload[1..]
    } else {
        r.payload.as_slice()
    };
    let legacy: [u8; TUNING_LEN] = bytes
        .try_into()
        .map_err(|_| "invalid tuning confirmation".to_string())?;
    // The legacy confirmation has no extension keys; re-read the whole
    // record so the UI keeps the right stick's own deadzone and curve.
    if profile_tuning {
        if let Some(record) = read_profile_record_with_caps(&mut cmd, profile, caps) {
            return Ok(record);
        }
    }
    Ok(extend_record(&legacy))
}

pub(crate) fn tuning_from_ui(ui: &AppWindow) -> Option<TuningRecord> {
    use slint::Model;
    let model = ui.get_tuning_values();
    let len = model.row_count();
    if len != TUNING_LEN && len != LEGACY_RECORD_LEN && len != RECORD_LEN {
        return None;
    }
    let mut out = [0u8; RECORD_LEN];
    for (i, slot) in out.iter_mut().take(len).enumerate() {
        *slot = model.row_data(i)?.clamp(0, 255) as u8;
    }
    if len == TUNING_LEN {
        let legacy: [u8; TUNING_LEN] = out[..TUNING_LEN].try_into().ok()?;
        return Some(extend_record(&legacy));
    }
    if len == LEGACY_RECORD_LEN {
        let v1: [u8; LEGACY_RECORD_LEN] = out[..LEGACY_RECORD_LEN].try_into().ok()?;
        return Some(stadia_core::protocol::extend_record_v1(&v1));
    }
    Some(out)
}

/// One queued tuning edit. `current_min`/`current_max` are the trigger
/// range last confirmed by the controller; they order the range-key
/// writes (3 = low, 4 = high).
#[derive(Clone, Copy)]
pub(crate) struct PendingTuning {
    pub(crate) profile: i32,
    pub(crate) key: i32,
    pub(crate) value: i32,
    pub(crate) current_min: i32,
    pub(crate) current_max: i32,
}

struct TuningCoalescer {
    /// Last value per (profile, key): rapid slider/keyboard steps
    /// overwrite instead of each becoming a controller write.
    entries: BTreeMap<(i32, i32), PendingTuning>,
    /// Flush deadline; `None` parks entries after a failed write until
    /// the next edit or explicit flush, so the value is kept without
    /// retrying a dead controller in a loop.
    deadline: Option<Instant>,
    batch_start: Option<Instant>,
}

static TUNING_COALESCER: Mutex<TuningCoalescer> = Mutex::new(TuningCoalescer {
    entries: BTreeMap::new(),
    deadline: None,
    batch_start: None,
});
/// Trailing debounce after the last edit, capped by a max wait from
/// the first queued edit so continuous input still flushes.
const TUNING_DEBOUNCE: Duration = Duration::from_millis(350);
const TUNING_MAX_WAIT: Duration = Duration::from_millis(1200);
const TUNING_BUSY_RETRY: Duration = Duration::from_millis(150);

pub(crate) fn queue_tuning(entry: PendingTuning) {
    let mut state = TUNING_COALESCER.lock().unwrap();
    state.entries.insert((entry.profile, entry.key), entry);
    let now = Instant::now();
    let start = *state.batch_start.get_or_insert(now);
    state.deadline = Some((now + TUNING_DEBOUNCE).min(start + TUNING_MAX_WAIT));
}

pub(crate) fn drain_pending_tuning() -> Vec<PendingTuning> {
    let mut state = TUNING_COALESCER.lock().unwrap();
    state.deadline = None;
    state.batch_start = None;
    std::mem::take(&mut state.entries).into_values().collect()
}

pub(crate) fn cancel_pending_tuning() {
    let _ = drain_pending_tuning();
}

/// Takes the queue once its debounce deadline passes; while another
/// controller operation is busy the flush is postponed, not concurrent.
pub(crate) fn take_expired_tuning(busy: bool) -> Option<Vec<PendingTuning>> {
    let mut state = TUNING_COALESCER.lock().unwrap();
    let deadline = state.deadline?;
    let now = Instant::now();
    if deadline > now {
        return None;
    }
    if busy {
        state.deadline = Some(now + TUNING_BUSY_RETRY);
        return None;
    }
    state.deadline = None;
    state.batch_start = None;
    Some(std::mem::take(&mut state.entries).into_values().collect())
}

fn requeue_pending_tuning(entries: &[PendingTuning]) {
    let mut state = TUNING_COALESCER.lock().unwrap();
    for entry in entries {
        // A newer edit for the same key wins over the failed value.
        state
            .entries
            .entry((entry.profile, entry.key))
            .or_insert(*entry);
    }
    // Parked (no deadline set here): a deadline from an edit that
    // arrived during the flush is left alone, so that edit still
    // flushes on time and retries these entries with it.
}

/// Orders a batch for writing. Raising the trigger low (key 3) above
/// the confirmed high first bumps the high to the same value, unless
/// the batch carries an explicit high. With both range keys queued,
/// the one that keeps low < high against the confirmed range goes first.
fn order_pending_tuning(entries: Vec<PendingTuning>) -> Vec<PendingTuning> {
    let mut entries = entries;
    let bumps: Vec<PendingTuning> = entries
        .iter()
        .filter(|entry| entry.key == 3 && entry.value > entry.current_max)
        .filter(|low| {
            !entries
                .iter()
                .any(|entry| entry.profile == low.profile && entry.key == 4)
        })
        .map(|low| PendingTuning { key: 4, ..*low })
        .collect();
    entries.extend(bumps);
    let ranks: Vec<i32> = entries
        .iter()
        .map(|entry| {
            let pair = |key: i32| {
                entries
                    .iter()
                    .find(|other| other.profile == entry.profile && other.key == key)
            };
            match entry.key {
                3 => match pair(4) {
                    // Both lowered: low first, or the confirmed low
                    // would sit above the new high.
                    Some(high) if high.value <= entry.current_min => 0,
                    Some(_) => 1,
                    None => 0,
                },
                4 => match pair(3) {
                    Some(low) if entry.value <= low.current_min => 1,
                    _ => 0,
                },
                key => 2 + key,
            }
        })
        .collect();
    let mut indexed: Vec<(i32, i32, i32, PendingTuning)> = entries
        .into_iter()
        .zip(ranks)
        .map(|(entry, rank)| (entry.profile, rank, entry.key, entry))
        .collect();
    indexed.sort_by_key(|(profile, rank, key, _)| (*profile, *rank, *key));
    indexed.into_iter().map(|(_, _, _, entry)| entry).collect()
}

/// Writes a drained batch sequentially in the current worker, returning
/// the last confirmed (profile, record). When the firmware supports
/// atomic record ops (v1/v2), writes each profile's changed span in one
/// command. Unconfirmed entries are parked back in the queue.
pub(crate) fn flush_pending_tuning(
    entries: Vec<PendingTuning>,
) -> Result<(i32, TuningRecord), String> {
    let caps = SESSION_CAPS.load(Ordering::Relaxed) as u16;
    if caps & (CAP_TUNING_V2 | CAP_RECORD) != 0 {
        let mut by_profile: BTreeMap<i32, Vec<PendingTuning>> = BTreeMap::new();
        for entry in entries {
            by_profile.entry(entry.profile).or_default().push(entry);
        }
        let max_len = if caps & CAP_TUNING_V2 != 0 {
            RECORD_LEN
        } else {
            LEGACY_RECORD_LEN
        };
        let mut confirmed = None;
        for (profile, group) in by_profile {
            let mut command = |op, payload: &[u8]| {
                if usb_is_open() {
                    usb_cmd(op, payload)
                } else {
                    ble_open()?.cmd(op, payload)
                }
            };
            let current = read_profile_record_with_caps(&mut command, profile as u8, caps)
                .ok_or_else(|| t("invalid tuning record"))?;
            let mut target = current;
            let mut any_valid = false;
            for entry in &group {
                let k = entry.key as usize;
                if k < max_len {
                    target[k] = entry.value as u8;
                    if k == tkey::TRIGGER_LOW
                        && target[tkey::TRIGGER_LOW] >= target[tkey::TRIGGER_HIGH]
                        && !group.iter().any(|e| e.key as usize == tkey::TRIGGER_HIGH)
                    {
                        target[tkey::TRIGGER_HIGH] =
                            target[tkey::TRIGGER_LOW].saturating_add(1).min(100);
                    }
                    any_valid = true;
                }
            }
            if !any_valid {
                confirmed = Some((profile, current));
                continue;
            }
            let Some(first) = (0..max_len).find(|&i| target[i] != current[i]) else {
                confirmed = Some((profile, current));
                continue;
            };
            let last = (0..max_len)
                .rfind(|&i| target[i] != current[i])
                .unwrap_or(first);
            match write_record_span(
                &mut command,
                profile as u8,
                caps,
                first,
                &target[first..=last],
            ) {
                Ok(record) => confirmed = Some((profile, record)),
                Err(error) => {
                    requeue_pending_tuning(&group);
                    return Err(error);
                }
            }
        }
        return confirmed.ok_or_else(|| t("Firmware does not support tuning"));
    }

    let ordered = order_pending_tuning(entries);
    let mut confirmed = None;
    for (index, entry) in ordered.iter().enumerate() {
        let mut command = |op, payload: &[u8]| {
            if usb_is_open() {
                usb_cmd(op, payload)
            } else {
                ble_open()?.cmd(op, payload)
            }
        };
        match set_profile_tuning(
            &mut command,
            entry.profile as u8,
            entry.key as u8,
            entry.value as u8,
        ) {
            Ok(record) => confirmed = Some((entry.profile, record)),
            Err(error) => {
                requeue_pending_tuning(&ordered[index..]);
                return Err(error);
            }
        }
    }
    confirmed.ok_or_else(|| t("Firmware does not support tuning"))
}

/// Flush-before-action (Save, profile switch, remap, diagnostics):
/// same worker as the action, so ordering is exact.
pub(crate) fn flush_tuning_first(entries: Vec<PendingTuning>) -> Result<(), String> {
    if entries.is_empty() {
        Ok(())
    } else {
        flush_pending_tuning(entries).map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use stadia_core::protocol::{key, DEFAULT_RECORD, DEFAULT_TUNING, LEGACY_RECORD_LEN};
    use std::cell::RefCell;
    use std::rc::Rc;

    fn reply(op: u8, payload: Vec<u8>, status: u8) -> Rsp {
        Rsp {
            op,
            payload,
            status,
            tag: 0,
        }
    }

    /// INFO with the per-profile tuning flag (payload[5] bit 0x10).
    fn info_reply() -> Rsp {
        reply(OP_INFO, vec![1, 2, 0, 0, 5, 0x10, 0, 0], 0)
    }

    fn record_with_right(profile: u8) -> (TuningRecord, Vec<u8>) {
        let mut record = DEFAULT_RECORD;
        record[key::DEADZONE] = 5;
        record[key::RIGHT_DEADZONE] = 20;
        record[key::RIGHT_CURVE] = 2;
        let mut payload = vec![profile, LEGACY_RECORD_LEN as u8];
        payload.extend_from_slice(&record[..LEGACY_RECORD_LEN]);
        (record, payload)
    }

    #[test]
    fn tuning_load_reads_right_stick_keys_from_record() {
        let ops = Rc::new(RefCell::new(Vec::new()));
        let seen = ops.clone();
        let (_, payload) = record_with_right(2);
        let record = get_profile_tuning(
            move |op, args| {
                seen.borrow_mut().push(op);
                Ok(match op {
                    OP_INFO => info_reply(),
                    OP_GET_PROFILE_RECORD => {
                        assert_eq!(args, [2]);
                        reply(op, payload.clone(), 0)
                    }
                    other => panic!("unexpected op {other:#x}"),
                })
            },
            2,
        )
        .unwrap();
        assert_eq!(*ops.borrow(), [OP_INFO, OP_GET_PROFILE_RECORD]);
        assert_eq!(record[key::DEADZONE], 5);
        assert_eq!(record[key::RIGHT_DEADZONE], 20);
        assert_eq!(record[key::RIGHT_CURVE], 2);
    }

    #[test]
    fn tuning_load_falls_back_to_legacy_keys() {
        let ops = Rc::new(RefCell::new(Vec::new()));
        let seen = ops.clone();
        let mut legacy = DEFAULT_TUNING;
        legacy[key::DEADZONE] = 12;
        legacy[key::CURVE] = 1;
        let record = get_profile_tuning(
            move |op, _args| {
                seen.borrow_mut().push(op);
                Ok(match op {
                    OP_INFO => info_reply(),
                    // Old firmware: no record op.
                    OP_GET_PROFILE_RECORD => reply(op, Vec::new(), 3),
                    OP_GET_PROFILE_TUNING => {
                        let mut payload = vec![2];
                        payload.extend_from_slice(&legacy);
                        reply(op, payload, 0)
                    }
                    other => panic!("unexpected op {other:#x}"),
                })
            },
            2,
        )
        .unwrap();
        assert_eq!(
            *ops.borrow(),
            [OP_INFO, OP_GET_PROFILE_RECORD, OP_GET_PROFILE_TUNING]
        );
        // No extension on the wire: the right stick inherits 1/2.
        assert_eq!(record[key::RIGHT_DEADZONE], 12);
        assert_eq!(record[key::RIGHT_CURVE], 1);
    }

    #[test]
    fn tuning_write_keeps_right_stick_keys() {
        let (_, payload) = record_with_right(2);
        let record = set_profile_tuning(
            move |op, _args| {
                Ok(match op {
                    OP_INFO => info_reply(),
                    OP_SET_PROFILE_TUNING => {
                        let mut confirmation = vec![2];
                        confirmation.extend_from_slice(&DEFAULT_TUNING);
                        reply(op, confirmation, 0)
                    }
                    OP_GET_PROFILE_RECORD => reply(op, payload.clone(), 0),
                    other => panic!("unexpected op {other:#x}"),
                })
            },
            2,
            key::DEADZONE as u8,
            5,
        )
        .unwrap();
        assert_eq!(record[key::RIGHT_DEADZONE], 20);
        assert_eq!(record[key::RIGHT_CURVE], 2);
    }
}
