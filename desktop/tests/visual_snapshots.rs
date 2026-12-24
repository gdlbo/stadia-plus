#![cfg(feature = "gui")]

use std::cell::Cell;
use std::env;
use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{self, Key, Platform, PointerEventButton, WindowAdapter, WindowEvent};
use slint::{
    Color, ComponentHandle, LogicalPosition, LogicalSize, ModelRc, Rgb8Pixel, SharedString,
    VecModel,
};
use stadia_core::protocol::{key, DEFAULT_RECORD, OPTION_AUDIO_RUMBLE, OPTION_BATTERY_ALERT};

slint::include_modules!();

struct SnapshotPlatform {
    window: Rc<MinimalSoftwareWindow>,
    clock: Rc<Cell<Duration>>,
}

impl Platform for SnapshotPlatform {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        Ok(self.window.clone())
    }

    fn duration_since_start(&self) -> Duration {
        self.clock.get()
    }
}

fn model<T: Clone + 'static>(rows: impl IntoIterator<Item = T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(rows.into_iter().collect::<Vec<_>>()))
}

fn lines(rows: &[&str]) -> ModelRc<SharedString> {
    model(rows.iter().copied().map(SharedString::from))
}

fn populate(ui: &AppWindow) {
    ui.set_connected(true);
    ui.set_status_text("Connected via USB".into());
    ui.set_info_text("FW 1.4 · NVM ok · profile 2/5".into());
    ui.set_profiles(lines(&[
        "Switch Pro",
        "Xbox",
        "Stadia Classic",
        "Stadia BLE",
        "DualSense",
    ]));
    ui.set_profile_details(lines(&[
        "Nintendo Switch",
        "XInput",
        "Stadia over USB / Classic",
        "Stadia over Bluetooth LE",
        "PlayStation layout",
    ]));
    ui.set_current_profile(2);
    ui.set_tools_status("Settings read from controller".into());
    ui.set_tools_can_calibrate(true);
    ui.set_tools_can_rumble(true);
    ui.set_tools_range_status(2);
    ui.set_tools_options(i32::from(OPTION_BATTERY_ALERT));
    ui.set_tools_options_supported(i32::from(OPTION_BATTERY_ALERT | OPTION_AUDIO_RUMBLE));
    ui.set_tools_socd_supported(true);
    ui.set_tools_macro_supported(true);
    ui.set_tools_macro_enabled(true);
    ui.set_tools_macro_trigger(1);
    ui.set_tools_macro_steps(lines(&["120 ms · A", "80 ms · Neutral"]));

    let mut tuning = DEFAULT_RECORD;
    tuning[key::DEADZONE] = 8;
    tuning[key::RIGHT_DEADZONE] = 6;
    tuning[key::LEFT_EXPONENT] = 20;
    tuning[key::OUTER_DEADZONE] = 3;
    tuning[key::RUMBLE] = 75;
    tuning[key::TRIGGER_LOW] = 5;
    tuning[key::SOCD] = 1;
    ui.set_tools_settings(model(tuning.map(i32::from)));
    ui.set_preview_settings(model(tuning.map(i32::from)));

    ui.set_pad_connected(true);
    ui.set_pad_kind("Stadia".into());
    ui.set_pad_a(true);
    ui.set_pad_lb(true);
    ui.set_pad_up(true);
    ui.set_lx(-0.58);
    ui.set_ly(-0.34);
    ui.set_rx(0.24);
    ui.set_ry(0.42);
    ui.set_lt(0.18);
    ui.set_rt(0.72);
    ui.set_pad_pressed("Pressed: A, LB, Up".into());
    ui.set_pad_values("LX −0.58  LY −0.34  RX +0.24  RY +0.42  LT 0.18  RT 0.72".into());
    ui.set_pad_latency("USB · 1.0 ms · 1000 Hz".into());
    ui.set_raw_report("03 00 08 00 11 35 55 9E B5 2E B8 00 00 00 01 00 FF".into());
    ui.set_preview_axes(model([-0.49, -0.29, 0.22, 0.38, 0.14, 0.72]));
    ui.set_preview_extent(model([
        -0.98, -0.95, -0.92, -0.96, 0.0, 0.0, 0.96, 0.98, 0.94, 0.99, 1.0, 1.0,
    ]));
    ui.set_preview_result(
        "Preview · LX −0.49  LY −0.29  RX +0.22  RY +0.38  LT 0.14  RT 0.72\nPressed: A, LB, Up"
            .into(),
    );

    ui.set_firmware_mode("custom_usb".into());
    ui.set_tools_detail_rows(model(
        [
            ("Controller", "Google Stadia Controller"),
            ("Connection", "USB · Stadia Classic"),
            ("USB ID", "18D1:9400"),
        ]
        .map(|(label, value)| ControllerDetail {
            label: label.into(),
            value: value.into(),
        }),
    ));
    ui.set_tools_images(lines(&[
        "Stadia+ · Recommended",
        "Stadia+ · Diagnostic CDC",
    ]));
    ui.set_tools_firmware_summary("Image verified".into());
    ui.set_tools_firmware(
        "Stadia+ · Release\nImage verified · 8,388,608 bytes\nfirmware/stadia-plus.bin".into(),
    );
    ui.set_file_report("stadia-plus.bin · Valid Stadia+ firmware image".into());
    ui.set_image_ready(true);
    ui.set_tools_input_sources(lines(&["Automatic", "Google Stadia Controller · USB"]));
    ui.set_tools_config_sources(lines(&["Automatic", "Stadia+ configuration · USB"]));
    ui.set_tools_input_details("Stadia HID · USB · 18D1:9400".into());

    let log = [
        "[12:00:02] USB controller connected · Stadia Classic",
        "[12:00:02] FW 1.4 · Tuning record loaded (50 keys)",
        "[12:00:04] Input opened · Google Stadia Controller · USB",
        "[12:00:06] Left stick dead zone set to 8%",
        "[12:00:08] Settings saved",
        "[12:00:10] A down · LB down · D-pad Up",
    ];
    ui.set_log_lines(lines(&log));
    ui.set_log_text(log.join("\n").into());
}

