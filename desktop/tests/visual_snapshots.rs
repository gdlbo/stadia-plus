#![cfg(feature = "gui")]

use std::cell::Cell;
use std::env;
use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{self, Platform, PointerEventButton, WindowAdapter, WindowEvent};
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
    ui.set_info_text("FW 2.0 · NVM ok · profile 2/5".into());
    ui.set_battery_text("88%".into());
    ui.set_unsaved(true);
    ui.set_profiles(lines(&[
        "Switch Pro",
        "Xbox",
        "Stadia Classic",
        "Stadia BLE",
        "DualSense",
    ]));
    ui.set_profile_details(lines(&[
        "Switch Pro layout · classic Bluetooth · no USB audio",
        "Xbox BLE identity · XUSB input · BLE settings",
        "Stadia Classic HID · wired settings · USB audio",
        "Stadia BLE HID · BLE settings · USB audio",
        "DualSense-compatible USB input · USB audio",
    ]));
    ui.set_current_profile(4);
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
    ui.set_pad_kind("DualSense".into());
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
    ui.set_pad_latency("Latency estimate ~2.0 ms · 247 reports/s · interval 4.0 ms".into());
    ui.set_raw_report("03 00 08 00 11 35 55 9E B5 2E B8 00 00 00 01 00 FF".into());
    ui.set_preview_axes(model([-0.49, -0.29, 0.22, 0.38, 0.14, 0.72]));
    ui.set_preview_extent(model([
        -0.98, -0.95, -0.92, -0.96, 0.0, 0.0, 0.96, 0.98, 0.94, 0.99, 1.0, 1.0,
    ]));

    ui.set_firmware_mode("sdp_locked".into());
    ui.set_unlock_verdict("blocked".into());
    ui.set_unlock_check_items(model([
        UnlockCheckItem {
            status: 0,
            text: "Update mode (SDP 1FC9:0135) detected".into(),
        },
        UnlockCheckItem {
            status: 0,
            text: "Locked (SP/SE Blank): secure boot is on".into(),
        },
        UnlockCheckItem {
            status: 1,
            text: "Serial could not be read: check the label".into(),
        },
        UnlockCheckItem {
            status: 2,
            text: "Confirm below that the unlock is one-time and irreversible".into(),
        },
    ]));
    ui.set_tools_detail_rows(model(
        [
            ("Controller", "Google Stadia Controller"),
            ("Connection", "USB · DualSense"),
            ("USB ID", "054C:0CE6"),
        ]
        .map(|(label, value)| ControllerDetail {
            label: label.into(),
            value: value.into(),
        }),
    ));
    ui.set_file_name("stadia-plus.bin".into());
    ui.set_file_report("stadia-plus.bin · Valid Stadia+ firmware image".into());
    ui.set_image_ready(true);
    ui.set_flashloader_loaded(model([true, true, false]));
    ui.set_flashloader_ready(false);
    ui.set_tools_input_sources(lines(&["Automatic", "Google Stadia Controller · USB"]));
    ui.set_tools_config_sources(lines(&["Automatic", "Stadia+ configuration · USB"]));
    ui.set_tools_input_details("DualSense HID · USB · 054C:0CE6".into());

    let log = [
        "[12:00:02] USB controller connected · DualSense",
        "[12:00:02] FW 2.0 · Tuning record loaded (50 keys)",
        "[12:00:04] Input opened · Google Stadia Controller · USB",
        "[12:00:06] Left stick dead zone set to 8%",
        "[12:00:08] Settings saved",
        "[12:00:10] A down · LB down · D-pad Up",
    ];
    ui.set_log_lines(lines(&log));
    ui.set_log_text(log.join("\n").into());
    ui.set_host_log_lines(lines(&[
        "00:01 · out 0x05 len 48",
        "00:02 · out 0x05 len 48",
    ]));
    ui.set_host_log_text("00:01 · out 0x05 len 48\n00:02 · out 0x05 len 48".into());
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

