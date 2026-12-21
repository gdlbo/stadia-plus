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

fn key(ui: &AppWindow, key: Key) {
    ui.window()
        .dispatch_event(WindowEvent::KeyPressed { text: key.into() });
    ui.window()
        .dispatch_event(WindowEvent::KeyReleased { text: key.into() });
}

const DARK_SURFACE: [u8; 3] = [17, 19, 24];
const LIGHT_SURFACE: [u8; 3] = [245, 246, 250];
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
    ui.show().expect("show desktop UI");
    ui.window().set_size(LogicalSize::new(1000.0, 640.0));

    // Exercise real pointer and keyboard events against the compiled Slint layout.
    // A fake clock advances transitions without sleeping or using a desktop session.
    let pixel = |x: usize, y: usize| {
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
        let sample = pixels[y * stride + x];
        [sample.r, sample.g, sample.b]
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
            assert_eq!(index, 3);
            calls.borrow_mut().push("profile");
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

    assert_eq!(pixel(0, 0), DARK_SURFACE);
    ui.set_pad_connected(true);
    assert_eq!(
        pixel(161, 26),
        [242, 139, 130],
        "live gamepad input does not imply a settings connection"
    );
    ui.set_pad_connected(false);
    click(&ui, 870.0, 173.0);
    click(&ui, 870.0, 173.0);
    click(&ui, 638.0, 173.0);
    assert_eq!(
        *calls.borrow(),
        ["ble"],
        "BLE scanning blocks duplicate and USB connects"
    );
    ui.set_ble_busy(false);
    click(&ui, 638.0, 173.0);
    assert_eq!(*calls.borrow(), ["ble", "usb"]);

    ui.set_profiles(lines(&[
        "Switch Pro",
        "Xbox",
        "Stadia Classic",
        "Stadia BLE",
        "DualSense",
    ]));
    assert_eq!(
        pixel(553, 528),
        [30, 34, 42],
        "disabled actions use a neutral fill"
    );
    assert_eq!(
        pixel(260, 235),
        [245, 246, 248],
        "dark mode retains the white shell artwork"
    );
    // Guide and both stick caps share a horizontal centerline in the Stadia artwork.
    let guide_rest = pixel(254, 309);
    assert_eq!(guide_rest, [242, 243, 246]);
    for center_x in [201, 322] {
        assert_eq!(pixel(center_x, 309), PAD_CAP, "stick cap at rest");
        for (x, y) in [
            (center_x - 22, 309),
            (center_x + 22, 309),
            (center_x, 287),
            (center_x, 331),
        ] {
            assert_eq!(pixel(x, y), DARK_ACCENT, "Stadia stick ring at rest");
        }
    }
    click(&ui, 620.0, 410.0);
    assert_eq!(
        *calls.borrow(),
        ["ble", "usb"],
        "offline profile selection is disabled"
    );

    ui.set_connected(true);
    ui.set_status_text("Connected via USB".into());
    assert_eq!(pixel(161, 26), [74, 222, 128], "settings are connected");
    ui.set_info_text("FW 1.4 · NVM ok · profile 2/5".into());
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

    assert_eq!(pixel(50, 522), DARK_ACCENT, "A chip shows a live press");
    assert_eq!(pixel(364, 280), PAD_PRESSED, "A on the illustration");
    assert_eq!(pixel(389, 259), PAD_CAP, "B stays idle");
    assert_eq!(pixel(254, 309), PAD_PRESSED, "Guide between the sticks");
    assert_eq!(pixel(153, 237), PAD_PRESSED, "diagonal D-pad up");
    assert_eq!(pixel(134, 257), PAD_PRESSED, "diagonal D-pad left");
    assert_eq!(pixel(173, 258), PAD_CAP, "D-pad right stays idle");
    assert_eq!(pixel(175, 192), PAD_PRESSED, "left shoulder bumper");
    assert_eq!(pixel(355, 168), PAD_PRESSED, "partial right trigger travel");
    assert_eq!(
        pixel(379, 168),
        TRIGGER_TRACK,
        "unfilled right trigger track"
    );
    assert_eq!(pixel(150, 168), TRIGGER_TRACK, "left trigger stays idle");
    assert_eq!(pixel(198, 306), PAD_PRESSED, "left stick moves and clicks");
    assert_eq!(
        pixel(222, 309),
        [220, 223, 230],
        "moving cap exposes the well"
    );
    assert_eq!(pixel(322, 309), PAD_CAP, "right stick stays idle");

    ui.set_pad_guide(false);
    assert_eq!(pixel(254, 309), guide_rest, "Guide returns on release");
    ui.set_pad_connected(false);
    assert_eq!(pixel(364, 280), PAD_CAP, "disconnect resets face buttons");
    assert_eq!(pixel(201, 309), PAD_CAP, "disconnect recenters the stick");
    assert_eq!(pixel(355, 168), TRIGGER_TRACK, "disconnect resets triggers");
    assert_eq!(
        pixel(50, 522),
        [31, 35, 44],
        "disconnect clears stale presses"
    );
    ui.set_pad_connected(true);

    click(&ui, 620.0, 418.0);
    click(&ui, 600.0, 552.0);
    assert_eq!(*calls.borrow(), ["ble", "usb", "profile", "save"]);

    click(&ui, 917.0, 552.0);
    assert_ne!(pixel(0, 0), DARK_SURFACE, "reset presents a modal scrim");
    click(&ui, 660.0, 188.0);
    assert_eq!(
        calls.borrow().len(),
        4,
        "the modal blocks controls behind it"
    );
    key(&ui, Key::Escape);
    assert_eq!(pixel(0, 0), DARK_SURFACE);
    assert_eq!(calls.borrow().len(), 4, "Escape cancels reset");

    click(&ui, 966.0, 26.0);
    assert_eq!(pixel(0, 0), LIGHT_SURFACE);
    assert_eq!(pixel(50, 522), LIGHT_ACCENT);

    click(&ui, 600.0, 90.0);
    key(&ui, Key::RightArrow);
    assert_eq!(pixel(697, 110), LIGHT_ACCENT, "Right Arrow selects Input");
    click(&ui, 966.0, 26.0);
    assert_eq!(pixel(697, 110), DARK_ACCENT);
    click(&ui, 811.0, 90.0);
    assert_eq!(pixel(811, 110), DARK_ACCENT);
    click(&ui, 966.0, 26.0);
    assert_eq!(pixel(811, 110), LIGHT_ACCENT);

    click(&ui, 952.0, 149.0);
    assert_eq!(ui.get_log_lines().row_count(), 0);
    click(&ui, 952.0, 149.0);
    assert_eq!(calls.borrow().last(), Some(&"clear"));
    assert_eq!(
        calls.borrow().len(),
        5,
        "an empty log cannot be cleared again"
    );

    click(&ui, 926.0, 90.0);
    assert_eq!(pixel(926, 110), LIGHT_ACCENT, "Tools is reachable");
    key(&ui, Key::RightArrow);
    assert_eq!(pixel(582, 110), LIGHT_ACCENT, "Tools wraps to Settings");

    ui.window().set_size(LogicalSize::new(960.0, 620.0));
    click(&ui, 605.0, 85.0);
    pixel(0, 0);
    click(&ui, 875.0, 552.0);
    assert_ne!(
        pixel(0, 0),
        LIGHT_SURFACE,
        "reset remains accessible in the narrower split layout"
    );
    key(&ui, Key::Return);
    assert_eq!(pixel(0, 0), LIGHT_SURFACE, "Cancel receives initial focus");
    assert_eq!(calls.borrow().len(), 5);

    click(&ui, 875.0, 552.0);
    pixel(0, 0);
    key(&ui, Key::Tab);
    key(&ui, Key::Return);
    assert_eq!(calls.borrow().last(), Some(&"reset"));

    click(&ui, 731.0, 552.0);
    pixel(0, 0);
    ui.set_connected(false);
    key(&ui, Key::Tab);
    key(&ui, Key::Return);
    assert_eq!(
        calls.borrow().len(),
        6,
        "connection loss prevents confirmation"
    );

    ui.set_connected(true);
    pixel(0, 0);
    click(&ui, 731.0, 552.0);
    pixel(0, 0);
    key(&ui, Key::Tab);
    key(&ui, Key::Return);
    assert_eq!(
        *calls.borrow(),
        ["ble", "usb", "profile", "save", "clear", "reset", "sdp"]
    );

    // A DPI change must keep navigation and hit testing in logical coordinates.
    ui.window()
        .dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: 2.0 });
    ui.window().set_size(LogicalSize::new(480.0, 340.0));
    let physical_size = ui.window().size();
    assert_eq!((physical_size.width, physical_size.height), (960, 680));

    click(&ui, 330.0, 85.0);
    assert_eq!(pixel(660, 212), LIGHT_ACCENT, "compact Tools selection");
    key(&ui, Key::RightArrow);
    assert_eq!(pixel(844, 212), LIGHT_ACCENT, "compact Tester tab");
    key(&ui, Key::End);
    assert_eq!(
        pixel(100, 450),
        LIGHT_ACCENT,
        "the Tester tab scrolls to the digital inputs with the keyboard"
    );

    key(&ui, Key::RightArrow);
    assert_eq!(pixel(116, 212), LIGHT_ACCENT, "Tester wraps to Settings");
    ui.window().dispatch_event(WindowEvent::PointerScrolled {
        position: LogicalPosition::new(230.0, 256.0),
        delta_x: 0.0,
        delta_y: -1000.0,
    });
    pixel(0, 0);
    // The language section sits below the device actions, so after
    // scrolling to the bottom the reset button is one section above it.
    click(&ui, 404.0, 215.0);
    assert_ne!(
        pixel(0, 0),
        LIGHT_SURFACE,
        "reset can be reached by scrolling"
    );
    key(&ui, Key::Escape);
    assert_eq!(pixel(0, 0), LIGHT_SURFACE);

    click(&ui, 420.0, 85.0);
    ui.window()
        .dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: 1.0 });
    ui.window().set_size(LogicalSize::new(1440.0, 900.0));
    assert_eq!(
        pixel(968, 110),
        LIGHT_ACCENT,
        "the docked tester leaves the Input tab selected"
    );
    assert_eq!(
        pixel(75, 637),
        LIGHT_ACCENT,
        "live tester state survives resize"
    );

    // Notifications: the error style uses its own container colour. Sampling the
    // dominant colour of the bottom-right corner does not depend on font metrics.
    let dominant = |ui: &AppWindow| {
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
        let mut counts = std::collections::HashMap::new();
        for y in (size.height as usize - 80)..(size.height as usize - 20) {
            for x in (size.width as usize - 90)..(size.width as usize - 24) {
                let p = pixels[y * stride + x];
                *counts.entry([p.r, p.g, p.b]).or_insert(0u32) += 1;
            }
        }
        counts.into_iter().max_by_key(|(_, n)| *n).unwrap().0
    };
    let idle = dominant(&ui);
    assert_eq!(idle, LIGHT_SURFACE, "no snackbar before a notification");
    ui.invoke_show_notification("Saved".into());
    let normal = dominant(&ui);
    assert_ne!(normal, idle, "snackbar appears for a notification");
    ui.invoke_show_error_notification("Save failed".into());
    let error = dominant(&ui);
    assert_ne!(error, idle, "error snackbar appears");
    assert_ne!(error, normal, "error snackbar uses the error container colour");
    ui.invoke_show_notification("Saved".into());
    assert_eq!(dominant(&ui), normal, "normal style returns after an error");
}
