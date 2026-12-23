//! Stick and trigger shaping as the firmware applies it (`a20_tuning.h`),
//! on normalized values: sticks -1..1 with positive Y up, triggers 0..1.
//! The apps use it for the live preview, so what the preview shows is what
//! the controller will send with the same record.

use crate::protocol::{key, EXPONENT_LINEAR, RECORD_LEN, STICK_SWAP};

fn curve(t: f32, curve: u8, exponent: u8) -> f32 {
    if exponent != EXPONENT_LINEAR {
        return t.powf(f32::from(exponent) / 16.0);
    }
    match curve {
        1 => t * t,
        2 => 1.0 - (1.0 - t) * (1.0 - t),
        _ => t,
    }
}

/// Deadzone, outer zone, curve and anti-deadzone on a magnitude 0..1.
fn magnitude(m: f32, dead: u8, curve_kind: u8, outer: u8, anti: u8, exponent: u8) -> f32 {
    let dead = f32::from(dead) / 100.0;
    let top = (1.0 - f32::from(outer) / 100.0).max(dead + 0.001);
    if m <= dead {
        return 0.0;
    }
    let t = if m >= top {
        1.0
    } else {
        (m - dead) / (top - dead)
    };
    let anti = f32::from(anti) / 100.0;
    anti + curve(t, curve_kind, exponent) * (1.0 - anti)
}

fn finite(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(-1.0, 1.0)
    } else {
        0.0
    }
}

/// One stick: radial (round deadzone, diagonals kept) or per axis.
pub fn stick(
    x: f32,
    y: f32,
    dead: u8,
    curve_kind: u8,
    outer: u8,
    anti: u8,
    square: bool,
) -> (f32, f32) {
    stick_exponent(x, y, dead, curve_kind, outer, anti, square, EXPONENT_LINEAR)
}

/// [`stick`] with a curve exponent (key encoding, /16).
#[allow(clippy::too_many_arguments)]
pub fn stick_exponent(
    x: f32,
    y: f32,
    dead: u8,
    curve_kind: u8,
    outer: u8,
    anti: u8,
    square: bool,
    exponent: u8,
) -> (f32, f32) {
    let (x, y) = (finite(x), finite(y));
    if square {
        let axis = |v: f32| magnitude(v.abs(), dead, curve_kind, outer, anti, exponent).copysign(v);
        return (axis(x), axis(y));
    }
    let m = (x * x + y * y).sqrt();
    if m <= f32::EPSILON {
        return (0.0, 0.0);
    }
    let out = magnitude(m, dead, curve_kind, outer, anti, exponent);
    (
        (x * out / m).clamp(-1.0, 1.0),
        (y * out / m).clamp(-1.0, 1.0),
    )
}

/// Both sticks with swap, invert and each stick's own deadzone and curve.
/// Input and output order: lx, ly, rx, ry.
pub fn sticks(axes: [f32; 4], record: &[u8; RECORD_LEN]) -> [f32; 4] {
    let flags = record[key::STICK_FLAGS];
    let mut a = axes.map(finite);
    if flags & STICK_SWAP != 0 {
        a = [a[2], a[3], a[0], a[1]];
    }
    for (bit, value) in a.iter_mut().enumerate() {
        if flags & (1 << bit) != 0 {
            *value = -*value;
        }
    }
    let (lx, ly) = stick_exponent(
        a[0],
        a[1],
        record[key::DEADZONE],
        record[key::CURVE],
        record[key::OUTER_DEADZONE],
        record[key::ANTI_DEADZONE],
        record[key::DEADZONE_SHAPE] == 1,
        record[key::LEFT_EXPONENT],
    );
    let (rx, ry) = stick_exponent(
        a[2],
        a[3],
        record[key::RIGHT_DEADZONE],
        record[key::RIGHT_CURVE],
        record[key::RIGHT_OUTER_DEADZONE],
        record[key::RIGHT_ANTI_DEADZONE],
        record[key::RIGHT_DEADZONE_SHAPE] == 1,
        record[key::RIGHT_EXPONENT],
    );
    [lx, ly, rx, ry]
}

/// Analog trigger travel window (LT).
pub fn trigger(value: f32, record: &[u8; RECORD_LEN]) -> f32 {
    trigger_side(value, record, false)
}

/// Analog trigger with its own deadzone, software stop and curve. A hair
/// trigger snaps to full at the press point; the preview has no latch, so
/// it shows the press side of the hysteresis only.
pub fn trigger_side(value: f32, record: &[u8; RECORD_LEN], right: bool) -> f32 {
    let value = if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let (low_key, high_key, exponent_key, hair_bit) = if right {
        (
            key::RIGHT_TRIGGER_LOW,
            key::RIGHT_TRIGGER_HIGH,
            key::RIGHT_TRIGGER_EXPONENT,
            2,
        )
    } else {
        (
            key::TRIGGER_LOW,
            key::TRIGGER_HIGH,
            key::LEFT_TRIGGER_EXPONENT,
            1,
        )
    };
    let low = f32::from(record[low_key]) / 100.0;
    let high = f32::from(record[high_key]) / 100.0;
    if high <= low {
        return value;
    }
    let t = ((value - low) / (high - low)).clamp(0.0, 1.0);
    let shaped = t.powf(f32::from(record[exponent_key]) / 16.0);
    if record[key::TRIGGER_HAIR] & hair_bit != 0 {
        let press = f32::from(record[if right {
            key::RIGHT_TRIGGER_DIGITAL
        } else {
            key::TRIGGER_DIGITAL
        }]) / 100.0;
        return if shaped >= press { 1.0 } else { 0.0 };
    }
    shaped
}

/// Digital LT/RT with the firmware's hysteresis: on at the press point,
/// off two thirds of the way back down.
pub fn trigger_digital(value: f32, was_pressed: bool, record: &[u8; RECORD_LEN]) -> bool {
    trigger_digital_side(value, was_pressed, record, false)
}

/// [`trigger_digital`] for one side, with its own press point.
pub fn trigger_digital_side(
    value: f32,
    was_pressed: bool,
    record: &[u8; RECORD_LEN],
    right: bool,
) -> bool {
    let press_key = if right {
        key::RIGHT_TRIGGER_DIGITAL
    } else {
        key::TRIGGER_DIGITAL
    };
    let on = (f32::from(record[press_key]) / 100.0).max(0.001);
    if was_pressed {
        value > on * 2.0 / 3.0
    } else {
        value >= on
    }
}

/// Whether turbo is enabled for output button `index` (0..17).
pub fn turbo_enabled(record: &[u8; RECORD_LEN], index: usize) -> bool {
    index < 17 && record[key::TURBO + index / 8] & (1 << (index % 8)) != 0
}

/// Record with turbo for output button `index` switched on or off.
pub fn with_turbo(mut record: [u8; RECORD_LEN], index: usize, on: bool) -> [u8; RECORD_LEN] {
    if index < 17 {
        let byte = &mut record[key::TURBO + index / 8];
        if on {
            *byte |= 1 << (index % 8);
        } else {
            *byte &= !(1 << (index % 8));
        }
    }
    record
}

/// SOCD cleaning for one frame (up, down, left, right). Last-input wins
/// needs press history the preview does not have, so it previews as
/// neutral; the firmware tracks the real order.
pub fn socd(up: bool, down: bool, left: bool, right: bool, mode: u8) -> (bool, bool, bool, bool) {
    match mode {
        1 | 2 => (
            up && !down,
            down && !up,
            left && !right,
            right && !left,
        ),
        3 => (up, down && !up, left && !right, right && !left),
        _ => (up, down, left, right),
    }
}
