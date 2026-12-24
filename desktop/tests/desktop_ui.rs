#![cfg(feature = "gui")]

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{self, Key, Platform, PointerEventButton, WindowAdapter, WindowEvent};
use slint::{
    ComponentHandle, LogicalPosition, LogicalSize, ModelRc, Rgb8Pixel, SharedString, VecModel,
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

fn key(ui: &AppWindow, key: Key) {
    ui.window()
        .dispatch_event(WindowEvent::KeyPressed { text: key.into() });
    ui.window()
        .dispatch_event(WindowEvent::KeyReleased { text: key.into() });
}

fn rail_center(width: f32, height: f32, index: usize) -> (f32, f32) {
    if index == 6 {
        return if width >= 1440.0 {
            (110.0, height - 28.0 - 8.0 - 19.0)
        } else {
            (40.0, height - 28.0 - 8.0 - 27.0)
        };
    }
    if width >= 1440.0 {
        (110.0, 58.0 + 42.0 * index as f32 + 19.0)
    } else {
        (40.0, 54.0 + 58.0 * index as f32 + 27.0)
    }
}

const DARK_RAIL: [u8; 3] = [31, 35, 44];
const LIGHT_RAIL: [u8; 3] = [236, 239, 245];
const DARK_PILL: [u8; 3] = [58, 36, 32];
const LIGHT_PILL: [u8; 3] = [255, 219, 209];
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
    ui.window().set_size(LogicalSize::new(1200.0, 760.0));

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
        panic!("color pixel not found in ({x0}..{x1}, {y0}..{y1})");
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

    // Dark rail background at top-left
    assert_eq!(pixel(0, 0), DARK_RAIL);

    // Connect buttons on Controller hero card (locate primary USB fill and tonal BLE fill)
    ui.set_connected(false);
    ui.set_ble_busy(false);
    let hero = capture();
    let (usb_x, usb_y) = find_first(&hero, 700, 1180, 70, 200, |c| c == [240, 90, 56]);
    let (ble_x, ble_y) = find_first(&hero, usb_x + 120, 1180, usb_y, usb_y + 10, |c| {
        c == [43, 50, 64]
    });
    click(&ui, (ble_x + 20) as f32, (ble_y + 8) as f32);
    click(&ui, (ble_x + 20) as f32, (ble_y + 8) as f32);
    assert_eq!(
        *calls.borrow(),
        ["ble"],
        "BLE scanning blocks duplicate clicks"
    );
    ui.set_ble_busy(false);
    click(&ui, (usb_x + 20) as f32, (usb_y + 8) as f32);
    assert_eq!(*calls.borrow(), ["ble", "usb"]);

    // Navigate to Test view (index 3) and verify live pad rendering & disconnect reset
    let (tx, ty) = rail_center(1200.0, 760.0, 3);
    click(&ui, tx, ty);
    assert_eq!(
        pixel(24, ty as usize - 10),
        DARK_PILL,
        "Test rail pill selected"
    );

    ui.set_connected(true);
    ui.set_status_text("Connected via USB".into());
    ui.set_info_text("FW 2.0 · NVM ok · profile 2/5".into());
    ui.set_profiles(lines(&[
        "Switch Pro",
        "Xbox",
        "Stadia Classic",
        "Stadia BLE",
        "DualSense",
    ]));
    ui.set_profile_details(lines(&["Nintendo", "XInput", "Stadia", "BLE", "Sony"]));
    ui.set_current_profile(2);
    ui.set_pad_connected(true);
    ui.set_pad_kind("Stadia".into());
    ui.set_pad_a(true);
    ui.set_pad_guide(true);
    ui.set_pad_up(true);
    ui.set_pad_lb(true);
    ui.set_pad_ls(true);
    ui.set_lx(-1.0);
    ui.set_ly(1.0);
    ui.set_rt(0.7);
    ui.set_pad_pressed("Pressed: A, LB, LS, Guide, Up".into());

    let active = capture();
    let (pad_x0, pad_x1, pad_y0, pad_y1) = find_box(&active, 96, 620, 120, 560, |c| {
        c[0] > 235 && c[1] > 235 && c[2] > 235
    });
    let pad_cx = (pad_x0 + pad_x1) / 2;
    let a_btn = find_first(&active, pad_cx + 40, pad_x1, pad_y0 + 30, pad_y1, |c| {
        c == PAD_PRESSED
    });
    let rt_bar = find_box(&active, pad_cx, pad_x1, pad_y0 - 60, pad_y0, |c| {
        c == PAD_PRESSED
    });
    assert_eq!(
        px_at(&active, a_btn.0 + 2, a_btn.1 + 2),
        PAD_PRESSED,
        "A lights up on live pad"
    );
    assert_eq!(
        px_at(
            &active,
            (rt_bar.0 + rt_bar.1) / 2,
            (rt_bar.2 + rt_bar.3) / 2
        ),
        PAD_PRESSED,
        "partial right trigger travel"
    );

    // Disconnect clears stale presses
    ui.set_pad_connected(false);
    let disc = capture();
    assert_eq!(
        px_at(&disc, a_btn.0 + 2, a_btn.1 + 2),
        PAD_CAP,
        "disconnect resets face buttons"
    );
    assert_eq!(
        px_at(&disc, (rt_bar.0 + rt_bar.1) / 2, (rt_bar.2 + rt_bar.3) / 2),
        TRIGGER_TRACK,
        "disconnect resets trigger bar"
    );
    ui.set_pad_connected(true);

    // Switch to Settings (index 6) and toggle light theme (Theme row: System | Light | Dark)
    let (sx, sy) = rail_center(1200.0, 760.0, 6);
    click(&ui, sx, sy);
    let settings_frame = capture();
    // Locate the active Dark segment (secondary-container [43, 50, 64]) in the Theme row (top card)
    let (dark_seg_x, dark_seg_y) =
        find_first(&settings_frame, 550, 820, 100, 180, |c| c == [43, 50, 64]);
    // Light is immediately to the left of Dark in the 3-segment control
    click(&ui, (dark_seg_x - 60) as f32, (dark_seg_y + 10) as f32);
    assert_eq!(
        pixel(0, 0),
        LIGHT_RAIL,
        "Light theme applied from App Settings"
    );

    // Keyboard navigation across rail wraps from Settings to Controller
    click(&ui, 40.0, sy);
    assert_eq!(
        pixel(40, sy as usize - 24),
        LIGHT_RAIL,
        "pointer click avoids keyboard outline"
    );
    ui.window()
        .dispatch_event(WindowEvent::WindowActiveChanged(false));
    ui.window()
        .dispatch_event(WindowEvent::WindowActiveChanged(true));
    assert_eq!(
        pixel(40, sy as usize - 24),
        LIGHT_RAIL,
        "reactivation preserves no keyboard outline on pointer-selected item"
    );
    key(&ui, Key::RightArrow);
    let (_, cy) = rail_center(1200.0, 760.0, 0);
    assert_eq!(
        pixel(24, cy as usize - 10),
        LIGHT_PILL,
        "Settings wraps to Controller"
    );

    // Back to Log (index 5) and test clear button on empty log
    let (lx, ly) = rail_center(1200.0, 760.0, 5);
    click(&ui, lx, ly);
    assert_eq!(pixel(24, ly as usize - 10), LIGHT_PILL, "Log selected");

    // Switch to Controller (index 0), scroll to Danger zone, and test Reset confirmation modal + Escape
    let (cx, cy) = rail_center(1200.0, 760.0, 0);
    click(&ui, cx, cy);
    ui.window().dispatch_event(WindowEvent::PointerScrolled {
        position: LogicalPosition::new(600.0, 400.0),
        delta_x: 0.0,
        delta_y: -400.0,
    });
    let ctrl_frame = capture();
    let (rst_x, rst_y) = find_first(&ctrl_frame, 250, 1180, 200, 730, |c| c == [252, 232, 230]);
    let before_modal = pixel(0, 0);
    click(&ui, (rst_x + 20) as f32, (rst_y + 10) as f32);
    assert_ne!(pixel(0, 0), before_modal, "Reset opens modal scrim");
    key(&ui, Key::Escape);
    assert_eq!(pixel(0, 0), before_modal, "Escape cancels reset modal");
    assert_eq!(
        calls.borrow().len(),
        2,
        "Cancelled reset does not fire callback"
    );

    // DPI scale change & minimum size 760x520
    ui.window()
        .dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: 2.0 });
    ui.window().set_size(LogicalSize::new(760.0, 520.0));
    let phys = ui.window().size();
    assert_eq!((phys.width, phys.height), (1520, 1040));

    // Resize back to 1440x900 expanded drawer
    ui.window()
        .dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: 1.0 });
    ui.window().set_size(LogicalSize::new(1440.0, 900.0));
    let wide = capture();
    assert_eq!(
        px_at(&wide, 200, 77),
        LIGHT_PILL,
        "Controller selected in 220px expanded drawer"
    );
}