fn click(ui: &AppWindow, x: f32, y: f32) {
    let position = LogicalPosition::new(x, y);
    let button = PointerEventButton::Left;
    let window = ui.window();
    window.dispatch_event(WindowEvent::PointerMoved { position });
    window.dispatch_event(WindowEvent::PointerPressed { position, button });
    window.dispatch_event(WindowEvent::PointerReleased { position, button });
    window.dispatch_event(WindowEvent::PointerExited);
}

fn escape(ui: &AppWindow) {
    ui.window().dispatch_event(WindowEvent::KeyPressed {
        text: Key::Escape.into(),
    });
    ui.window().dispatch_event(WindowEvent::KeyReleased {
        text: Key::Escape.into(),
    });
}

fn render(
    platform: &SnapshotPlatform,
    ui: &AppWindow,
    width: usize,
    height: usize,
) -> Vec<Rgb8Pixel> {
    let size = ui.window().size();
    assert_eq!((size.width as usize, size.height as usize), (width, height));
    let mut pixels = vec![Rgb8Pixel::default(); width * height];
    // Start the animations, let popup timers fire, then settle before the snackbar expires.
    for _ in 0..3 {
        platform
            .clock
            .set(platform.clock.get() + Duration::from_millis(175));
        platform::update_timers_and_animations();
        ui.window().request_redraw();
        assert!(platform.window.draw_if_needed(|renderer| {
            renderer.render(&mut pixels, width);
        }));
    }
    pixels
}

fn rgb(pixel: Rgb8Pixel) -> [u8; 3] {
    [pixel.r, pixel.g, pixel.b]
}

fn color_rgb(color: Color) -> [u8; 3] {
    [color.red(), color.green(), color.blue()]
}

fn navigation_center(width: usize, height: usize, first_y: usize, index: usize) -> (usize, usize) {
    if width >= 1180 {
        // Expanded 200px desktop sidebar: 44px rows with 4px gap.
        (100, first_y + 48 * index)
    } else if width >= 720 {
        (44, first_y + 64 * index)
    } else {
        // Compact includes the sixth (Tester) item, even though we capture the main five.
        (width / 6 * index + width / 12, height - 28)
    }
}

fn scroll_firmware(ui: &AppWindow, delta_y: f32) {
    ui.window().dispatch_event(WindowEvent::PointerScrolled {
        position: LogicalPosition::new(230.0, 210.0),
        delta_x: 0.0,
        delta_y,
    });
    ui.window().dispatch_event(WindowEvent::PointerExited);
}

