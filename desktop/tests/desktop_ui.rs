#![cfg(feature = "gui")]

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{self, Key, Platform, PointerEventButton, WindowAdapter, WindowEvent};
use slint::{
    ComponentHandle, LogicalPosition, LogicalSize, Model, ModelRc, Rgb8Pixel, SharedString,
    VecModel,
};

slint::include_modules!();

struct TestPlatform {
    window: Rc<MinimalSoftwareWindow>,
    clock: Rc<Cell<Duration>>,
}

impl Platform for TestPlatform {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        Ok(self.window.clone())
    }

    fn duration_since_start(&self) -> Duration {
        self.clock.get()
    }
}

fn lines(text: &[&str]) -> ModelRc<SharedString> {
    ModelRc::new(VecModel::from(
        text.iter().map(|line| (*line).into()).collect::<Vec<_>>(),
    ))
}

fn click(ui: &AppWindow, x: f32, y: f32) {
    let position = LogicalPosition::new(x, y);
    let button = PointerEventButton::Left;
    ui.window()
        .dispatch_event(WindowEvent::PointerMoved { position });
    ui.window()
        .dispatch_event(WindowEvent::PointerPressed { position, button });
    ui.window()
        .dispatch_event(WindowEvent::PointerReleased { position, button });
    ui.window().dispatch_event(WindowEvent::PointerExited);
}

fn scroll(ui: &AppWindow, x: f32, y: f32, delta_y: f32) {
    ui.window().dispatch_event(WindowEvent::PointerScrolled {
        position: LogicalPosition::new(x, y),
        delta_x: 0.0,
        delta_y,
    });
}

fn key(ui: &AppWindow, key: Key) {
    ui.window()
        .dispatch_event(WindowEvent::KeyPressed { text: key.into() });
    ui.window()
        .dispatch_event(WindowEvent::KeyReleased { text: key.into() });
}

const DARK_ACCENT: [u8; 3] = [240, 90, 56];
const LIGHT_ACCENT: [u8; 3] = [217, 68, 38];
const PAD_CAP: [u8; 3] = [92, 94, 100];
const PAD_PRESSED: [u8; 3] = [255, 107, 74];
const TRIGGER_TRACK: [u8; 3] = [42, 47, 56];

