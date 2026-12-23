//! Slint desktop GUI and input tester.

use std::collections::VecDeque;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, SyncSender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
#[cfg(not(windows))]
use std::time::{SystemTime, UNIX_EPOCH};

use slint::{Model, ModelRc, SharedString, VecModel};

use crate::gamepad::{self, DeviceInfo, PadState};
use crate::i18n::{self, t, tf};
use crate::protocol::{
    export_record, extend_record_v1, import_record, profile_details, record_valid, DEFAULT_RECORD,
    LEGACY_RECORD_LEN, PROFILES, RECORD_LEN, TUNING_LEN,
};
use crate::tools_data::{self, CatalogEntry, Diagnostics, Verification};
use device_tools::Request;

#[path = "device_tools.rs"]
mod device_tools;

slint::include_modules!();

type Log = Arc<Mutex<Vec<SharedString>>>;
static FILE_LOG: OnceLock<SyncSender<String>> = OnceLock::new();

fn strings(values: impl IntoIterator<Item = String>) -> ModelRc<SharedString> {
    ModelRc::new(VecModel::from(
        values
            .into_iter()
            .map(SharedString::from)
            .collect::<Vec<_>>(),
    ))
}

fn tuning_model(tuning: Option<&[u8]>) -> ModelRc<i32> {
    let rows = tuning
        .into_iter()
        .flatten()
        .map(|&value| i32::from(value))
        .collect::<Vec<_>>();
    ModelRc::new(VecModel::from(rows))
}

fn post(weak: &slint::Weak<AppWindow>, update: impl FnOnce(AppWindow) + Send + 'static) {
    let weak = weak.clone();
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(ui) = weak.upgrade() {
            update(ui);
        }
    });
}

#[cfg(windows)]
fn timestamp() -> String {
    #[repr(C)]
    struct SysTime {
        year: u16,
        month: u16,
        day_of_week: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
        millis: u16,
    }
    extern "system" {
        fn GetLocalTime(out: *mut SysTime);
    }
    let mut t: SysTime = unsafe { std::mem::zeroed() };
    unsafe { GetLocalTime(&mut t) };
    format!(
        "[{:02}:{:02}:{:02}.{:03}]",
        t.hour, t.minute, t.second, t.millis
    )
}

#[cfg(not(windows))]
fn timestamp() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!(
        "[{:02}:{:02}:{:02}]",
        (secs / 3600) % 24,
        (secs / 60) % 60,
        secs % 60
    )
}

fn push_log(ui: &AppWindow, log: &Log, text: impl Into<SharedString>) {
    let mut guard = log.lock().unwrap();
    let line = format!("{} {}", timestamp(), text.into());
    write_log_line(line.clone());
    guard.insert(0, line.into());
    if guard.len() > 400 {
        guard.truncate(400);
    }
    let snapshot = guard.clone();
    drop(guard);
    // Lines are stored newest first; the clipboard text reads oldest first.
    let text = snapshot
        .iter()
        .rev()
        .map(SharedString::as_str)
        .collect::<Vec<_>>()
        .join("\n");
    ui.set_log_text(text.into());
    ui.set_log_lines(ModelRc::new(VecModel::from(snapshot)));
}

fn write_log_line(line: String) {
    if let Some(file_log) = FILE_LOG.get() {
        let _ = file_log.try_send(line);
    }
}

fn trace_ui(message: impl std::fmt::Display) {
    write_log_line(format!("{} {message}", timestamp()));
}

/// Per-user data directory: `%LOCALAPPDATA%\StadiaController` on Windows,
/// `$XDG_DATA_HOME/StadiaController` (default `~/.local/share`) elsewhere.
fn data_dir() -> PathBuf {
    let base = if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("XDG_DATA_HOME")
            .filter(|path| !path.is_empty())
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share"))
            })
    };
    base.unwrap_or_else(std::env::temp_dir)
        .join("StadiaController")
}

/// Small `key=value` preferences file next to the logs (theme, language).
fn settings_path() -> PathBuf {
    data_dir().join("settings.ini")
}

fn load_setting(key: &str) -> Option<String> {
    let text = std::fs::read_to_string(settings_path()).ok()?;
    text.lines().find_map(|line| {
        let (k, v) = line.split_once('=')?;
        (k.trim() == key).then(|| v.trim().to_owned())
    })
}

fn save_setting(key: &str, value: &str) {
    let path = settings_path();
    let mut lines: Vec<String> = std::fs::read_to_string(&path)
        .unwrap_or_default()
        .lines()
        .filter(|line| line.split_once('=').map(|(k, _)| k.trim()) != Some(key))
        .map(str::to_owned)
        .collect();
    lines.push(format!("{key}={value}"));
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(path, lines.join("\n") + "\n");
}

fn start_file_logger() -> Option<PathBuf> {
    let directory = data_dir().join("logs");
    std::fs::create_dir_all(&directory).ok()?;
    let path = directory.join("app.log");
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .ok()?;
    let (sender, receiver) = mpsc::sync_channel::<String>(256);
    FILE_LOG.set(sender).ok()?;
    std::thread::spawn(move || {
        while let Ok(line) = receiver.recv() {
            if writeln!(file, "{line}").is_err() {
                break;
            }
        }
    });
    Some(path)
}

