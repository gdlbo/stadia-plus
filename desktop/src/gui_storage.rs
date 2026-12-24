use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, SyncSender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
#[cfg(not(windows))]
use std::time::{SystemTime, UNIX_EPOCH};

use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};

use super::AppWindow;

pub(super) type Log = Arc<Mutex<Vec<SharedString>>>;
static FILE_LOG: OnceLock<SyncSender<String>> = OnceLock::new();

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

pub(super) fn push_log(ui: &AppWindow, log: &Log, text: impl Into<SharedString>) {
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

pub(super) fn filter_log(
    lines: ModelRc<SharedString>,
    query: SharedString,
) -> ModelRc<SharedString> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return lines;
    }

    ModelRc::new(VecModel::from(
        lines
            .iter()
            .filter(|line| line.to_lowercase().contains(&query))
            .collect::<Vec<_>>(),
    ))
}

#[cfg(test)]
#[test]
fn log_filter_matches_case_insensitively_without_reordering() {
    let source = ModelRc::new(VecModel::from(vec![
        SharedString::from("[12:00] BLE ready"),
        SharedString::from("[11:59] Settings saved"),
        SharedString::from("[11:58] Ble scanning"),
    ]));
    let filtered = filter_log(source.clone(), " bLe ".into());
    assert_eq!(
        filtered.iter().collect::<Vec<_>>(),
        vec![
            SharedString::from("[12:00] BLE ready"),
            SharedString::from("[11:58] Ble scanning"),
        ]
    );
    assert_eq!(filter_log(source.clone(), "none".into()).row_count(), 0);
    assert_eq!(filter_log(source, " ".into()).row_count(), 3);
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

pub(super) fn load_setting(key: &str) -> Option<String> {
    let text = std::fs::read_to_string(settings_path()).ok()?;
    text.lines().find_map(|line| {
        let (k, v) = line.split_once('=')?;
        (k.trim() == key).then(|| v.trim().to_owned())
    })
}

pub(super) fn save_setting(key: &str, value: &str) {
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

pub(super) fn start_file_logger() -> Option<PathBuf> {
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

pub(super) struct UiHeartbeat {
    started: Instant,
    pub(super) tick: AtomicU64,
    frame_started: AtomicU64,
}

impl UiHeartbeat {
    pub(super) fn elapsed_ms(&self) -> u64 {
        self.started.elapsed().as_millis() as u64 + 1
    }

    pub(super) fn start(ui: &AppWindow) -> Arc<Self> {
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
