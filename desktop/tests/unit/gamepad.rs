use super::*;

#[test]
fn stadia_idle_face_and_stick_clicks() {
    let idle = [3u8, 8, 0, 0, 128, 128, 128, 128, 0, 0];
    let s = decode(&idle).expect("stadia decode");
    assert_eq!(s.kind, "Stadia");
    assert!(s.lx.abs() < 0.01 && s.ly.abs() < 0.01);
    assert!(!s.a && !s.b && !s.x && !s.y);
    assert!(!s.ls && !s.rs);
    assert_eq!(pressed_names(&s), "Pressed: —");

    // A is bit 6 of the face byte; R3 is bit 7 of the first button byte.
    let mut a = idle;
    a[3] = 0x40;
    let s = decode(&a).expect("stadia decode");
    assert!(s.a);
    assert_eq!(pressed_names(&s), "Pressed: A");
    let idle_state = decode(&idle).unwrap();
    assert_eq!(
        changed_buttons(&idle_state, &s),
        vec!["A pressed".to_string()]
    );

    let mut r3 = idle;
    r3[2] = 0x80;
    let s = decode(&r3).expect("stadia decode");
    assert!(s.rs);
    assert_eq!(pressed_names(&s), "Pressed: RS");

    let mut face = idle;
    face[3] = 0x01; // L3
    assert!(decode(&face).unwrap().ls);
    face[3] = 0x02;
    assert!(decode(&face).unwrap().rb);
    face[3] = 0x04;
    assert!(decode(&face).unwrap().lb);
    face[3] = 0x08;
    assert!(decode(&face).unwrap().y);
    face[3] = 0x10;
    assert!(decode(&face).unwrap().x);
    face[3] = 0x20;
    assert!(decode(&face).unwrap().b);
    face[3] = 0x40;
    assert!(decode(&face).unwrap().a);
}

#[test]
fn stadia_axes_and_triggers() {
    // LX max, LY min, RX max, RY min, LT/RT full.
    let buf = [3u8, 8, 0, 0, 255, 0, 255, 0, 255, 255];
    let s = decode(&buf).expect("stadia decode");
    assert!((s.lx - 1.0).abs() < 0.01);
    assert!((s.ly - 1.0).abs() < 0.01);
    assert!((s.rx - 1.0).abs() < 0.01);
    assert!((s.ry - 1.0).abs() < 0.01);
    assert!((s.lt - 1.0).abs() < 0.01 && s.lt_digital);
    assert!((s.rt - 1.0).abs() < 0.01 && s.rt_digital);
}

#[test]
fn switch_centered_sticks_and_face_layout() {
    // ID 0x30, timer, 0x81, buttons, shared, left, sticks (12-bit centers).
    let buf = [
        0x30u8, 0, 0x81, 0x08, 0, 0, 0x00, 0x08, 0x80, 0x00, 0x08, 0x80,
    ];
    let s = decode(&buf).expect("switch decode");
    assert_eq!(s.kind, "Switch");
    // Switch X is the top button -> Stadia Y position.
    assert!(s.y && !s.a);
    assert!(s.lx.abs() < 0.01 && s.ly.abs() < 0.01);
    assert!(s.rx.abs() < 0.01 && s.ry.abs() < 0.01);

    // Switch B (bottom) -> A position, A (right) -> B, Y (left) -> X.
    let mut b = buf;
    b[3] = 0x02;
    assert!(decode(&b).unwrap().a);
    b[3] = 0x04;
    assert!(decode(&b).unwrap().b);
    b[3] = 0x01;
    assert!(decode(&b).unwrap().x);
    b[3] = 0x00;
    b[5] = 0x02; // left byte up bit
    assert!(decode(&b).unwrap().up);
}

#[cfg(windows)]
#[test]
fn xinput_start_and_back_bits() {
    let mut g: xinput_ffi::Gamepad = unsafe { std::mem::zeroed() };
    g.buttons = 0x0010; // XINPUT_GAMEPAD_START
    let s = xinput_gamepad_to_pad(0, 1, &g);
    assert!(s.start && !s.back);
    assert_eq!(pressed_names(&s), "Pressed: Start");
    g.buttons = 0x0020; // XINPUT_GAMEPAD_BACK
    let s = xinput_gamepad_to_pad(0, 1, &g);
    assert!(s.back && !s.start);
    assert_eq!(pressed_names(&s), "Pressed: Back");
}

#[test]
fn dualsense_idle_and_face() {
    // ID, LX/LY/RX/RY, LT/RT, seq, face(hat center), shoulders, b2, b3.
    let idle = [1u8, 128, 128, 128, 128, 0, 0, 0x89, 0x08, 0, 0, 0];
    let s = decode(&idle).expect("ds decode");
    assert_eq!(s.kind, "DualSense");
    assert!(!s.a && !s.up);
    let mut x = idle;
    x[8] = 0x08 | 0x10; // hat center + square/X
    let s = decode(&x).expect("ds decode");
    assert!(s.x);
    assert_eq!(pressed_names(&s), "Pressed: X");

    let mut trig = idle;
    trig[5] = 255; // LT
    trig[6] = 128; // RT
    let s = decode(&trig).expect("ds decode");
    assert!((s.lt - 1.0).abs() < 0.01 && s.lt_digital);
    assert!(s.rt > 0.4 && s.rt < 0.6 && s.rt_digital);
}

#[test]
fn switch_stick_full_deflection_uses_1344_span() {
    // LX at centre+1344, RX at centre-1344, Y axes centred (12-bit packed).
    let buf = [
        0x30u8, 0, 0x81, 0, 0, 0, 0x40, 0x0D, 0x80, 0xC0, 0x02, 0x80,
    ];
    let s = decode(&buf).expect("switch decode");
    assert!((s.lx - 1.0).abs() < 0.01, "lx={}", s.lx);
    assert!((s.rx + 1.0).abs() < 0.01, "rx={}", s.rx);
    assert!(s.ly.abs() < 0.01 && s.ry.abs() < 0.01);
    // Raw extremes beyond the usable span clamp instead of exceeding ±1.
    assert_eq!(axis12(4095), 1.0);
    assert_eq!(axis12(0), -1.0);
}
