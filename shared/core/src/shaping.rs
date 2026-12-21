//! Stick and trigger shaping as the firmware applies it (`a20_tuning.h`),
//! on normalized values: sticks -1..1 with positive Y up, triggers 0..1.
//! The apps use it for the live preview, so what the preview shows is what
//! the controller will send with the same record.

use crate::protocol::{key, RECORD_LEN, STICK_SWAP};

fn curve(t: f32, curve: u8) -> f32 {
    match curve {
        1 => t * t,
        2 => 1.0 - (1.0 - t) * (1.0 - t),
        _ => t,
    }
}

/// Deadzone, outer zone, curve and anti-deadzone on a magnitude 0..1.
fn magnitude(m: f32, dead: u8, curve_kind: u8, outer: u8, anti: u8) -> f32 {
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
    anti + curve(t, curve_kind) * (1.0 - anti)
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
    let (x, y) = (finite(x), finite(y));
    if square {
        let axis = |v: f32| magnitude(v.abs(), dead, curve_kind, outer, anti).copysign(v);
        return (axis(x), axis(y));
    }
    let m = (x * x + y * y).sqrt();
    if m <= f32::EPSILON {
        return (0.0, 0.0);
    }
    let out = magnitude(m, dead, curve_kind, outer, anti);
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
    let square = record[key::DEADZONE_SHAPE] == 1;
    let outer = record[key::OUTER_DEADZONE];
    let anti = record[key::ANTI_DEADZONE];
    let (lx, ly) = stick(
        a[0],
        a[1],
        record[key::DEADZONE],
        record[key::CURVE],
        outer,
        anti,
        square,
    );
    let (rx, ry) = stick(
        a[2],
        a[3],
        record[key::RIGHT_DEADZONE],
        record[key::RIGHT_CURVE],
        outer,
        anti,
        square,
    );
    [lx, ly, rx, ry]
}

/// Analog trigger travel window.
pub fn trigger(value: f32, record: &[u8; RECORD_LEN]) -> f32 {
    let value = if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let low = f32::from(record[key::TRIGGER_LOW]) / 100.0;
    let high = f32::from(record[key::TRIGGER_HIGH]) / 100.0;
    if high <= low {
        return value;
    }
    ((value - low) / (high - low)).clamp(0.0, 1.0)
}

/// Digital LT/RT with the firmware's hysteresis: on at the press point,
/// off two thirds of the way back down.
pub fn trigger_digital(value: f32, was_pressed: bool, record: &[u8; RECORD_LEN]) -> bool {
    let on = (f32::from(record[key::TRIGGER_DIGITAL]) / 100.0).max(0.001);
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
