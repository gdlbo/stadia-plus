use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use slint::winit_030::{winit::event::WindowEvent, EventResult, WinitWindowAccessor};
use slint::{Model, ModelRc, SharedString, VecModel};

use crate::flasher::{FlashloaderFiles, FlashloaderSlot};
use crate::gamepad::{self, DeviceInfo};
use crate::i18n::{self, t, tf};
use crate::protocol::{
    export_record, import_record, profile_details, record_valid, DEFAULT_RECORD, PROFILES,
    RECORD_LEN, TUNING_LEN,
};
use crate::tools_data::{self, Diagnostics};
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

fn sync_flashloader_ui(ui: &AppWindow, files: &FlashloaderFiles) {
    let flags = files.loaded_flags();
    ui.set_flashloader_loaded(ModelRc::new(VecModel::from(flags.to_vec())));
    ui.set_flashloader_ready(files.is_complete());
}

fn accept_flashloader_paths(
    weak: &slint::Weak<AppWindow>,
    flashloader_files: &Arc<Mutex<FlashloaderFiles>>,
    log: &Log,
    paths: Vec<PathBuf>,
    force_slot: Option<FlashloaderSlot>,
) {
    let mut rejected = Vec::new();
    let mut accepted = Vec::new();
    for path in paths {
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let bytes = match std::fs::read(&path) {
            Ok(data) => data,
            Err(err) => {
                rejected.push(tf("{}: {}", &[&name, &err]));
                continue;
            }
        };
        match flashloader_files
            .lock()
            .unwrap()
            .accept(&name, bytes, force_slot)
        {
            Ok(slot) => accepted.push(format!("{name} ({})", slot.expected_size())),
            Err(err) => rejected.push(err),
        }
    }
    let snapshot = flashloader_files.lock().unwrap().clone();
    let log = log.clone();
    post(weak, move |ui| {
        sync_flashloader_ui(&ui, &snapshot);
        for item in accepted {
            push_log(&ui, &log, format!("Flashloader file loaded: {item}"));
        }
        if let Some(first_err) = rejected.first().cloned() {
            for err in &rejected {
                push_log(&ui, &log, err.clone());
            }
            ui.invoke_show_notice(first_err.into());
        }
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
    ui.set_app_version(format!("{} ({})", env!("CARGO_PKG_VERSION"), env!("STADIA_COMMIT")).into());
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
    let live_pad_open = load_setting("live_pad").as_deref() != Some("0");
    ui.set_live_pad_open(live_pad_open);
    ui.on_live_pad_toggled(move |open| {
        save_setting("live_pad", if open { "1" } else { "0" });
    });
    let log: Log = Arc::new(Mutex::new(Vec::new()));
    let log_path = start_file_logger();
    push_log(&ui, &log, "Renderer · Winit + Skia");
    let weak = ui.as_weak();
    let feed = Arc::new(Mutex::new(PadFeed::default()));
    let flashloader_files = Arc::new(Mutex::new(FlashloaderFiles::default()));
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
    ui.on_open_url(|url| {
        #[cfg(target_os = "windows")]
        let _ = std::process::Command::new("cmd")
            .args(["/C", "start", "", url.as_str()])
            .spawn();
        #[cfg(not(target_os = "windows"))]
        let _ = std::process::Command::new("xdg-open").arg(url.as_str()).spawn();
    });
    ui.on_language_chosen({
        let request = request.clone();
        let weak = weak.clone();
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
    ui.on_refresh_firmware_mode({
        let request = request.clone();
        move || {
            let _ = request.send(Request::RefreshFirmwareMode);
        }
    });
    ui.on_restart_normally({
        let weak = weak.clone();
        let request = request.clone();
        move || {
            let Some(ui) = weak.upgrade() else { return };
            if !ui.get_flash_busy() && request.send(Request::RestartNormally).is_ok() {
                ui.set_flash_progress(0.0);
                ui.set_mode_action_busy(true);
                ui.set_flash_busy(true);
            }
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
        move || {
            let _ = request.send(Request::Refresh);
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
    let select_image = {
        let weak = weak.clone();
        let selected_image = selected_image.clone();
        let checked_image = checked_image.clone();
        move |path: PathBuf| {
            let Some(ui) = weak.upgrade() else { return };
            if ui.get_checking_file() || ui.get_flash_busy() {
                return;
            }
            let name = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            ui.set_checking_file(true);
            *selected_image.lock().unwrap() = None;
            ui.set_file_name(name.into());
            ui.set_file_report("".into());
            ui.set_image_ready(false);
            ui.set_image_official(false);
            ui.set_flash_target("".into());
            ui.set_flash_status("".into());
            ui.set_flash_progress(0.0);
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
    };
    ui.on_clear_file({
        let weak = weak.clone();
        let selected_image = selected_image.clone();
        let checked_image = checked_image.clone();
        move || {
            let Some(ui) = weak.upgrade() else { return };
            if ui.get_checking_file() || ui.get_flash_busy() {
                return;
            }
            *selected_image.lock().unwrap() = None;
            *checked_image.lock().unwrap() = None;
            ui.set_file_name("".into());
            ui.set_file_report("".into());
            ui.set_image_ready(false);
            ui.set_image_official(false);
            ui.set_flash_target("".into());
            ui.set_flash_status("".into());
            ui.set_flash_progress(0.0);
        }
    });
    ui.on_check_file({
        let weak = weak.clone();
        let select_image = select_image.clone();
        move || {
            let Some(ui) = weak.upgrade() else { return };
            if ui.get_checking_file() || ui.get_flash_busy() {
                return;
            }
            if let Some(path) = rfd::FileDialog::new()
                .add_filter(t("Firmware"), &["bin"])
                .pick_file()
            {
                select_image(path);
            }
        }
    });
    ui.window().on_winit_window_event({
        let weak = weak.clone();
        let files = flashloader_files.clone();
        let log = log.clone();
        let paths = Rc::new(RefCell::new(Vec::new()));
        let timer = slint::Timer::default();
        move |_, event| {
            let WindowEvent::DroppedFile(path) = event else {
                return EventResult::Propagate;
            };
            let Some(ui) = weak.upgrade() else {
                return EventResult::Propagate;
            };
            if !ui.get_firmware_view_open() || ui.get_flash_busy() || ui.get_checking_file() {
                return EventResult::Propagate;
            }
            paths.borrow_mut().push(path.clone());
            let paths = paths.clone();
            let weak = weak.clone();
            let files = files.clone();
            let log = log.clone();
            let select_image = select_image.clone();
            // Winit emits one event per file in a multi-file drop.
            timer.start(
                slint::TimerMode::SingleShot,
                Duration::from_millis(80),
                move || {
                    let paths = std::mem::take(&mut *paths.borrow_mut());
                    let Some(ui) = weak.upgrade() else { return };
                    if !ui.get_firmware_view_open() || ui.get_flash_busy() || ui.get_checking_file()
                    {
                        return;
                    }
                    ui.invoke_close_flash_confirmation();
                    let (loaders, other): (Vec<_>, Vec<_>) = paths.into_iter().partition(|path| {
                        path.file_name()
                            .and_then(|name| name.to_str())
                            .and_then(FlashloaderSlot::from_filename)
                            .is_some()
                    });
                    if !loaders.is_empty() {
                        accept_flashloader_paths(&weak, &files, &log, loaders, None);
                    }
                    let mut images = Vec::new();
                    for path in other {
                        if path
                            .extension()
                            .is_some_and(|ext| ext.eq_ignore_ascii_case("bin"))
                        {
                            images.push(path);
                        } else {
                            let name = path.file_name().unwrap_or_default().to_string_lossy();
                            ui.invoke_show_notice(tf("Ignored unknown file: {}", &[&name]).into());
                        }
                    }
                    match images.len() {
                        0 => {}
                        1 => select_image(images.pop().unwrap()),
                        _ => ui.invoke_show_notice(t("Drop one firmware image at a time").into()),
                    }
                },
            );
            EventResult::PreventDefault
        }
    });
    ui.on_pick_flashloader_files({
        let weak = weak.clone();
        let flashloader_files = flashloader_files.clone();
        let log = log.clone();
        move || {
            let Some(ui) = weak.upgrade() else { return };
            if ui.get_flash_busy() {
                return;
            }
            let filter_name = t("Flashloader");
            let Some(paths) = rfd::FileDialog::new()
                .add_filter(&filter_name, &["bin"])
                .pick_files()
            else {
                return;
            };
            accept_flashloader_paths(&weak, &flashloader_files, &log, paths, None);
        }
    });
    ui.on_pick_flashloader_slot({
        let weak = weak.clone();
        let flashloader_files = flashloader_files.clone();
        let log = log.clone();
        move |slot_index| {
            let Some(ui) = weak.upgrade() else { return };
            if ui.get_flash_busy() {
                return;
            }
            let Some(slot) = FlashloaderSlot::from_index(slot_index.max(0) as usize) else {
                return;
            };
            let filter_name = t("Flashloader");
            let Some(path) = rfd::FileDialog::new()
                .add_filter(&filter_name, &["bin"])
                .pick_file()
            else {
                return;
            };
            accept_flashloader_paths(&weak, &flashloader_files, &log, vec![path], Some(slot));
        }
    });
    ui.on_flash_now({
        let weak = weak.clone();
        let selected_image = selected_image.clone();
        let flashloader_files = flashloader_files.clone();
        let request = request.clone();
        move || {
            let Some(ui) = weak.upgrade() else { return };
            if ui.get_flash_busy() || !ui.get_image_ready() {
                return;
            }
            let Some(path) = selected_image.lock().unwrap().clone() else {
                return;
            };
            let files = flashloader_files.lock().unwrap().clone();
            if !files.is_complete() {
                ui.invoke_show_notice(t("Choose all 3 flashloader files first").into());
                return;
            }
            ui.set_flash_busy(true);
            ui.set_flash_progress(0.0);
            ui.set_flash_status(t("Starting firmware install…").into());
            let _ = request.send(Request::Flash { image: path, files });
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
