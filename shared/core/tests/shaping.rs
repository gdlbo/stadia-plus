use stadia_core::protocol::{key, record_valid, DEFAULT_RECORD, STICK_SWAP};
use stadia_core::shaping::{stick, sticks, trigger, trigger_digital, turbo_enabled, with_turbo};

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.0005
}

#[test]
fn defaults_pass_through() {
    let out = sticks([0.3, -0.4, 0.5, 0.1], &DEFAULT_RECORD);
    assert!(close(out[0], 0.3) && close(out[1], -0.4) && close(out[2], 0.5) && close(out[3], 0.1));
    assert!(close(trigger(0.42, &DEFAULT_RECORD), 0.42));
}

#[test]
fn radial_deadzone_keeps_direction() {
    let (x, y) = stick(0.6, 0.6, 20, 0, 0, 0, false);
    assert!(close(x, y));
    let (x, _) = stick(0.15, 0.0, 20, 0, 0, 0, false);
    assert_eq!(x, 0.0);
    let (x, _) = stick(0.6, 0.0, 20, 0, 0, 0, false);
    assert!(close(x, 0.5));
    // Per axis: a small off-axis component is dropped.
    let (_, y) = stick(0.6, 0.1, 20, 0, 0, 0, true);
    assert_eq!(y, 0.0);
}

#[test]
fn outer_anti_and_curves() {
    let (x, _) = stick(0.9, 0.0, 0, 0, 10, 0, false);
    assert!(close(x, 1.0));
    let (x, _) = stick(0.01, 0.0, 0, 0, 0, 20, false);
    assert!(x > 0.2);
    let (x, _) = stick(0.5, 0.0, 0, 1, 0, 0, false);
    assert!(close(x, 0.25));
    let (x, _) = stick(0.5, 0.0, 0, 2, 0, 0, false);
    assert!(close(x, 0.75));
}

#[test]
fn swap_invert_and_triggers() {
    let mut record = DEFAULT_RECORD;
    record[key::STICK_FLAGS] = STICK_SWAP | 1;
    let out = sticks([0.1, 0.2, 0.3, 0.4], &record);
    assert!(close(out[0], -0.3) && close(out[1], 0.4) && close(out[2], 0.1));
    record[key::TRIGGER_LOW] = 20;
    record[key::TRIGGER_HIGH] = 80;
    assert!(close(trigger(0.5, &record), 0.5));
    assert_eq!(trigger(0.1, &record), 0.0);
    assert!(trigger_digital(0.3, false, &DEFAULT_RECORD));
    assert!(trigger_digital(0.25, true, &DEFAULT_RECORD));
    assert!(!trigger_digital(0.19, true, &DEFAULT_RECORD));
}

#[test]
fn turbo_bits() {
    let record = with_turbo(DEFAULT_RECORD, 16, true);
    assert_eq!(record[key::TURBO + 2], 1);
    assert!(turbo_enabled(&record, 16) && !turbo_enabled(&record, 0));
    assert!(record_valid(&record));
    assert!(!turbo_enabled(&with_turbo(record, 16, false), 16));
}
