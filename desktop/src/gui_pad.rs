use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use slint::{ModelRc, VecModel};

use crate::gamepad::{self, DeviceInfo, PadState};
use crate::i18n::{t, tf};
use crate::protocol::RECORD_LEN;
use crate::tools_data::{self, Diagnostics};

use super::AppWindow;

pub(super) fn apply_pad(ui: &AppWindow, s: &PadState) {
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
    ui.set_pad_pressed(gamepad::pressed_names(s).into());
    ui.set_raw_report(s.raw.clone().into());
}

#[derive(Default)]
pub(super) struct PadFeed {
    pub(super) selected: Option<String>,
    pub(super) selection: u64,
    pub(super) pad: PadState,
    pub(super) device: Option<DeviceInfo>,
    pub(super) available: Vec<DeviceInfo>,
    pub(super) logs: VecDeque<String>,
    pub(super) diagnostics: Diagnostics,
    pub(super) revision: u64,
    pub(super) report_rate: ReportRate,
}

#[derive(Clone, Default)]
pub(super) struct ReportRate {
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

    pub(super) fn short_summary(&self) -> String {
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

    pub(super) fn summary(&self) -> String {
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

    pub(super) fn clear_input(&mut self) {
        self.pad = PadState::default();
        self.device = None;
        self.diagnostics.reset();
        self.report_rate.reset();
        self.revision = self.revision.wrapping_add(1);
    }
}

pub(super) fn spawn_pad(feed: Arc<Mutex<PadFeed>>) {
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

pub(super) fn input_description(device: &DeviceInfo) -> String {
    let name = gamepad::name_text(device);
    device.transport.map_or_else(
        || name.clone(),
        |transport| tf("{} · {}", &[&name, &gamepad::transport_text(transport)]),
    )
}

pub(super) fn publish_preview(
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

#[cfg(test)]
#[path = "../tests/unit/gui.rs"]
mod report_rate_tests;