// STADIA_SNAPSHOT_DIR overrides desktop/target/visual_snapshots.
#[test]
#[ignore = "generates desktop visual review artifacts"]
fn visual_snapshots() -> io::Result<()> {
    let output = env::var_os("STADIA_SNAPSHOT_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("target/visual_snapshots"));
    fs::create_dir_all(&output)?;
    println!("Desktop snapshots: {}", output.display());

    let platform = SnapshotPlatform {
        window: MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer),
        clock: Rc::new(Cell::new(Duration::ZERO)),
    };
    platform::set_platform(Box::new(SnapshotPlatform {
        window: platform.window.clone(),
        clock: platform.clock.clone(),
    }))
    .expect("install snapshot platform");

    let ui = AppWindow::new().expect("create desktop UI");
    slint::select_bundled_translation("en").expect("select English snapshot labels");
    populate(&ui);
    ui.on_tools_default_settings(|| panic!("snapshot must never confirm reset"));
    ui.show().expect("show desktop UI");
    let theme = ui.global::<M3Theme>();
    let mut selected = 0;

    for (width, height, defaults_x, defaults_y) in [
        (1440, 900, 1000.0, 100),
        (1000, 640, 725.0, 107),
        (480, 340, 165.0, 103),
    ] {
        ui.window()
            .set_size(LogicalSize::new(width as f32, height as f32));
        for (mode, scheme) in [(2, "dark"), (1, "light")] {
            theme.invoke_apply_mode(mode);
            assert_eq!(theme.get_is_dark(), mode == 2);
            let save = |name, pixels: &[Rgb8Pixel]| {
                let path = output.join(format!("{width}x{height}-{scheme}-{name}.png"));
                write_png(&path, width, height, pixels)
                    .unwrap_or_else(|err| panic!("write {}: {err}", path.display()));
            };
            let capture = || render(&platform, &ui, width, height);
            // Read the current rail/sidebar's selected pill so a header doesn't shift every click.
            let first_y = if width >= 1180 {
                let frame = capture();
                let pill_color = color_rgb(theme.get_primary_container());
                let is_pill = |y: usize| rgb(frame[y * width + 180]) == pill_color;
                let top = (0..height)
                    .find(|&y| is_pill(y))
                    .expect("selected sidebar pill");
                let bottom = (top..height)
                    .find(|&y| !is_pill(y))
                    .expect("end of sidebar pill");
                (top + bottom) / 2 - 48 * selected
            } else if width >= 720 {
                let frame = capture();
                let pill_color = color_rgb(theme.get_primary_container());
                let is_pill = |y: usize| rgb(frame[y * width + 61]) == pill_color;
                let top = (0..height)
                    .find(|&y| is_pill(y))
                    .expect("selected rail pill");
                let bottom = (top..height)
                    .find(|&y| !is_pill(y))
                    .expect("end of rail pill");
                (top + bottom) / 2 + 13 - 64 * selected
            } else {
                0
            };
            let destination = |index| navigation_center(width, height, first_y, index);

            for (index, name) in ["controller", "tuning", "input", "firmware", "log"]
                .into_iter()
                .enumerate()
            {
                let (x, y) = destination(index);
                click(&ui, x as f32, y as f32);
                if name == "firmware" && width < 720 {
                    capture();
                    scroll_firmware(&ui, -285.0);
                }
                let frame = capture();
                // Sample the selected pill to the right of its icon/label, and the unoccluded app bar.
                let (pill_x, pill_y) = if width >= 1180 {
                    (180, y)
                } else if width >= 720 {
                    (x + 17, y - 13)
                } else {
                    (x + 17, y - 9)
                };
                assert_eq!(
                    rgb(frame[pill_y * width + pill_x]),
                    color_rgb(theme.get_primary_container()),
                    "{width}x{height} {scheme}: {name} is not selected"
                );
                assert_eq!(
                    rgb(frame[width - 1]),
                    color_rgb(theme.get_surface()),
                    "{scheme} app-bar surface"
                );
                save(name, &frame);
                if name == "firmware" && width < 720 {
                    scroll_firmware(&ui, 1000.0);
                }
            }

            let (x, y) = destination(1);
            click(&ui, x as f32, y as f32);
            let tuning = capture();
            // Tuning's Defaults action opens the dialog without applying any change.
            let divider = color_rgb(theme.get_outline_variant());
            let app_bar_bottom = (0..120)
                .find(|&y| rgb(tuning[y * width + width - 1]) == divider)
                .expect("app-bar divider is visible");
            click(&ui, defaults_x, (app_bar_bottom + defaults_y) as f32);
            let modal = capture();
            assert_ne!(
                rgb(modal[width - 1]),
                rgb(tuning[width - 1]),
                "{width}x{height} {scheme}: missing dialog scrim"
            );
            save("modal", &modal);
            escape(&ui);
            assert_eq!(
                rgb(capture()[width - 1]),
                rgb(tuning[width - 1]),
                "Escape must dismiss the dialog"
            );

            let (x, y) = destination(4);
            click(&ui, x as f32, y as f32);
            selected = 4;
            capture();
            ui.invoke_show_notification("Settings code copied".into());
            let snackbar = capture();
            let inverse = color_rgb(theme.get_inverse_surface());
            let inset = if width < 720 { 12 } else { 16 };
            let bottom = height - if width < 720 { 56 } else { 0 };
            let sample = (bottom - inset - 24) * width + (width - inset - 6);
            assert_eq!(
                rgb(snackbar[sample]),
                inverse,
                "{width}x{height} {scheme}: missing snackbar surface"
            );
            save("snackbar", &snackbar);
            platform
                .clock
                .set(platform.clock.get() + Duration::from_secs(4));
            assert_ne!(rgb(capture()[sample]), inverse, "snackbar must expire");
        }
    }
    ui.hide().expect("hide desktop UI");
    Ok(())
}