struct UiHeartbeat {
    started: Instant,
    tick: AtomicU64,
    frame_started: AtomicU64,
}

impl UiHeartbeat {
    fn elapsed_ms(&self) -> u64 {
        self.started.elapsed().as_millis() as u64 + 1
    }

    fn start(ui: &AppWindow) -> Arc<Self> {
        let heartbeat = Arc::new(Self {
            started: Instant::now(),
            tick: AtomicU64::new(1),
            frame_started: AtomicU64::new(0),
        });
        let renderer = Arc::downgrade(&heartbeat);
        let notifier = ui.window().set_rendering_notifier(move |state, _api| {
            let Some(renderer) = renderer.upgrade() else {
                return;
            };
            match state {
                slint::RenderingState::BeforeRendering => {
                    renderer
                        .frame_started
                        .store(renderer.elapsed_ms(), Ordering::Relaxed);
                }
                slint::RenderingState::AfterRendering => {
                    let started = renderer.frame_started.swap(0, Ordering::Relaxed);
                    let elapsed = renderer.elapsed_ms().saturating_sub(started);
                    if started != 0 && elapsed >= 40 {
                        trace_ui(format_args!("Slow draw · {elapsed} ms"));
                    }
                }
                _ => {}
            }
        });
        trace_ui(format_args!(
            "Resize diagnostics · PID {} · render timing {}",
            std::process::id(),
            if notifier.is_ok() {
                "enabled"
            } else {
                "unavailable"
            }
        ));
        let monitor = Arc::downgrade(&heartbeat);
        std::thread::spawn(move || {
            let mut reported_tick = None;
            loop {
                std::thread::sleep(Duration::from_millis(250));
                let Some(monitor) = monitor.upgrade() else {
                    break;
                };
                let tick = monitor.tick.load(Ordering::Relaxed);
                let delay = monitor.elapsed_ms().saturating_sub(tick);
                if delay >= 750 && reported_tick != Some(tick) {
                    let drawing = monitor.frame_started.load(Ordering::Relaxed) != 0;
                    trace_ui(format_args!(
                        "UI timer stalled · {delay} ms · drawing: {drawing}"
                    ));
                    reported_tick = Some(tick);
                } else if delay < 750 && reported_tick.take().is_some() {
                    trace_ui("UI timer resumed");
                }
            }
        });
        heartbeat
    }
}

fn apply_pad(ui: &AppWindow, s: &crate::gamepad::PadState) {
    ui.set_pad_connected(s.connected);
    ui.set_pad_kind(gamepad::kind_text(s.kind).into());
    ui.set_lx(s.lx);
    ui.set_ly(s.ly);
    ui.set_rx(s.rx);
    ui.set_ry(s.ry);
    ui.set_lt(s.lt);
    ui.set_rt(s.rt);
    ui.set_pad_a(s.a);
    ui.set_pad_b(s.b);
    ui.set_pad_x(s.x);
    ui.set_pad_y(s.y);
    ui.set_pad_lb(s.lb);
    ui.set_pad_rb(s.rb);
    ui.set_pad_ls(s.ls);
    ui.set_pad_rs(s.rs);
    ui.set_pad_start(s.start);
    ui.set_pad_back(s.back);
    ui.set_pad_guide(s.guide);
    ui.set_pad_up(s.up);
    ui.set_pad_down(s.down);
    ui.set_pad_left(s.left);
    ui.set_pad_right(s.right);
    ui.set_pad_capture(s.capture);
    ui.set_pad_assistant(s.assistant);
    ui.set_pad_pressed(crate::gamepad::pressed_names(s).into());
    ui.set_raw_report(s.raw.clone().into());
}

#[derive(Default)]
struct PadFeed {
    selected: Option<String>,
    selection: u64,
    pad: PadState,
    device: Option<DeviceInfo>,
    available: Vec<DeviceInfo>,
    logs: VecDeque<String>,
    diagnostics: Diagnostics,
    revision: u64,
    report_rate: ReportRate,
}

#[derive(Clone, Default)]
struct ReportRate {
    last: Option<Instant>,
    window_started: Option<Instant>,
    samples: u32,
    hz: Option<u32>,
    intervals_us: VecDeque<u64>,
}

impl ReportRate {
    fn observe(&mut self, now: Instant) -> bool {
        let previous_rate = self.hz;
        if let Some(last) = self.last {
            let interval = now.duration_since(last).as_micros() as u64;
            if self.intervals_us.len() == 2048 {
                self.intervals_us.pop_front();
            }
            self.intervals_us.push_back(interval);
        }
        if self.window_started.is_none() {
            self.window_started = Some(now);
        }
        self.samples = self.samples.saturating_add(1);
        if now.duration_since(self.window_started.unwrap()) >= Duration::from_secs(1) {
            let elapsed = now
                .duration_since(self.window_started.unwrap())
                .as_secs_f32();
            self.hz = Some((self.samples as f32 / elapsed).round() as u32);
            self.samples = 0;
            self.window_started = Some(now);
        }
        self.last = Some(now);
        self.hz != previous_rate
    }

