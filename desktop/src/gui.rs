use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use slint::{Model, ModelRc, SharedString, VecModel};

use crate::gamepad::{self, DeviceInfo};
use crate::i18n::{self, t, tf};
use crate::protocol::{
    export_record, import_record, profile_details, record_valid, DEFAULT_RECORD, PROFILES,
    RECORD_LEN, TUNING_LEN,
};
use crate::tools_data::{self, CatalogEntry, Diagnostics, Verification};
use device_tools::Request;
use gui_pad::{apply_pad, input_description, publish_preview, spawn_pad, PadFeed};
use gui_storage::{load_setting, push_log, save_setting, start_file_logger, Log, UiHeartbeat};

#[path = "device_tools/mod.rs"]
mod device_tools;
#[path = "gui_pad.rs"]
mod gui_pad;
#[path = "gui_storage.rs"]
mod gui_storage;

slint::include_modules!();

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
    ui.on_filter_log(gui_storage::filter_log);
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
            i18n::set_language(i18n::language_for_index(index));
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
    ui.on_unlock_burn({
        let request = request.clone();
        move || {
            let _ = request.send(Request::FuseBurn);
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