fn render(
    platform: &SnapshotPlatform,
    ui: &AppWindow,
    width: usize,
    height: usize,
) -> Vec<Rgb8Pixel> {
    let size = ui.window().size();
    assert_eq!((size.width as usize, size.height as usize), (width, height));
    let mut pixels = vec![Rgb8Pixel::default(); width * height];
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

fn navigation_center(width: usize, height: usize, index: usize) -> (usize, usize) {
    if index == 6 {
        // Pinned bottom Settings item
        return if width >= 1440 {
            (110, height - 28 - 8 - 19)
        } else {
            (40, height - 28 - 8 - 27)
        };
    }
    if width >= 1440 {
        // Expanded 220px drawer: header 58px, item height 38px, gap 4px
        (110, 58 + 42 * index + 19)
    } else {
        // Collapsed 80px rail: header 54px, item height 54px, gap 4px
        (40, 54 + 58 * index + 27)
    }
}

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
    ui.show().expect("show desktop UI");
    let theme = ui.global::<M3Theme>();

    for (width, height) in [(1920, 1080), (1440, 900), (1000, 640), (760, 520)] {
        ui.window()
            .set_size(LogicalSize::new(width as f32, height as f32));
        for (mode, scheme) in [(2, "dark"), (1, "light")] {
            theme.invoke_apply_mode(mode);
            let save = |name, pixels: &[Rgb8Pixel]| {
                let path = output.join(format!("{width}x{height}-{scheme}-{name}.png"));
                write_png(&path, width, height, pixels)
                    .unwrap_or_else(|err| panic!("write {}: {err}", path.display()));
            };
            let capture = || render(&platform, &ui, width, height);

            for (index, name) in [
                "controller",
                "tuning",
                "buttons",
                "test",
                "firmware",
                "log",
                "settings",
            ]
            .into_iter()
            .enumerate()
            {
                let (x, y) = navigation_center(width, height, index);
                click(&ui, x as f32, y as f32);
                let frame = capture();
                assert_eq!(
                    rgb(frame[width - 1]),
                    color_rgb(theme.get_surface()),
                    "{width}x{height} {scheme}: {name} app-bar surface"
                );
                save(name, &frame);
            }

            // Snackbar capture on Log view
            let (x, y) = navigation_center(width, height, 5);
            click(&ui, x as f32, y as f32);
            capture();
            ui.invoke_show_notification("Settings code copied".into());
            let snackbar = capture();
            save("snackbar", &snackbar);
            platform
                .clock
                .set(platform.clock.get() + Duration::from_secs(4));
            capture();
        }
    }

    // Extra sub-tab captures (1440x900 dark & 1000x640 light)
    for (width, height, mode, scheme) in [(1440, 900, 2, "dark"), (1000, 640, 1, "light")] {
        ui.window()
            .set_size(LogicalSize::new(width as f32, height as f32));
        theme.invoke_apply_mode(mode);
        let save = |name, pixels: &[Rgb8Pixel]| {
            let path = output.join(format!("{width}x{height}-{scheme}-{name}.png"));
            write_png(&path, width, height, pixels)
                .unwrap_or_else(|err| panic!("write {}: {err}", path.display()));
        };
        let capture = || render(&platform, &ui, width, height);
        let rail_x = if width >= 1440 { 220.0 } else { 80.0 };
        let sub_y = if width >= 1180 { 26.0 } else { 71.0 };
        let sub_x0 = if width >= 1180 {
            rail_x + 92.0
        } else {
            rail_x + 14.0
        };

        // Tuning sub-tabs: Triggers (1), D-pad (2), Vibration & power (3), Calibration (4)
        let (tx, ty) = navigation_center(width, height, 1);
        click(&ui, tx as f32, ty as f32);
        capture();
        for (offset_x, name) in [
            (92.0, "tuning-triggers"),
            (164.0, "tuning-dpad"),
            (268.0, "tuning-vibration"),
            (378.0, "tuning-calibration"),
        ] {
            click(&ui, sub_x0 + offset_x, sub_y);
            save(name, &capture());
        }

        // Buttons sub-tabs: Turbo (1), Macros (2)
        let (bx, by) = navigation_center(width, height, 2);
        click(&ui, bx as f32, by as f32);
        capture();
        let b_sub_x0 = if width >= 1180 {
            rail_x + 98.0
        } else {
            rail_x + 14.0
        };
        click(&ui, b_sub_x0 + 82.0, sub_y);
        save("buttons-turbo", &capture());
        click(&ui, b_sub_x0 + 146.0, sub_y);
        save("buttons-macros", &capture());
    }

    // Log Host packets sub-tab at 1000x640 dark
    ui.window().set_size(LogicalSize::new(1000.0, 640.0));
    theme.invoke_apply_mode(2);
    let (lx, ly) = navigation_center(1000, 640, 5);
    click(&ui, lx as f32, ly as f32);
    render(&platform, &ui, 1000, 640);
    click(&ui, 198.0, 71.0);
    let host_frame = render(&platform, &ui, 1000, 640);
    write_png(
        &output.join("1000x640-dark-log-host.png"),
        1000,
        640,
        &host_frame,
    )?;

    // Russian locale pass (longest labels) at 1000x640 dark and 760x520 dark
    slint::select_bundled_translation("ru").expect("select Russian snapshot labels");
    ui.set_language_index(1);
    for (width, height, pages) in [
        (1000, 640, vec![0, 1, 2, 3, 4, 5, 6]),
        (760, 520, vec![1, 2]),
    ] {
        ui.window()
            .set_size(LogicalSize::new(width as f32, height as f32));
        for index in pages {
            let name = match index {
                0 => "ru-controller",
                1 => "ru-tuning",
                2 => "ru-buttons",
                3 => "ru-test",
                4 => "ru-firmware",
                5 => "ru-log",
                _ => "ru-settings",
            };
            let (x, y) = navigation_center(width, height, index);
            click(&ui, x as f32, y as f32);
            let frame = render(&platform, &ui, width, height);
            write_png(
                &output.join(format!("{width}x{height}-dark-{name}.png")),
                width,
                height,
                &frame,
            )?;
        }
    }
    ui.hide().expect("hide desktop UI");
    Ok(())
}

fn write_png(path: &Path, width: usize, height: usize, pixels: &[Rgb8Pixel]) -> io::Result<()> {
    assert_eq!(pixels.len(), width * height);
    let mut raw = Vec::with_capacity(height * (1 + 3 * width));
    for row in pixels.chunks_exact(width) {
        raw.push(0);
        for &pixel in row {
            raw.extend_from_slice(&rgb(pixel));
        }
    }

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
    header.extend_from_slice(&[8, 2, 0, 0, 0]);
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
