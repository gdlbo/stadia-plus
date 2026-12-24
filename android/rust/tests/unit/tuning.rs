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