fn write_png(path: &Path, width: usize, height: usize, pixels: &[Rgb8Pixel]) -> io::Result<()> {
    assert_eq!(pixels.len(), width * height);
    let mut raw = Vec::with_capacity(height * (1 + 3 * width));
    for row in pixels.chunks_exact(width) {
        raw.push(0); // No PNG row filter.
        for &pixel in row {
            raw.extend_from_slice(&rgb(pixel));
        }
    }

    // zlib wrapper with byte-aligned stored DEFLATE blocks.
    let mut zlib = vec![0x78, 0x01];
    let mut a = 1u32;
    let mut b = 0u32;
    let mut blocks = raw.chunks(u16::MAX as usize).peekable();
    while let Some(block) = blocks.next() {
        let len = block.len() as u16;
        zlib.push(u8::from(blocks.peek().is_none()));
        zlib.extend_from_slice(&len.to_le_bytes());
        zlib.extend_from_slice(&(!len).to_le_bytes());
        zlib.extend_from_slice(block);
        for &byte in block {
            a = (a + u32::from(byte)) % 65_521;
            b = (b + a) % 65_521;
        }
    }
    zlib.extend_from_slice(&((b << 16) | a).to_be_bytes());

    let mut out = BufWriter::new(File::create(path)?);
    out.write_all(b"\x89PNG\r\n\x1a\n")?;
    let mut header = Vec::with_capacity(13);
    header.extend_from_slice(&(width as u32).to_be_bytes());
    header.extend_from_slice(&(height as u32).to_be_bytes());
    header.extend_from_slice(&[8, 2, 0, 0, 0]); // RGB8, no interlace.
    png_chunk(&mut out, b"IHDR", &header)?;
    png_chunk(&mut out, b"IDAT", &zlib)?;
    png_chunk(&mut out, b"IEND", &[])?;
    out.flush()
}

fn png_chunk(out: &mut impl Write, kind: &[u8; 4], data: &[u8]) -> io::Result<()> {
    const CRC_TABLE: [u32; 256] = {
        let mut table = [0; 256];
        let mut i = 0;
        while i < table.len() {
            let mut crc = i as u32;
            let mut bit = 0;
            while bit < 8 {
                crc = (crc >> 1) ^ if crc & 1 == 1 { 0xedb8_8320 } else { 0 };
                bit += 1;
            }
            table[i] = crc;
            i += 1;
        }
        table
    };
    let mut crc = u32::MAX;
    for &byte in kind.iter().chain(data) {
        crc = (crc >> 8) ^ CRC_TABLE[usize::from(crc as u8 ^ byte)];
    }
    out.write_all(&(data.len() as u32).to_be_bytes())?;
    out.write_all(kind)?;
    out.write_all(data)?;
    out.write_all(&(!crc).to_be_bytes())
}