    fn median_interval_us(&self) -> Option<u64> {
        if self.intervals_us.len() < 30 {
            return None;
        }
        let mut sorted = self.intervals_us.iter().copied().collect::<Vec<_>>();
        sorted.sort_unstable();
        Some(sorted[(sorted.len() - 1) / 2])
    }

    /// Short line for the tester card, where the user actually looks.
    fn short_summary(&self) -> String {
        let (Some(hz), Some(median)) = (self.hz, self.median_interval_us()) else {
            return t("Latency estimate: measuring… move a stick");
        };
        // An input lands uniformly between reports, so it waits half an
        // interval on average before a report carries it to this app.
        tf(
            "Latency estimate ~{} ms · {} reports/s · interval {} ms",
            &[
                &format!("{:.1}", median as f64 / 2000.0),
                &hz,
                &format!("{:.1}", median as f64 / 1000.0),
            ],
        )
    }

    fn summary(&self) -> String {
        let Some(hz) = self.hz else {
            return t("Observed input rate: measuring…");
        };
        if self.intervals_us.is_empty() {
            return tf("Observed input rate: {} reports/s", &[&hz]);
        }
        let mut sorted = self.intervals_us.iter().copied().collect::<Vec<_>>();
        sorted.sort_unstable();
        let percentile =
            |percent: usize| sorted[((sorted.len() - 1) * percent / 100).min(sorted.len() - 1)];
        let median = percentile(50);
        let p95 = percentile(95);
        let p99 = percentile(99);
        let interpretation = if sorted.len() < 30 {
            t("Collecting samples")
        } else if p95.saturating_sub(median) <= median / 2 {
            t("Steady delivery")
        } else if p95 <= median.saturating_mul(2) {
            t("Some timing variation")
        } else {
            t("Large timing spikes")
        };
        tf(
            "Observed input benchmark · {} reports/s · {} samples · interval median {} ms · p95 {} ms · p99 {} ms · min/max {}/{} ms\n{}. Measures report arrival at this app. Host, transport, and controller scheduling all affect it, so compare the same controller and connection across runs",
            &[
                &hz,
                &sorted.len(),
                &format!("{:.2}", median as f64 / 1000.0),
                &format!("{:.2}", p95 as f64 / 1000.0),
                &format!("{:.2}", p99 as f64 / 1000.0),
                &format!("{:.2}", sorted[0] as f64 / 1000.0),
                &format!("{:.2}", sorted[sorted.len() - 1] as f64 / 1000.0),
                &interpretation,
            ],
        ) + "\n"
            + &tf(
                "Latency estimate: ~{} ms average wait for the next report (half the median interval); the physical button press itself is not visible to the app, so this is not a button-to-photon measurement",
                &[&format!("{:.2}", median as f64 / 2000.0)],
            )
    }

    fn reset(&mut self) {
        *self = Self::default();
    }
}

impl PadFeed {
    fn log(&mut self, text: String) {
        if self.logs.len() == 80 {
            self.logs.pop_front();
        }
        self.logs.push_back(text);
    }

    fn clear_input(&mut self) {
        self.pad = PadState::default();
        self.device = None;
        self.diagnostics.reset();
        self.report_rate.reset();
        self.revision = self.revision.wrapping_add(1);
    }
}

fn spawn_pad(feed: Arc<Mutex<PadFeed>>) {
    std::thread::spawn(move || {
        while Arc::strong_count(&feed) > 1 {
            let (selected, generation) = {
                let feed = feed.lock().unwrap();
                (feed.selected.clone(), feed.selection)
            };
            let devices = gamepad::list();
            let opened = if let Some(key) = &selected {
                gamepad::open_selected(key)
            } else {
                devices
                    .iter()
                    .find_map(|device| gamepad::open_selected(&device.key))
            };
            {
                let mut feed = feed.lock().unwrap();
                if feed.selection != generation {
                    continue;
                }
                feed.available = devices;
                if let Some(gamepad) = &opened {
                    feed.device = Some(gamepad.info.clone());
                    feed.log(format!("Input opened · {}", gamepad.desc));
                }
            }
            let Some(gamepad) = opened else {
                std::thread::sleep(gamepad::reopen_delay());
                continue;
            };
            let mut previous = PadState::default();
            let mut last_report = Instant::now();
            let mut last_enumeration = Instant::now();
            loop {
                if Arc::strong_count(&feed) == 1 || feed.lock().unwrap().selection != generation {
                    break;
                }
                if last_enumeration.elapsed() >= Duration::from_secs(3) {
                    let devices = gamepad::list();
                    feed.lock().unwrap().available = devices;
                    last_enumeration = Instant::now();
                }
                match gamepad.read_state() {
                    Ok(Some(state)) => {
                        last_report = Instant::now();
                        let mut feed = feed.lock().unwrap();
                        if feed.selection != generation {
                            break;
                        }
                        feed.diagnostics.observe(&state);
                        let rate_changed = feed.report_rate.observe(Instant::now());
                        if !state.same_inputs(&previous) {
                            for line in gamepad::changed_buttons(&previous, &state) {
                                feed.log(line);
                            }
                            if state.kind != previous.kind {
                                feed.log(format!("Input protocol · {}", state.kind));
                            }
                            previous = state.clone();
                            feed.pad = state;
                            feed.revision = feed.revision.wrapping_add(1);
                        } else if rate_changed {
                            feed.revision = feed.revision.wrapping_add(1);
                        }
                    }
                    Ok(None) => {
                        if last_report.elapsed() > Duration::from_secs(2) {
                            break;
                        }
                    }
                    Err(()) => break,
                }
            }
            let mut state = feed.lock().unwrap();
            if state.selection == generation {
                state.clear_input();
                state.log("Input disconnected".into());
            }
            drop(state);
            std::thread::sleep(gamepad::reopen_delay());
        }
    });
}