#[test]
fn desktop_workflow() {
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    let clock = Rc::new(Cell::new(Duration::ZERO));
    platform::set_platform(Box::new(TestPlatform {
        window: window.clone(),
        clock: clock.clone(),
    }))
    .expect("install test platform");

    let ui = AppWindow::new().expect("create desktop UI");
    slint::select_bundled_translation("en").expect("select workflow test language");
    ui.show().expect("show desktop UI");
    ui.window().set_size(LogicalSize::new(1000.0, 640.0));

    let capture = || {
        let size = ui.window().size();
        let stride = size.width as usize;
        let mut pixels = vec![Rgb8Pixel::default(); stride * size.height as usize];
        for _ in 0..3 {
            clock.set(clock.get() + Duration::from_millis(175));
            platform::update_timers_and_animations();
            ui.window().request_redraw();
            window.draw_if_needed(|renderer| {
                renderer.render(&mut pixels, stride);
            });
        }
        (stride, size.height as usize, pixels)
    };
    let pixel = |x: usize, y: usize| {
        let (stride, _, pixels) = capture();
        let sample = pixels[y * stride + x];
        [sample.r, sample.g, sample.b]
    };
    let px_at = |(stride, _, pixels): &(usize, usize, Vec<Rgb8Pixel>), x: usize, y: usize| {
        let s = pixels[y * *stride + x];
        [s.r, s.g, s.b]
    };
    let find_first = |frame: &(usize, usize, Vec<Rgb8Pixel>),
                      x0: usize,
                      x1: usize,
                      y0: usize,
                      y1: usize,
                      pred: fn([u8; 3]) -> bool| {
        for y in y0..y1 {
            for x in x0..x1 {
                if pred(px_at(frame, x, y)) {
                    return (x, y);
                }
            }
        }
        panic!("color pixel not found");
    };
    let find_box = |frame: &(usize, usize, Vec<Rgb8Pixel>),
                    x0: usize,
                    x1: usize,
                    y0: usize,
                    y1: usize,
                    pred: fn([u8; 3]) -> bool| {
        let mut min_x = usize::MAX;
        let mut max_x = 0;
        let mut min_y = usize::MAX;
        let mut max_y = 0;
        for y in y0..y1 {
            for x in x0..x1 {
                if pred(px_at(frame, x, y)) {
                    min_x = min_x.min(x);
                    max_x = max_x.max(x);
                    min_y = min_y.min(y);
                    max_y = max_y.max(y);
                }
            }
        }
        assert!(min_x <= max_x && min_y <= max_y, "color box not found");
        (min_x, max_x, min_y, max_y)
    };

    let calls = Rc::new(RefCell::new(Vec::new()));
    ui.on_connect_clicked({
        let calls = calls.clone();
        move || calls.borrow_mut().push("usb")
    });
    ui.on_ble_connect_clicked({
        let calls = calls.clone();
        let weak = ui.as_weak();
        move || {
            calls.borrow_mut().push("ble");
            weak.unwrap().set_ble_busy(true);
        }
    });
    ui.on_profile_chosen({
        let calls = calls.clone();
        move |index| {
            calls.borrow_mut().push(if index == 4 {
                "profile-4"
            } else {
                "profile-other"
            });
        }
    });
    ui.on_save_clicked({
        let calls = calls.clone();
        let weak = ui.as_weak();
        move || {
            calls.borrow_mut().push("save");
            weak.unwrap().set_log_lines(lines(&["[12:00:00] save: OK"]));
        }
    });
    ui.on_clear_log_clicked({
        let calls = calls.clone();
        let weak = ui.as_weak();
        move || {
            calls.borrow_mut().push("clear");
            weak.unwrap().set_log_lines(lines(&[]));
        }
    });
    ui.on_reset_clicked({
        let calls = calls.clone();
        move || calls.borrow_mut().push("reset")
    });
    ui.on_sdp_clicked({
        let calls = calls.clone();
        move || calls.borrow_mut().push("sdp")
    });

    assert_eq!(pixel(0, 0), [31, 35, 44]);
    ui.set_connected(false);
    ui.set_ble_busy(false);
    click(&ui, 800.0, 158.0);
    click(&ui, 800.0, 158.0);
    click(&ui, 800.0, 158.0);
    assert_eq!(
        *calls.borrow(),
        ["ble"],
        "BLE scanning blocks duplicate and USB connects"
    );
    ui.set_ble_busy(false);
    click(&ui, 650.0, 158.0);
    assert_eq!(*calls.borrow(), ["ble", "usb"]);

    ui.set_profiles(lines(&[
        "Switch Pro",
        "Xbox",
        "Stadia Classic",
        "Stadia BLE",
        "DualSense",
    ]));
    ui.set_profile_details(lines(&["Nintendo", "XInput", "Stadia", "BLE", "Sony"]));
    ui.set_current_profile(2);
    assert_eq!(
        pixel(553, 500),
        [24, 27, 34],
        "disabled actions use a neutral fill"
    );
    let rest = capture();
    let (pad_x0, pad_x1, pad_y0, pad_y1) = find_box(&rest, 100, 560, 120, 460, |c| {
        c[0] > 235 && c[1] > 235 && c[2] > 235
    });
    let pad_cx = (pad_x0 + pad_x1) / 2;
    let pad_cy = (pad_y0 + pad_y1) / 2;
    // Locate both stick rings horizontally in the lower half of the pad body.
    let (lx0, lx1, ly0, ly1) =
        find_box(&rest, pad_x0, pad_cx, pad_cy, pad_y1, |c| c == DARK_ACCENT);
    let (rx0, rx1, _, _) = find_box(&rest, pad_cx, pad_x1, pad_cy, pad_y1, |c| c == DARK_ACCENT);
    let ls_cx = (lx0 + lx1) / 2;
    let rs_cx = (rx0 + rx1) / 2;
    let stick_cy = (ly0 + ly1) / 2;
    let ring_r = (lx1 - lx0) / 2;
    let guide_rest = px_at(&rest, pad_cx, stick_cy);
    assert!(
        guide_rest[0] > 220 && guide_rest[1] > 220 && guide_rest[2] > 220,
        "Guide button is neutral at rest (got {guide_rest:?})"
    );
    for center_x in [ls_cx, rs_cx] {
        assert_eq!(
            px_at(&rest, center_x, stick_cy),
            PAD_CAP,
            "stick cap at rest"
        );
        assert_eq!(
            px_at(&rest, center_x - ring_r, stick_cy),
            DARK_ACCENT,
            "left ring"
        );
        assert_eq!(
            px_at(&rest, center_x + ring_r, stick_cy),
            DARK_ACCENT,
            "right ring"
        );
        assert_eq!(
            px_at(&rest, center_x, stick_cy - ring_r),
            DARK_ACCENT,
            "top ring"
        );
        assert_eq!(
            px_at(&rest, center_x, stick_cy + ring_r),
            DARK_ACCENT,
            "bottom ring"
        );
    }
    let scale_x = |dx: f32| (pad_x0 as f32 + dx * (pad_x1 - pad_x0) as f32) as usize;
    let scale_y = |dy: f32| (pad_y0 as f32 + dy * (pad_y1 - pad_y0) as f32) as usize;
    click(&ui, 620.0, 299.0);
    assert_eq!(
        *calls.borrow(),
        ["ble", "usb"],
        "offline profile selection is disabled"
    );

    ui.set_connected(true);
    ui.set_status_text("Connected via USB".into());
    ui.set_info_text("FW 1.4 · NVM ok · profile 2/5".into());
    ui.set_current_profile(2);
    scroll(&ui, 700.0, 400.0, -220.0);
    ui.set_pad_connected(true);
    ui.set_pad_kind("Stadia".into());
    ui.set_pad_a(true);
    ui.set_pad_guide(true);
    ui.set_pad_up(true);
    ui.set_pad_left(true);
    ui.set_pad_lb(true);
    ui.set_pad_ls(true);
    ui.set_lx(-1.0);
    ui.set_ly(1.0);
    ui.set_rt(0.7);
    ui.set_pad_pressed("Pressed: A, LB, LS, Guide, Up, Left".into());
    ui.set_raw_report("03 00 08 00 11 F3 AF B0 FC 14 57 A3 00 00 00 01 00 FF".into());

    let active = capture();
    // Locate the A chip in the top-left of the Buttons grid (offset into solid pill fill).
    let (ax, ay) = find_first(&active, 104, 220, pad_y1 + 20, 560, |c| c == DARK_ACCENT);
    let a_chip = (ax + 4, ay + 6);
    let a_btn = find_first(
        &active,
        pad_cx + 40,
        pad_x1,
        pad_y0 + 40,
        stick_cy + 10,
        |c| c == PAD_PRESSED,
    );
    let dpad_up = find_first(&active, pad_x0, pad_cx - 40, pad_y0 + 25, stick_cy, |c| {
        c == PAD_PRESSED
    });
    let lb_btn = find_first(&active, pad_x0, pad_cx, pad_y0 - 20, pad_y0 + 18, |c| {
        c == PAD_PRESSED
    });
    let rt_bar = find_box(&active, pad_cx, pad_x1, pad_y0 - 45, pad_y0, |c| {
        c == PAD_PRESSED
    });
    let trig_y = (rt_bar.2 + rt_bar.3) / 2;
    assert_eq!(
        px_at(&active, a_chip.0, a_chip.1),
        DARK_ACCENT,
        "A chip shows a live press"
    );
    assert_eq!(
        px_at(&active, a_btn.0 + 2, a_btn.1 + 2),
        PAD_PRESSED,
        "A on the illustration"
    );
    assert_eq!(
        px_at(&active, scale_x(0.88), scale_y(0.36)),
        PAD_CAP,
        "B stays idle"
    );
    assert_eq!(
        px_at(&active, pad_cx, stick_cy - 6),
        PAD_PRESSED,
        "Guide between the sticks"
    );
    assert_eq!(
        px_at(&active, dpad_up.0 + 2, dpad_up.1 + 2),
        PAD_PRESSED,
        "D-pad active"
    );
    assert_eq!(
        px_at(&active, lb_btn.0 + 2, lb_btn.1 + 2),
        PAD_PRESSED,
        "left shoulder bumper"
    );
    assert_eq!(
        px_at(&active, (rt_bar.0 + rt_bar.1) / 2, trig_y),
        PAD_PRESSED,
        "partial right trigger travel"
    );
    assert_eq!(
        px_at(&active, rt_bar.1 + 12, trig_y),
        TRIGGER_TRACK,
        "unfilled right trigger track"
    );
    let lt_track = find_first(&active, pad_x0, pad_cx, trig_y - 2, trig_y + 2, |c| {
        c == TRIGGER_TRACK
    });
    assert_eq!(
        px_at(&active, lt_track.0 + 4, trig_y),
        TRIGGER_TRACK,
        "left trigger stays idle"
    );
    assert_eq!(
        px_at(&active, ls_cx - 4, stick_cy - 3),
        PAD_PRESSED,
        "left stick moves and clicks"
    );
    assert_eq!(
        px_at(&active, rs_cx, stick_cy),
        PAD_CAP,
        "right stick stays idle"
    );

    ui.set_pad_guide(false);
    assert_eq!(
        pixel(pad_cx, stick_cy),
        guide_rest,
        "Guide returns on release"
    );
    ui.set_pad_connected(false);
    let disc = capture();
    assert_eq!(
        px_at(&disc, a_btn.0 + 2, a_btn.1 + 2),
        PAD_CAP,
        "disconnect resets face buttons"
    );
    assert_eq!(
        px_at(&disc, ls_cx, stick_cy),
        PAD_CAP,
        "disconnect recenters the stick"
    );
    assert_eq!(
        px_at(&disc, (rt_bar.0 + rt_bar.1) / 2, trig_y),
        TRIGGER_TRACK,
        "disconnect resets triggers"
    );
    assert_eq!(
        px_at(&disc, a_chip.0, a_chip.1),
        [31, 35, 44],
        "disconnect clears stale presses"
    );
    ui.set_pad_connected(true);

    let f_actions = capture();
    // Locate the Factory reset button fill (dark error-container) to get the Device & firmware row center.
    let (_, ry) = find_first(&f_actions, 890, 960, 200, 620, |c| c == [45, 30, 32]);
    let actions_y = (ry + 16) as f32;
    let (_, dy) = find_first(&f_actions, 620, 720, 150, ry, |c| c == [31, 35, 44]);
    // DualSense is the last of the 5 mode rows right above the note and Device & firmware card.
    let dualsense_y = (dy + 4 * 60 + 28) as f32;
    let dualsense_y = if dualsense_y < ry as f32 - 80.0 {
        dualsense_y
    } else {
        (ry - 140) as f32
    };
    click(&ui, 620.0, dualsense_y);
    assert_eq!(*calls.borrow(), ["ble", "usb", "profile-4"]);
    click(&ui, 620.0, actions_y);
    assert_eq!(*calls.borrow(), ["ble", "usb", "profile-4", "save"]);

    const DARK_RAIL: [u8; 3] = [31, 35, 44];
    let before_modal = pixel(0, 0);
    click(&ui, 920.0, actions_y);
    assert_ne!(pixel(0, 0), before_modal, "reset presents a modal scrim");
    click(&ui, 660.0, 188.0);
    assert_eq!(
        *calls.borrow(),
        ["ble", "usb", "profile-4", "save"],
        "the modal blocks controls behind it"
    );
    key(&ui, Key::Escape);
    assert_eq!(pixel(0, 0), before_modal);
    assert_eq!(calls.borrow().len(), 4, "Escape cancels reset");
    const LIGHT_RAIL: [u8; 3] = [236, 239, 245];
    const DARK_PILL: [u8; 3] = [58, 36, 32];
    const LIGHT_PILL: [u8; 3] = [255, 219, 209];
    click(&ui, 44.0, 610.0);
    assert_eq!(pixel(0, 0), LIGHT_RAIL);
    assert_eq!(pixel(25, 83), LIGHT_PILL);

    click(&ui, 44.0, 83.0);
    assert_eq!(pixel(44, 64), LIGHT_RAIL);
    ui.window()
        .dispatch_event(WindowEvent::WindowActiveChanged(false));
    ui.window()
        .dispatch_event(WindowEvent::WindowActiveChanged(true));
    assert_eq!(
        pixel(44, 64),
        LIGHT_RAIL,
        "reactivation keeps the pointer-selected tab free of a keyboard outline"
    );
    key(&ui, Key::RightArrow);
    assert_eq!(pixel(25, 147), LIGHT_PILL, "Right Arrow selects Tuning");
    assert_eq!(
        pixel(44, 128),
        [90, 98, 112],
        "keyboard navigation still shows the focus outline"
    );
    click(&ui, 44.0, 610.0);
    assert_eq!(pixel(0, 0), DARK_RAIL);
    assert_eq!(pixel(25, 147), DARK_PILL);
    click(&ui, 44.0, 339.0);
    assert_eq!(pixel(25, 339), DARK_PILL);
    click(&ui, 44.0, 610.0);
    assert_eq!(pixel(25, 339), LIGHT_PILL);

    click(&ui, 952.0, 97.0);
    assert_eq!(ui.get_log_lines().row_count(), 0);
    click(&ui, 952.0, 97.0);
    assert_eq!(calls.borrow().last(), Some(&"clear"));
    assert_eq!(
        calls.borrow().len(),
        5,
        "an empty log cannot be cleared again"
    );

    click(&ui, 44.0, 275.0);
    assert_eq!(pixel(25, 275), LIGHT_PILL, "Firmware is reachable");
    key(&ui, Key::RightArrow);
    key(&ui, Key::RightArrow);
    assert_eq!(pixel(25, 83), LIGHT_PILL, "Log wraps to Controller");

    scroll(&ui, 700.0, 400.0, 5000.0);
    scroll(&ui, 700.0, 400.0, -220.0);
    pixel(0, 0);
    click(&ui, 920.0, actions_y);
    // Dispatch Enter before the dialog's entrance timer runs.
    key(&ui, Key::Return);
    assert_eq!(pixel(0, 0), LIGHT_RAIL, "Cancel receives initial focus");
    assert_eq!(calls.borrow().len(), 5);

    key(&ui, Key::Return);
    assert_ne!(pixel(0, 0), LIGHT_RAIL, "Enter reopens reset");
    key(&ui, Key::Tab);
    key(&ui, Key::Return);
    assert_eq!(calls.borrow().last(), Some(&"reset"));

    key(&ui, Key::Backtab);
    key(&ui, Key::Return);
    assert_ne!(pixel(0, 0), LIGHT_RAIL, "Reboot to SDP opens a dialog");
    ui.set_connected(false);
    key(&ui, Key::Tab);
    key(&ui, Key::Return);
    assert_eq!(
        calls.borrow().len(),
        6,
        "connection loss prevents confirmation"
    );
    assert_eq!(pixel(0, 0), LIGHT_RAIL, "Enter cancels when disconnected");

    ui.set_connected(true);
    scroll(&ui, 700.0, 400.0, 5000.0);
    scroll(&ui, 700.0, 400.0, -220.0);
    pixel(0, 0);
    click(&ui, 782.0, actions_y);
    assert_ne!(pixel(0, 0), LIGHT_RAIL, "Reboot to SDP reopens");
    key(&ui, Key::Tab);
    key(&ui, Key::Return);
    assert_eq!(calls.borrow().last(), Some(&"sdp"));

    // A DPI change must keep navigation and hit testing in logical coordinates.
    ui.window()
        .dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: 2.0 });
    ui.window().set_size(LogicalSize::new(480.0, 340.0));
    let physical_size = ui.window().size();
    assert_eq!((physical_size.width, physical_size.height), (960, 680));

    click(&ui, 278.0, 312.0);
    assert_eq!(pixel(528, 612), LIGHT_PILL, "compact Firmware selection");
    key(&ui, Key::RightArrow);
    key(&ui, Key::RightArrow);
    assert_eq!(pixel(848, 612), LIGHT_PILL, "compact Tester tab");
    key(&ui, Key::End);
    let compact_tester = capture();
    let (ctx, cty) = find_first(&compact_tester, 60, 260, 240, 560, |c| c == LIGHT_ACCENT);
    assert_eq!(
        px_at(&compact_tester, ctx + 4, cty + 4),
        LIGHT_ACCENT,
        "the Tester tab scrolls to the digital inputs with the keyboard"
    );

    key(&ui, Key::RightArrow);
    assert_eq!(pixel(48, 612), LIGHT_PILL, "Tester wraps to Controller");
    scroll(&ui, 230.0, 220.0, 5000.0);
    scroll(&ui, 230.0, 220.0, -560.0);
    let compact_f = capture();
    // 480x340 at scale_factor 2.0 renders at 960x680 physical pixels.
    let (_, cry) = find_first(&compact_f, 680, 920, 140, 560, |c| c == [252, 232, 230]);
    let before_reset = pixel(0, 0);
    click(&ui, 395.0, (cry / 2 + 12) as f32);
    assert_ne!(
        pixel(0, 0),
        before_reset,
        "reset can be reached by scrolling"
    );
    key(&ui, Key::Escape);
    assert_eq!(pixel(0, 0), before_reset);

    click(&ui, 440.0, 312.0);
    ui.window()
        .dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: 1.0 });
    ui.window().set_size(LogicalSize::new(1440.0, 900.0));
    let wide = capture();
    assert_eq!(
        px_at(&wide, 180, 189),
        LIGHT_PILL,
        "the docked tester leaves the Input tab selected in the expanded sidebar"
    );
    let (wax, way) = find_first(&wide, 104, 260, 580, 760, |c| c == LIGHT_ACCENT);
    assert_eq!(
        px_at(&wide, wax + 4, way + 6),
        LIGHT_ACCENT,
        "live tester state survives resize"
    );
}