fn input_description(device: &DeviceInfo) -> String {
    let name = gamepad::name_text(device);
    device.transport.map_or_else(
        || name.clone(),
        |transport| tf("{} · {}", &[&name, &gamepad::transport_text(transport)]),
    )
}

fn publish_preview(
    ui: &AppWindow,
    pad: &PadState,
    diagnostics: &Diagnostics,
    tuning: &[u8; RECORD_LEN],
) {
    if !pad.connected {
        ui.set_preview_result(
            t("Connect a controller to see how the preview settings change its input").into(),
        );
        ui.set_preview_axes(ModelRc::default());
        ui.set_preview_extent(ModelRc::default());
        return;
    }
    let preview = tools_data::preview(pad, tuning);
    ui.set_preview_axes(ModelRc::new(VecModel::from(vec![
        preview.lx, preview.ly, preview.rx, preview.ry, preview.lt, preview.rt,
    ])));
    let mut result = tf(
        "Preview · {}\n{}",
        &[
            &gamepad::values_text(&preview),
            &gamepad::pressed_names(&preview),
        ],
    );
    if let Some(summary) = diagnostics.summary() {
        ui.set_preview_extent(ModelRc::new(VecModel::from(
            summary
                .min
                .into_iter()
                .chain(summary.max)
                .collect::<Vec<_>>(),
        )));
        result.push('\n');
        result.push_str(&tf(
            "{}\nCenter estimates include the sampled motion. Release sticks to check drift",
            &[&summary.text()],
        ));
    }
    ui.set_preview_result(result.into());
}

fn show_catalog_entry(ui: &AppWindow, entry: &CatalogEntry, index: i32) {
    let verification = match entry.verification {
        Verification::Verified => t("Catalog SHA-256 matches"),
        Verification::Missing => t("Image file unavailable"),
        Verification::Corrupt => t("Image does not match the packaged release"),
        Verification::Unknown => t("Image could not be verified"),
    };
    let location = entry
        .path
        .as_ref()
        .map(|path| path.display().to_string())
        .unwrap_or_else(|| format!("builds/firmware/{}", entry.filename));
    ui.set_tools_image_index(index);
    ui.set_tools_firmware_summary(verification.clone().into());
    ui.set_tools_firmware(
        tf(
            "{}\n{} · {} bytes\n{}\n{}",
            &[
                &tools_data::flavor_text(entry.flavor),
                &verification,
                &entry.size,
                &location,
                &entry.sha256,
            ],
        )
        .into(),
    );
}

#[cfg(test)]
#[path = "../tests/unit/gui.rs"]
mod report_rate_tests;

fn catalog_images(entries: &[CatalogEntry]) -> ModelRc<SharedString> {
    strings(entries.iter().map(|entry| {
        if entry.recommended {
            tf(
                "{} · Recommended",
                &[&tools_data::flavor_text(entry.flavor)],
            )
        } else {
            tools_data::flavor_text(entry.flavor)
        }
    }))
}

fn refresh_catalog(weak: slint::Weak<AppWindow>, catalog: Arc<Mutex<Vec<CatalogEntry>>>) {
    std::thread::spawn(move || {
        let found = tools_data::catalog();
        post(&weak, move |ui| {
            let selection = ui.get_tools_image_index().max(0) as usize;
            ui.set_tools_images(catalog_images(&found));
            if let Some(entry) = found.get(selection) {
                show_catalog_entry(&ui, entry, selection as i32);
            }
            *catalog.lock().unwrap() = found;
        });
    });
}

fn show_info(ui: &AppWindow, i: &crate::protocol::Info, s: &crate::protocol::Settings, how: &str) {
    ui.set_status_text(tf("Connected via {}", &[&gamepad::transport_text(how)]).into());
    ui.set_connected(true);
    let xbox_ble = s.xbox_ble && s.profile == 3;
    ui.set_info_text(
        tf(
            "FW {}.{} · NVM {} · profile {}/{}{}",
            &[
                &i.fw.0,
                &i.fw.1,
                &if i.nvm_loaded { t("ok") } else { t("empty") },
                &i.profile,
                &i.profile_count,
                &if xbox_ble { " · Xbox BLE" } else { "" },
            ],
        )
        .into(),
    );
    // Profile 3 + xbox_ble is the Xbox identity, shown on the Xbox row.
    ui.set_current_profile(if xbox_ble { 1 } else { s.profile as i32 });
}

pub fn run() -> Result<(), slint::PlatformError> {
    i18n::init();
    // A language picked in the app wins over the system locale, but an
    // explicit STADIA_LANG still overrides it.
    if std::env::var_os("STADIA_LANG").is_none() {
        if let Some(saved) = load_setting("language") {
            i18n::set_language(&saved);
        }
    }
    slint::BackendSelector::new()
        .backend_name("winit".into())
        .renderer_name("skia".into())
        .select()?;
    let ui = AppWindow::new()?;
    // Bundled @tr translations follow the same language as the Rust strings.
    let _ = slint::select_bundled_translation(i18n::language());
    ui.set_language_index(i18n::language_index());
    if !cfg!(windows) {
        // Consolas is Windows-only; fontconfig resolves the generic family.
        ui.global::<M3Type>().set_code_family("monospace".into());
    }
    let theme_modes = ["auto", "light", "dark"];
    let saved_mode = load_setting("theme")
        .and_then(|name| theme_modes.iter().position(|mode| *mode == name))
        .unwrap_or(0);
    ui.global::<M3Theme>().invoke_apply_mode(saved_mode as i32);
    ui.on_theme_toggled(move |mode| {
        if let Some(name) = theme_modes.get(mode as usize) {
            save_setting("theme", name);
        }
    });
    let log: Log = Arc::new(Mutex::new(Vec::new()));
    let log_path = start_file_logger();
    push_log(&ui, &log, "Renderer · Winit + Skia");
    let weak = ui.as_weak();
    let feed = Arc::new(Mutex::new(PadFeed::default()));
    let catalog = Arc::new(Mutex::new(Vec::new()));
    let selected_image: Arc<Mutex<Option<PathBuf>>> = Arc::new(Mutex::new(None));
    // Last checked .bin (valid or not), so its report and flash target can
    // be regenerated in the new language instead of keeping the old text.
    let checked_image: Arc<Mutex<Option<PathBuf>>> = Arc::new(Mutex::new(None));
    let preview = std::rc::Rc::new(std::cell::Cell::new(DEFAULT_RECORD));
    ui.set_profiles(strings(PROFILES.map(str::to_owned)));
    ui.set_profile_details(strings(profile_details()));
    // Set by the language selector; the input timer then republishes the
    // input sources, pad text, benchmark and preview in the new language.
    let language_dirty = Arc::new(AtomicBool::new(false));
    ui.set_preview_settings(tuning_model(Some(&DEFAULT_RECORD)));

    let request = device_tools::spawn(weak.clone(), log.clone());
    ui.on_language_chosen({
        let request = request.clone();
        let weak = weak.clone();
        let catalog = catalog.clone();
        let checked_image = checked_image.clone();
        let language_dirty = language_dirty.clone();
        move |index| {
            i18n::set_language(if index == 1 { "ru" } else { "en" });
            save_setting("language", i18n::language());
            let _ = slint::select_bundled_translation(i18n::language());
            if let Some(ui) = weak.upgrade() {
                ui.set_language_index(i18n::language_index());
                ui.set_profiles(strings(PROFILES.map(str::to_owned)));
                ui.set_profile_details(strings(profile_details()));
                let entries = catalog.lock().unwrap().clone();
                if !entries.is_empty() {
                    let selection = ui.get_tools_image_index().max(0) as usize;
                    ui.set_tools_images(catalog_images(&entries));
                    if let Some(entry) = entries.get(selection) {
                        show_catalog_entry(&ui, entry, selection as i32);
                    }
                }
            }
            if let Some(path) = checked_image.lock().unwrap().clone() {
                let weak = weak.clone();
                let checked_image = checked_image.clone();
                std::thread::spawn(move || {
                    let (report, target) = match tools_data::validate_flash_image(&path) {
                        Ok(image) => (image.report(), image.target()),
                        Err(err) => {
                            let name = path.file_name().unwrap_or_default().to_string_lossy();
                            (tf("{}\nNot installable: {}", &[&name, &err]), String::new())
                        }
                    };
                    // Skip if another file was checked in the meantime.
                    if checked_image.lock().unwrap().as_ref() == Some(&path) {
                        post(&weak, move |ui| {
                            ui.set_file_report(report.into());
                            ui.set_flash_target(target.into());
                        });
                    }
                });
            }
            language_dirty.store(true, Ordering::Relaxed);
            let _ = request.send(Request::LanguageChanged);
        }
    });
    ui.on_connect_clicked({
        let request = request.clone();
        move || {
            let _ = request.send(Request::ConnectUsb);
        }
    });
    ui.on_ble_connect_clicked({
        let request = request.clone();
        let weak = weak.clone();
        move || {
            if let Some(ui) = weak.upgrade() {
                ui.set_ble_busy(true);
            }
            let _ = request.send(Request::ConnectBle);
        }
    });
    ui.on_profile_chosen({
        let request = request.clone();
        move |profile| {
            if (0..PROFILES.len() as i32).contains(&profile) {
                let _ = request.send(Request::Profile(profile as u8));
            }
        }
    });
    ui.on_save_clicked({
        let request = request.clone();
        move || {
            let _ = request.send(Request::Save);
        }
    });
    ui.on_reset_clicked({
        let request = request.clone();
        move || {
            let _ = request.send(Request::Reset);
        }
    });
    ui.on_sdp_clicked({
        let request = request.clone();
        move || {
            let _ = request.send(Request::UpdateMode);
        }
    });
    ui.on_unlock_acknowledged_changed({
        let request = request.clone();
        move |acknowledged| {
            let _ = request.send(Request::FuseAcknowledged(acknowledged));
        }
    });
    ui.on_unlock_check_result({
        let request = request.clone();
        move || {
            let _ = request.send(Request::FuseCheckResult);
        }
    });
    ui.on_tools_config_chosen({
        let request = request.clone();
        move |target| {
            if target >= 0 {
                let _ = request.send(Request::SelectTarget(target));
            }
        }
    });
    ui.on_tools_refresh({
        let request = request.clone();
        let weak = weak.clone();
        let catalog = catalog.clone();
        move || {
            let _ = request.send(Request::Refresh);
            refresh_catalog(weak.clone(), catalog.clone());
        }
    });
    ui.on_tools_host_log({
        let request = request.clone();
        move || {
            let _ = request.send(Request::HostLog);
        }
    });
    ui.on_tools_clear_host_log({
        let request = request.clone();
        move || {
            let _ = request.send(Request::ClearHostLog);
        }
    });
    ui.on_tools_change_setting({
        let request = request.clone();
        move |key, value| {
            if (0..RECORD_LEN as i32).contains(&key) && (0..=u8::MAX.into()).contains(&value) {
                let _ = request.send(Request::Tune(key as u8, value as u8));
            }
        }
    });
    ui.on_tools_undo_settings({
        let request = request.clone();
        move || {
            let _ = request.send(Request::RevertTuning);
        }
    });
    ui.on_tools_default_settings({
        let request = request.clone();
        move || {
            let _ = request.send(Request::DefaultTuning);
        }
    });
    ui.on_tools_calibrate({
        let request = request.clone();
        move || {
            let _ = request.send(Request::Calibrate);
        }
    });
    ui.on_tools_range_calibration({
        let request = request.clone();
        move |step| {
            if (1..=4).contains(&step) {
                let _ = request.send(Request::RangeCalibration(step as u8));
            }
        }
    });
    ui.on_tools_copy_to_profile({
        let request = request.clone();
        move |profile| {
            if (0..PROFILES.len() as i32).contains(&profile) {
                let _ = request.send(Request::CopyToProfile(profile as u8));
            }
        }
    });
    ui.on_tools_set_option({
        let request = request.clone();
        move |bit, on| {
            if let Ok(bit) = u8::try_from(bit) {
                let _ = request.send(Request::SetOption(bit, on));
            }
        }
    });
    ui.on_tools_macro_select({
        let request = request.clone();
        move |slot| {
            if let Ok(slot) = u8::try_from(slot) {
                let _ = request.send(Request::MacroSelect(slot));
            }
        }
    });
    ui.on_tools_macro_set_enabled({
        let request = request.clone();
        move |on| {
            let _ = request.send(Request::MacroSetEnabled(on));
        }
    });
    ui.on_tools_macro_set_trigger({
        let request = request.clone();
        move |mask| {
            let _ = request.send(Request::MacroSetTrigger(mask as u32));
        }
    });
    ui.on_tools_macro_add_step({
        let request = request.clone();
        move |buttons, lx, ly, rx, ry, lt, rt, duration| {
            let step = crate::protocol::MacroStep {
                buttons: buttons as u32,
                lx: lx.clamp(-100, 100) as i8,
                ly: ly.clamp(-100, 100) as i8,
                rx: rx.clamp(-100, 100) as i8,
                ry: ry.clamp(-100, 100) as i8,
                lt: lt.clamp(0, 100) as u8,
                rt: rt.clamp(0, 100) as u8,
                duration_ms: (duration.clamp(10, 2550) / 10 * 10) as u16,
            };
            let _ = request.send(Request::MacroAddStep(step));
        }
    });
    ui.on_tools_macro_remove_step({
        let request = request.clone();
        move |index| {
            if let Ok(index) = usize::try_from(index) {
                let _ = request.send(Request::MacroRemoveStep(index));
            }
        }
    });
    ui.on_tools_macro_clear_steps({
        let request = request.clone();
        move || {
            let _ = request.send(Request::MacroClearSteps);
        }
    });
    ui.on_tools_macro_save({
        let request = request.clone();
        move || {
            let _ = request.send(Request::MacroSave);
        }
    });
    ui.on_tools_reset_buttons({
        let request = request.clone();
        move || {
            for i in 0..17u8 {
                let _ = request.send(Request::Tune(8 + i, i));
            }
        }
    });
    ui.on_tools_export_record(|values| {
        let mut record = DEFAULT_RECORD;
        let values: Vec<u8> = values.iter().filter_map(|v| u8::try_from(v).ok()).collect();
        if values.len() == TUNING_LEN {
            record = crate::protocol::extend_record(&values.as_slice().try_into().unwrap());
        } else if values.len() == LEGACY_RECORD_LEN {
            record = extend_record_v1(&values.as_slice().try_into().unwrap());
        } else if let Ok(full) = <[u8; RECORD_LEN]>::try_from(values.as_slice()) {
            record = full;
        }
        export_record(&record).into()
    });
    ui.on_tools_import_record({
        let request = request.clone();
        move |text| match import_record(text.as_str()) {
            Some(record) => {
                let _ = request.send(Request::ApplyRecord(record));
                true
            }
            None => false,
        }
    });
    ui.on_tools_rumble({
        let request = request.clone();
        move |motor| {
            if (0..=1).contains(&motor) {
                let _ = request.send(Request::Rumble(motor as u8));
            }
        }
    });

    ui.on_preview_change_setting({
        let weak = weak.clone();
        let preview = preview.clone();
        let feed = feed.clone();
        move |key, value| {
            let Some(ui) = weak.upgrade() else { return };
            let mut tuning = preview.get();
            if let (Some(slot), Ok(value)) = (tuning.get_mut(key as usize), u8::try_from(value)) {
                *slot = value;
                if record_valid(&tuning) {
                    preview.set(tuning);
                }
            }
            ui.set_preview_settings(tuning_model(Some(&preview.get()[..])));
            let (pad, diagnostics) = {
                let state = feed.lock().unwrap();
                (state.pad.clone(), state.diagnostics.clone())
            };
            publish_preview(&ui, &pad, &diagnostics, &preview.get());
        }
    });
    ui.on_preview_reset({
        let weak = weak.clone();
        let preview = preview.clone();
        let feed = feed.clone();
        move || {
            let Some(ui) = weak.upgrade() else { return };
            preview.set(DEFAULT_RECORD);
            let pad = {
                let mut state = feed.lock().unwrap();
                state.diagnostics.reset();
                state.pad.clone()
            };
            ui.set_preview_settings(tuning_model(Some(&DEFAULT_RECORD)));
            ui.set_preview_extent(ModelRc::default());
            publish_preview(&ui, &pad, &Diagnostics::default(), &DEFAULT_RECORD);
        }
    });
    ui.on_tools_input_chosen({
        let weak = weak.clone();
        let feed = feed.clone();
        move |index| {
            let Some(ui) = weak.upgrade() else { return };
            let mut feed = feed.lock().unwrap();
            let selected = if index == 0 {
                None
            } else {
                let Some(device) = feed.available.get((index - 1) as usize) else {
                    return;
                };
                Some(device.key.clone())
            };
            if selected != feed.selected {
                feed.selected = selected;
                feed.selection = feed.selection.wrapping_add(1);
                feed.clear_input();
                drop(feed);
                ui.set_tools_input_index(index);
            }
        }
    });
    ui.on_check_file({
        let weak = weak.clone();
        let selected_image = selected_image.clone();
        let checked_image = checked_image.clone();
        move || {
            let Some(ui) = weak.upgrade() else { return };
            if ui.get_checking_file() || ui.get_flash_busy() {
                return;
            }
            let filter_name = t("Firmware");
            let Some(path) = rfd::FileDialog::new()
                .add_filter(&filter_name, &["bin"])
                .pick_file()
            else {
                return;
            };
            ui.set_checking_file(true);
            *selected_image.lock().unwrap() = None;
            post(&weak, |ui| {
                ui.set_image_ready(false);
                ui.set_image_official(false);
                ui.set_flash_target("".into());
                ui.set_flash_status("".into());
            });
            let weak = weak.clone();
            let selected_image = selected_image.clone();
            let checked_image = checked_image.clone();
            std::thread::spawn(move || {
                *checked_image.lock().unwrap() = Some(path.clone());
                let (report, valid, target, official) =
                    match tools_data::validate_flash_image(&path) {
                        Ok(image) => (image.report(), true, image.target(), image.official),
                        Err(err) => {
                            let name = path.file_name().unwrap_or_default().to_string_lossy();
                            (
                                tf("{}\nNot installable: {}", &[&name, &err]),
                                false,
                                String::new(),
                                false,
                            )
                        }
                    };
                if valid {
                    *selected_image.lock().unwrap() = Some(path);
                }
                post(&weak, move |ui| {
                    ui.set_file_report(report.into());
                    ui.set_image_ready(valid);
                    ui.set_image_official(official);
                    ui.set_flash_target(target.into());
                    ui.set_checking_file(false);
                });
            });
        }
    });
    ui.on_flash_now({
        let weak = weak.clone();
        let selected_image = selected_image.clone();
        let request = request.clone();
        move || {
            let Some(ui) = weak.upgrade() else { return };
            if ui.get_flash_busy() || !ui.get_image_ready() {
                return;
            }
            let Some(path) = selected_image.lock().unwrap().clone() else {
                return;
            };
            ui.set_flash_busy(true);
            ui.set_flash_status(t("Starting firmware install…").into());
            let _ = request.send(Request::Flash(path));
        }
    });
    ui.on_tools_image_chosen({
        let weak = weak.clone();
        let catalog = catalog.clone();
        move |index| {
            if let Some(ui) = weak.upgrade() {
                let entry = catalog.lock().unwrap().get(index as usize).cloned();
                if let Some(entry) = entry {
                    show_catalog_entry(&ui, &entry, index);
                }
            }
        }
    });

    ui.on_clear_log_clicked({
        let weak = ui.as_weak();
        let log = log.clone();
        move || {
            let Some(ui) = weak.upgrade() else { return };
            log.lock().unwrap().clear();
            ui.set_log_text("".into());
            ui.set_log_lines(ModelRc::new(VecModel::from(Vec::<SharedString>::new())));
        }
    });

    push_log(&ui, &log, "Ready · USB settings / BLE scan");
    if let Some(path) = &log_path {
        push_log(&ui, &log, format!("Diagnostic log · {}", path.display()));
    }
    let _ = request.send(Request::ConnectUsb);
    refresh_catalog(weak.clone(), catalog);
    spawn_pad(feed.clone());
    let input_timer = slint::Timer::default();
    let heartbeat = UiHeartbeat::start(&ui);
    let mut last_revision = None;
    let mut last_devices: Option<Vec<DeviceInfo>> = None;
    let mut last_selected = None;
    let initial_size = ui.window().size();
    let mut last_window_size = (initial_size.width, initial_size.height);
    let mut resize_started = None;
    let mut last_resize_event = Instant::now();
    let mut resize_events = 0u32;
    let mut last_ui_tick = Instant::now();
    let mut maximum_ui_tick_ms = 0u128;
    let language_dirty = language_dirty.clone();
    input_timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(33),
        move || {
            let Some(ui) = weak.upgrade() else { return };
            heartbeat
                .tick
                .store(heartbeat.elapsed_ms(), Ordering::Relaxed);
            let now = Instant::now();
            let tick_gap = now.duration_since(last_ui_tick).as_millis();
            if resize_started.is_some() {
                maximum_ui_tick_ms = maximum_ui_tick_ms.max(tick_gap);
            }
            last_ui_tick = now;
            let size = ui.window().size();
            let window_size = (size.width, size.height);
            if window_size != last_window_size {
                if resize_started.is_none() {
                    resize_started = Some(now);
                    resize_events = 0;
                    maximum_ui_tick_ms = tick_gap;
                }
                resize_events = resize_events.saturating_add(1);
                last_window_size = window_size;
                last_resize_event = now;
            } else if let Some(started) = resize_started {
                if now.duration_since(last_resize_event) >= Duration::from_millis(500) {
                    let elapsed = now.duration_since(started).as_millis();
                    let message = format!(
                        "Resize settled · {}x{} · {} ms · {} size changes · max UI tick {} ms",
                        window_size.0, window_size.1, elapsed, resize_events, maximum_ui_tick_ms
                    );
                    push_log(&ui, &log, message);
                    resize_started = None;
                }
            }
            if resize_started.is_some() {
                return;
            }
            if language_dirty.swap(false, Ordering::Relaxed) {
                last_revision = None;
                last_devices = None;
            }
            let (sources, input, messages) = {
                let Ok(mut state) = feed.try_lock() else {
                    return;
                };
                let sources = (last_devices.as_ref() != Some(&state.available)
                    || state.selected != last_selected)
                    .then(|| (state.available.clone(), state.selected.clone()));
                let input = (last_revision != Some(state.revision)).then(|| {
                    last_revision = Some(state.revision);
                    (
                        state.device.clone(),
                        state.pad.clone(),
                        state.report_rate.clone(),
                        state.diagnostics.clone(),
                    )
                });
                (sources, input, std::mem::take(&mut state.logs))
            };
            if let Some((devices, selected)) = sources {
                let active = match &selected {
                    Some(key) => devices
                        .iter()
                        .position(|device| &device.key == key)
                        .map_or(devices.len() + 1, |index| index + 1),
                    None => 0,
                };
                let mut choices = vec![t("Automatic gamepad")];
                choices.extend(devices.iter().map(input_description));
                if active == choices.len() {
                    choices.push(t("Selected gamepad unavailable"));
                }
                ui.set_tools_input_sources(strings(choices));
                ui.set_tools_input_index(active as i32);
                last_devices = Some(devices);
                last_selected = selected;
            }
            if let Some((device, pad, rate, diagnostics)) = input {
                let description = device
                    .as_ref()
                    .map(input_description)
                    .unwrap_or_else(|| t("Waiting for a controller"));
                ui.set_tools_input_details(description.into());
                apply_pad(&ui, &pad);
                ui.set_pad_values(
                    format!("{}\n{}", gamepad::values_text(&pad), rate.summary()).into(),
                );
                ui.set_pad_latency(if pad.connected {
                    rate.short_summary().into()
                } else {
                    "".into()
                });
                publish_preview(&ui, &pad, &diagnostics, &preview.get());
            }
            for message in messages {
                push_log(&ui, &log, message);
            }
        },
    );
    ui.run()
}
