use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use btleplug::api::{Central, Manager as _, Peripheral as _, ScanFilter, WriteType};
use btleplug::platform::Manager;
use futures::executor::block_on;
use futures::StreamExt;
use jni::objects::{Global, JByteArray, JClass, JIntArray, JString, JValue};
use jni::{jni_sig, jni_str, EnvUnowned};
use slint::{ModelRc, SharedString, VecModel};
use stadia_core::protocol::{
    extend_record, format_host_log, frame, parse_record, Response as Rsp, CAP_CALIBRATION,
    CAP_HOST_LOG, CAP_PROFILE_TUNING, CAP_RUMBLE, CAP_TELEMETRY, CAP_TUNING, OP_CALIBRATE, OP_GET,
    OP_GET_PROFILE_RECORD, OP_GET_PROFILE_TUNING, OP_GET_TUNING, OP_HOST_LOG, OP_INFO,
    OP_NVM_DIAGNOSTICS, OP_RESET, OP_SAVE, OP_SDP, OP_SET_PROFILE, OP_SET_PROFILE_TUNING,
    OP_SET_TUNING, OP_TELEMETRY, OP_TEST_RUMBLE, PROFILES, RECORD_LEN, REPORT_SIZE, TUNING_LEN,
};
use uuid::Uuid;

mod activity_log;
mod host_log;
mod i18n;
use activity_log::Log;
use host_log::{clear_host_log, read_host_log};
use i18n::{t, tf};

slint::include_modules!();

/// libc++ 19 internal referenced by Skia's prebuilt static libraries. NDK r27
/// does not export it yet (`std::__ndk1::__hash_memory`). Hash values are not
/// persisted anywhere, so a stable 64-bit mix is sufficient; containers still
/// handle collisions.
#[no_mangle]
#[allow(non_snake_case)]
pub unsafe extern "C" fn _ZNSt6__ndk113__hash_memoryEPKvm(p: *const u8, n: usize) -> usize {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for i in 0..n {
        h ^= *p.add(i) as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h ^= h >> 33;
    h = h.wrapping_mul(0xff51_afd7_ed55_8ccd);
    h ^= h >> 33;
    h as usize
}

static PAD_CONNECTED: AtomicBool = AtomicBool::new(false);
static PAD_AXES: [AtomicU32; 6] = [
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
];
static PAD_BUTTONS: AtomicU64 = AtomicU64::new(0);
/// Median report interval, data age and latency estimate in ms (f32 bits,
/// negative while measuring), computed in Kotlin from event times.
static PAD_LATENCY: [AtomicU32; 3] = [AtomicU32::new(0), AtomicU32::new(0), AtomicU32::new(0)];

const SERVICE_UUID: Uuid = Uuid::from_u128(0x0000ff10_0000_1000_8000_00805f9b34fb);
const RX_UUID: Uuid = Uuid::from_u128(0x0000ff11_0000_1000_8000_00805f9b34fb);
const TX_UUID: Uuid = Uuid::from_u128(0x0000ff12_0000_1000_8000_00805f9b34fb);

fn parse(buf: &[u8]) -> Option<Rsp> {
    stadia_core::protocol::parse(buf).ok()
}

struct Ble {
    peripheral: btleplug::platform::Peripheral,
    rx: btleplug::api::Characteristic,
    notes: Receiver<Vec<u8>>,
}

static NATIVE_BRIDGE_CLASS: OnceLock<Global<JClass<'static>>> = OnceLock::new();
/// Weak handle to the live Slint window: back and language events
/// arrive on the Android main thread, UI work runs in the event loop.
static UI_WEAK: Mutex<Option<slint::Weak<AppWindow>>> = Mutex::new(None);
/// Last can-go-back state pushed to Kotlin (-1 = not pushed yet).
static BACK_ENABLED_PUSHED: AtomicI32 = AtomicI32::new(-1);
static BACK_PUSH_TICKS: AtomicU32 = AtomicU32::new(0);
static BACK_PUSH_ERROR_LOGGED: AtomicBool = AtomicBool::new(false);
/// App-shortcut destination queued by Kotlin (-1 = none, 0 = activity
/// log, 1 = settings, 2 = test page), applied by the UI timer so both
/// cold start and onNewIntent work.
static PENDING_DESTINATION: AtomicI32 = AtomicI32::new(-1);
static USB_HID_CLASS: OnceLock<Global<JClass<'static>>> = OnceLock::new();
static BLE_BRIDGE_READY: OnceLock<bool> = OnceLock::new();

fn with_java_class<T>(
    class: &OnceLock<Global<JClass<'static>>>,
    call: impl for<'local> FnOnce(&mut jni::Env<'local>, &JClass<'static>) -> jni::errors::Result<T>,
) -> Result<T, String> {
    let class = class.get().ok_or("Android JNI bridge is not initialized")?;
    let ctx = ndk_context::android_context();
    let vm = unsafe { jni::JavaVM::from_raw(ctx.vm().cast()) };
    vm.attach_current_thread(|env| {
        let result = call(env, class);
        if result.is_err() {
            // A pending Java exception must not escape into Slint or the Android render loop.
            env.exception_clear();
        }
        result
    })
    .map_err(|error| format!("Android JNI: {error}"))
}

fn jni_describe_pending() {
    if let Ok(vm) = unsafe {
        jni_019::JavaVM::from_raw(ndk_context::android_context().vm().cast())
    } {
        if let Ok(env) = vm.attach_current_thread() {
            let _ = env.exception_describe();
            let _ = env.exception_clear();
        }
    }
}

static BONDED_ADDR: Mutex<Option<String>> = Mutex::new(None);

fn try_open(peripheral: &btleplug::platform::Peripheral) -> Result<Ble, String> {
    let connected = block_on(peripheral.is_connected()).unwrap_or(false);
    if !connected {
        block_on(peripheral.connect()).map_err(|e| format!("connect: {e:?}"))?;
    }
    block_on(peripheral.discover_services()).map_err(|e| format!("discover: {e:?}"))?;

    let chars = peripheral.characteristics();
    let rx = chars
        .iter()
        .find(|c| c.uuid == RX_UUID)
        .cloned()
        .ok_or("RX char missing")?;
    let tx = chars
        .iter()
        .find(|c| c.uuid == TX_UUID)
        .cloned()
        .ok_or("TX char missing")?;
    block_on(peripheral.subscribe(&tx)).map_err(|e| format!("subscribe: {e:?}"))?;

    let (sender, receiver) = channel();
    let p = peripheral.clone();
    std::thread::spawn(move || {
        let ctx = ndk_context::android_context();
        let vm = unsafe { jni::JavaVM::from_raw(ctx.vm().cast()) };
        let _ = vm.attach_current_thread(|_| Ok(()));
        if let Ok(mut stream) = block_on(p.notifications()) {
            while let Some(note) = block_on(stream.next()) {
                if note.uuid == TX_UUID && sender.send(note.value).is_err() {
                    break;
                }
            }
        }
    });

    Ok(Ble {
        peripheral: peripheral.clone(),
        rx,
        notes: receiver,
    })
}

/// Asks the Android bridge whether Bluetooth can be used right now
/// (permissions, radio, location services on old Android) and turns each
/// failure into a readable message before any btleplug/JNI call can fail hard.
fn java_status(class: &OnceLock<Global<JClass<'static>>>, method: &str) -> Result<Option<String>, String> {
    with_java_class(class, |env, class| {
        let name = jni::strings::JNIString::new(method);
        let status = env
            .call_static_method(class, &name, jni_sig!("()Ljava/lang/String;"), &[])?
            .l()?;
        if status.is_null() {
            return Ok(None);
        }
        Ok(Some(env.cast_local::<JString>(status)?.try_to_string(env)?))
    })
}

fn ble_access(method: &str) -> Result<(), String> {
    if BLE_BRIDGE_READY.get() != Some(&true) {
        return Err(t("Bluetooth is temporarily unavailable"));
    }
    let code = java_status(&NATIVE_BRIDGE_CLASS, method)?;
    match code.as_deref().unwrap_or_default() {
        "permission" => Err(t("Bluetooth permission is required. Allow it in the system dialog or in the app settings")),
        "location-permission" => Err(t("Allow location permission so Android can scan for the controller")),
        "permission-timeout" => Err(t("Permission request timed out")),
        "bt-off" => Err(t("Bluetooth is turned off. Turn it on and try again")),
        "no-ble" => Err(t("This device does not support Bluetooth LE")),
        "location-off" => Err(t("Turn on location services so Android can scan for the controller")),
        "ok" => Ok(()),
        _ => Err(t("Bluetooth is temporarily unavailable")),
    }
}

fn open_url(url: &str) {
    bridge_string_action("openUrl", url);
}

fn ble_open() -> Result<Ble, String> {
    ble_access("blePreflight")?;
    // btleplug's Android backend requires the calling thread to be attached
    // to the JVM (`ThreadDetached` otherwise). Attachment is permanent
    // for this worker thread.
    let ctx = ndk_context::android_context();
    let vm = unsafe { jni::JavaVM::from_raw(ctx.vm().cast()) };
    let _ = vm.attach_current_thread(|_| Ok(()));

    let manager = block_on(Manager::new()).map_err(|e| format!("ble: {e:?}"))?;
    let adapters = block_on(manager.adapters()).map_err(|e| format!("adapters: {e:?}"))?;
    let central = adapters.into_iter().next().ok_or("no BLE adapter")?;

    let mut last_err = t("Stadia controller not found over BLE");

    // First try the phone's bonded controller address. This works even when
    // the controller is connected to Android as a system HID gamepad and
    // therefore does not advertise.
    #[cfg(target_os = "android")]
    {
        let bonded = BONDED_ADDR.lock().unwrap().clone();
        if let Some(s) = bonded {
            if let Ok(addr) = btleplug::api::BDAddr::from_str_delim(&s) {
                if let Ok(p) = central.add_peripheral_by_address(addr) {
                    match try_open(&p) {
                        Ok(b) => return Ok(b),
                        Err(e) => last_err = format!("bonded: {e}"),
                    }
                }
            }
        }
    }

    if let Err(e) = block_on(central.start_scan(ScanFilter::default())) {
        jni_describe_pending();
        return Err(format!("scan: {e:?}"));
    }

    let mut candidates: Vec<(btleplug::platform::Peripheral, bool)> = Vec::new();
    for _ in 0..60 {
        std::thread::sleep(Duration::from_millis(250));
        candidates.clear();
        let peripherals = block_on(central.peripherals()).map_err(|e| format!("list: {e:?}"))?;
        for p in peripherals {
            if let Ok(Some(props)) = block_on(p.properties()) {
                let name = props.local_name.unwrap_or_default();
                if name.starts_with("Stadia")
                    || name.starts_with("Xbox")
                    || props.services.contains(&SERVICE_UUID)
                {
                    candidates.push((p, props.rssi.is_some()));
                }
            }
        }
        if candidates.iter().any(|(_, live)| *live) {
            break;
        }
    }
    let _ = block_on(central.stop_scan());

    for (p, _) in candidates {
        match try_open(&p) {
            Ok(b) => return Ok(b),
            Err(e) => last_err = e,
        }
    }
    Err(last_err)
}

static SYSTEM_INSETS: Mutex<Option<[f32; 4]>> = Mutex::new(None);
static SESSION_LOG: OnceLock<Log> = OnceLock::new();

#[no_mangle]
pub extern "system" fn Java_dev_stadia_hidconfig_platform_NativeBridge_setSystemInsets(
    _env: EnvUnowned<'_>,
    _class: jni::objects::JClass,
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
) {
    *SYSTEM_INSETS.lock().unwrap() = Some([left, top, right, bottom]);
}

#[no_mangle]
pub extern "system" fn Java_dev_stadia_hidconfig_platform_NativeBridge_setSystemDark(
    _env: EnvUnowned<'_>,
    _class: jni::objects::JClass,
    dark: jni::sys::jboolean,
) {
    SYSTEM_DARK.store(dark != 0, Ordering::Relaxed);
}

/// Material You accent palette from the Android bridge: exactly 40
/// colours (accent pairs, then neutral1/neutral2 ramps; see theme.slint).
#[no_mangle]
pub extern "system" fn Java_dev_stadia_hidconfig_platform_NativeBridge_setSystemAccents(
    mut unowned: EnvUnowned<'_>,
    _class: jni::objects::JClass,
    colors: JIntArray<'_>,
) {
    let mut buf = [0i32; 40];
    let read = unowned.with_env(|env| -> jni::errors::Result<bool> {
        if colors.len(env)? != 40 {
            return Ok(false);
        }
        colors.get_region(env, 0, &mut buf)?;
        Ok(true)
    });
    if read.resolve::<jni::errors::LogErrorAndDefault>() != Ok(true) {
        return;
    }
    *SYSTEM_ACCENTS.lock().unwrap() = buf.iter().map(|v| *v as u32).collect();
    ACCENTS_DIRTY.store(true, Ordering::Relaxed);
}

#[no_mangle]
pub extern "system" fn Java_dev_stadia_hidconfig_platform_NativeBridge_setFontScale(
    _env: EnvUnowned<'_>,
    _class: jni::objects::JClass,
    scale: jni::sys::jfloat,
) {
    FONT_SCALE.store(scale.clamp(0.85, 1.3).to_bits(), Ordering::Relaxed);
}

#[no_mangle]
pub extern "system" fn Java_dev_stadia_hidconfig_platform_NativeBridge_setSavedPrefs(
    _env: EnvUnowned<'_>,
    _class: jni::objects::JClass,
    theme: jni::sys::jint,
    accent: jni::sys::jint,
    language: jni::sys::jint,
) {
    SAVED_THEME.store(theme, Ordering::Relaxed);
    SAVED_ACCENT.store(accent, Ordering::Relaxed);
    SAVED_LANG.store(language, Ordering::Relaxed);
}

#[no_mangle]
pub extern "system" fn Java_dev_stadia_hidconfig_platform_NativeBridge_setBleAddress(
    mut unowned: EnvUnowned<'_>,
    _class: jni::objects::JClass,
    addr: jni::objects::JString,
) {
    let read = unowned.with_env(|env| addr.try_to_string(env));
    if let Ok(s) = read.resolve::<jni::errors::LogErrorAndDefault>() {
        *BONDED_ADDR.lock().unwrap() = if s.is_empty() { None } else { Some(s) };
    }
}

#[no_mangle]
pub extern "system" fn Java_dev_stadia_hidconfig_platform_NativeBridge_updateGamepad(
    _env: EnvUnowned<'_>,
    _class: jni::objects::JClass,
    lx: f32,
    ly: f32,
    rx: f32,
    ry: f32,
    lt: f32,
    rt: f32,
    buttons: jni::sys::jlong,
    connected: jni::sys::jboolean,
    interval_ms: f32,
    age_ms: f32,
    estimate_ms: f32,
) {
    for (slot, value) in PAD_AXES.iter().zip([lx, ly, rx, ry, lt, rt]) {
        slot.store(value.to_bits(), Ordering::Relaxed);
    }
    PAD_BUTTONS.store(buttons as u64, Ordering::Relaxed);
    PAD_CONNECTED.store(connected != 0, Ordering::Relaxed);
    for (slot, value) in PAD_LATENCY.iter().zip([interval_ms, age_ms, estimate_ms]) {
        slot.store(value.to_bits(), Ordering::Relaxed);
    }
}

/// Back pressed with an in-app destination (Android 13+ callback);
/// closes the topmost layer. Below 13 the UI gets Key.Back instead.
#[no_mangle]
pub extern "system" fn Java_dev_stadia_hidconfig_platform_NativeBridge_backPressed(
    _env: EnvUnowned<'_>,
    _class: jni::objects::JClass,
) {
    let weak = UI_WEAK.lock().unwrap().clone();
    if let Some(weak) = weak {
        let _ = weak.upgrade_in_event_loop(|ui| {
            ui.invoke_handle_back();
        });
    }
}

/// Applies a language choice: 0 = English, 1 = Russian,
/// 2 = Simplified Chinese. Kotlin resolves the first-start device
/// language before pushing, so there is no Auto choice here.
fn set_language_choice(choice: i32) {
    match choice {
        1 => i18n::set_language("ru"),
        2 => i18n::set_language("zh"),
        _ => i18n::set_language("en"),
    }
}

/// Live language switch from Kotlin (system per-app language picker).
/// Locale is in configChanges, so the activity is not recreated and
/// the startup statics are not re-read. Does not save_pref: Kotlin
/// already mirrored the choice, writing it back would echo into
/// LocaleManager.
#[no_mangle]
pub extern "system" fn Java_dev_stadia_hidconfig_platform_NativeBridge_applyLanguageChoice(
    _env: EnvUnowned<'_>,
    _class: jni::objects::JClass,
    choice: jni::sys::jint,
) {
    if !(0..=2).contains(&choice) {
        return;
    }
    SAVED_LANG.store(choice, Ordering::Relaxed);
    set_language_choice(choice);
    // No window yet (cold start): startup reads the statics itself.
    let weak = UI_WEAK.lock().unwrap().clone();
    if let Some(weak) = weak {
        let _ = weak.upgrade_in_event_loop(move |ui| {
            let _ = slint::select_bundled_translation(i18n::language());
            ui.set_language_index(choice);
        });
    }
}

#[no_mangle]
pub extern "system" fn Java_dev_stadia_hidconfig_platform_NativeBridge_openDestination(
    _env: EnvUnowned<'_>,
    _class: jni::objects::JClass,
    destination: jni::sys::jint,
) {
    if (0..=2).contains(&destination) {
        PENDING_DESTINATION.store(destination, Ordering::Relaxed);
    }
}

fn apply_pending_destination(ui: &AppWindow) {
    let destination = PENDING_DESTINATION.swap(-1, Ordering::Relaxed);
    if !(0..=2).contains(&destination) {
        return;
    }
    // Sheets/dialogs draw above the pages, so a destination opened
    // under one would stay invisible: close every overlay first.
    ui.set_connect_open(false);
    ui.set_calibrate_open(false);
    ui.set_info_open(false);
    ui.set_report_open(false);
    ui.set_host_log_open(false);
    ui.set_reset_armed(false);
    ui.set_reset_defaults_armed(false);
    ui.set_sdp_armed(false);
    match destination {
        0 => {
            ui.set_settings_open(false);
            ui.set_activity_log_open(true);
        }
        1 => {
            ui.set_activity_log_open(false);
            ui.set_settings_open(true);
        }
        _ => {
            ui.set_activity_log_open(false);
            ui.set_settings_open(false);
            ui.set_page(2);
        }
    }
}

/// Tells Kotlin whether Back has an in-app destination; it registers
/// its callback only then, so at the root Back exits the app.
fn push_back_enabled(ui: &AppWindow) {
    let enabled = i32::from(ui.get_can_go_back());
    // Re-push about once a second even when unchanged: a push can be
    // lost while Kotlin has no BackHandler attached yet (cold start,
    // activity recreation — these statics survive it, Kotlin does not),
    // and change-only pushes would leave the callback unregistered.
    let force = BACK_PUSH_TICKS.fetch_add(1, Ordering::Relaxed) % 30 == 29;
    if !force && BACK_ENABLED_PUSHED.swap(enabled, Ordering::Relaxed) == enabled {
        return;
    }
    BACK_ENABLED_PUSHED.store(enabled, Ordering::Relaxed);
    match with_java_class(&NATIVE_BRIDGE_CLASS, |env, class| {
        env.call_static_method(class, jni_str!("setBackEnabled"), jni_sig!("(I)V"), &[JValue::Int(enabled)])?;
        Ok(())
    }) {
        Ok(()) => BACK_PUSH_ERROR_LOGGED.store(false, Ordering::Relaxed),
        Err(error) => {
            // Bridge not ready yet; log once, the re-push retries.
            if !BACK_PUSH_ERROR_LOGGED.swap(true, Ordering::Relaxed) {
                eprintln!("Android back toggle: {error}");
            }
        }
    }
}

impl Ble {
    fn cmd(&self, op: u8, payload: &[u8]) -> Result<Rsp, String> {
        let f = frame(op, payload);
        while self.notes.try_recv().is_ok() {}
        for chunk in f.chunks(20) {
            block_on(
                self.peripheral
                    .write(&self.rx, chunk, WriteType::WithResponse),
            )
            .map_err(|e| format!("write: {e}"))?;
        }
        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        let mut data = Vec::with_capacity(REPORT_SIZE);
        loop {
            let remaining = deadline.saturating_duration_since(std::time::Instant::now());
            if remaining.is_zero() {
                return Err(t("notification timeout"));
            }
            let part = self
                .notes
                .recv_timeout(remaining)
                .map_err(|_| t("notification timeout"))?;
            data.extend_from_slice(&part);
            while data.len() >= REPORT_SIZE {
                let frame: Vec<u8> = data.drain(..REPORT_SIZE).collect();
                if let Some(r) = parse(&frame) {
                    if r.op == (op | 0x80) || r.op == op {
                        return Ok(r);
                    }
                }
            }
        }
    }
}

struct BleInfo {
    info: String,
    profile: i32,
}

/// Full tuning record for the UI model. Legacy firmware only carries
/// the first `TUNING_LEN` keys; `extend_record` fills the rest, with
/// the right stick inheriting the single deadzone and curve.
type TuningRecord = [u8; RECORD_LEN];

enum BleOutcome {
    Connected(BleInfo, &'static str, Option<TuningRecord>, String),
    Profile(i32, String, Option<TuningRecord>, String),
    Diagnostics(String),
    /// Host packet log text, a short summary for the toast, and whether it
    /// is an error. Errors travel as an outcome, not `Err`, so that old
    /// firmware without the log does not drop the connected state.
    HostLog(String, String, bool),
    /// Confirmed record and its profile: a coalesced flush may confirm
    /// a profile the UI has since left, and that record must not
    /// overwrite the current tuning model.
    Tuning(Option<TuningRecord>, Option<i32>),
    /// A coalesced tuning flush failed; unconfirmed entries are parked
    /// back in the queue. An outcome, not `Err`: the generic error path
    /// drops the connected state, and reconnecting would cancel the
    /// parked entries. Keeping the session lets a later flush retry.
    TuningFailed(String),
    Log(String),
    Reverted(TuningRecord),
}

/// Whole record of one profile, extension included (right deadzone and
/// curve are keys 25/26). `None` when the firmware has no record op or
/// the reply does not parse; callers fall back to the legacy keys.
fn read_profile_record(
    cmd: &mut impl FnMut(u8, &[u8]) -> Result<Rsp, String>,
    profile: u8,
) -> Option<TuningRecord> {
    let reply = cmd(OP_GET_PROFILE_RECORD, &[profile]).ok()?;
    if reply.status != 0 {
        return None;
    }
    let (confirmed, record) = parse_record(&reply.payload)?;
    (confirmed == profile).then_some(record)
}

fn get_profile_tuning(
    mut cmd: impl FnMut(u8, &[u8]) -> Result<Rsp, String>,
    profile: u8,
) -> Result<TuningRecord, String> {
    let info = cmd(OP_INFO, &[])?;
    if info.status != 0 || info.payload.len() < 8 {
        return Err(t("firmware INFO unavailable"));
    }
    let caps = u16::from_le_bytes([info.payload[6], info.payload[7]]);
    let profile_tuning = info.payload[5] & 0x10 != 0 || caps & CAP_PROFILE_TUNING != 0;
    if profile_tuning {
        if let Some(record) = read_profile_record(&mut cmd, profile) {
            return Ok(record);
        }
    }
    let (op, payload) = if profile_tuning {
        (OP_GET_PROFILE_TUNING, vec![profile])
    } else if caps & CAP_TUNING != 0 {
        (OP_GET_TUNING, Vec::new())
    } else {
        return Err(t("Firmware does not support tuning"));
    };
    let r = cmd(op, &payload)?;
    if r.status != 0 {
        return Err(tf("tuning read status {}", &[&r.status]));
    }
    let bytes = if op == OP_GET_PROFILE_TUNING {
        if r.payload.len() != TUNING_LEN + 1 || r.payload[0] != profile {
            return Err(t("invalid profile tuning response"));
        }
        &r.payload[1..]
    } else {
        r.payload.as_slice()
    };
    let legacy: [u8; TUNING_LEN] = bytes
        .try_into()
        .map_err(|_| "invalid tuning record".to_string())?;
    Ok(extend_record(&legacy))
}

fn set_profile_tuning(
    mut cmd: impl FnMut(u8, &[u8]) -> Result<Rsp, String>,
    profile: u8,
    key: u8,
    value: u8,
) -> Result<TuningRecord, String> {
    let info = cmd(OP_INFO, &[])?;
    if info.status != 0 || info.payload.len() < 8 {
        return Err(t("firmware INFO unavailable"));
    }
    let caps = u16::from_le_bytes([info.payload[6], info.payload[7]]);
    let profile_tuning = info.payload[5] & 0x10 != 0 || caps & CAP_PROFILE_TUNING != 0;
    let (op, payload) = if profile_tuning {
        (OP_SET_PROFILE_TUNING, vec![profile, key, value])
    } else if caps & CAP_TUNING != 0 {
        (OP_SET_TUNING, vec![key, value])
    } else {
        return Err(t("Firmware does not support tuning"));
    };
    let r = cmd(op, &payload)?;
    if r.status != 0 {
        return Err(tf("tuning write status {}", &[&r.status]));
    }
    let bytes = if op == OP_SET_PROFILE_TUNING {
        if r.payload.len() != TUNING_LEN + 1 || r.payload[0] != profile {
            return Err(t("invalid profile tuning confirmation"));
        }
        &r.payload[1..]
    } else {
        r.payload.as_slice()
    };
    let legacy: [u8; TUNING_LEN] = bytes
        .try_into()
        .map_err(|_| "invalid tuning confirmation".to_string())?;
    // The legacy confirmation has no extension keys; re-read the whole
    // record so the UI keeps the right stick's own deadzone and curve.
    if profile_tuning {
        if let Some(record) = read_profile_record(&mut cmd, profile) {
            return Ok(record);
        }
    }
    Ok(extend_record(&legacy))
}

/// Battery level from the last telemetry read (-1 when unknown) and charging state,
/// published by `read_diagnostics` and copied to the UI by `sync_battery`.
static BATTERY_PERCENT: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(-1);
static BATTERY_CHARGING: AtomicBool = AtomicBool::new(false);
static SYSTEM_DARK: AtomicBool = AtomicBool::new(true);
static FONT_SCALE: std::sync::atomic::AtomicU32 =
    std::sync::atomic::AtomicU32::new(1.0f32.to_bits());
/// Saved UI preferences pushed by Kotlin before the UI starts. Language
/// choice: 0 = English, 1 = Russian, 2 = Simplified Chinese; Kotlin
/// resolves it (first start: device language) before pushing.
static SAVED_THEME: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);
static SAVED_ACCENT: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);
static LAST_THEME: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);
static SAVED_LANG: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);
/// Tuning of the current profile as last read from, or saved to, the controller.
static SAVED_TUNING: Mutex<Option<TuningRecord>> = Mutex::new(None);

fn local_timestamp() -> Result<String, String> {
    with_java_class(&NATIVE_BRIDGE_CLASS, |env, class| {
        let time = env
            .call_static_method(class, jni_str!("timestamp"), jni_sig!("()Ljava/lang/String;"), &[])?
            .l()?;
        env.cast_local::<JString>(time)?.try_to_string(env)
    })
}

fn save_pref(key: &str, value: i32) {
    if let Err(error) = with_java_class(&NATIVE_BRIDGE_CLASS, |env, class| {
        let key = env.new_string(key)?;
        env.call_static_method(
            class,
            jni_str!("savePref"),
            jni_sig!("(Ljava/lang/String;I)V"),
            &[JValue::Object(&key), JValue::Int(value)],
        )?;
        Ok(())
    }) {
        eprintln!("Cannot save Android UI preference {key}: {error}");
    }
}

fn copy_text(text: &str) {
    bridge_string_action("copyText", text);
}

fn bridge_string_action(method: &str, value: &str) {
    if let Err(error) = with_java_class(&NATIVE_BRIDGE_CLASS, |env, class| {
        let value = env.new_string(value)?;
        let name = jni::strings::JNIString::new(method);
        env.call_static_method(
            class,
            &name,
            jni_sig!("(Ljava/lang/String;)V"),
            &[JValue::Object(&value)],
        )?;
        Ok(())
    }) {
        eprintln!("Android bridge {method}: {error}");
    }
}

fn capitalize(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

fn toast(ui: &AppWindow, text: &str, error: bool) {
    perform_haptic(if error { 5 } else { 1 });
    ui.invoke_show_toast(capitalize(text).into(), error);
}

fn tuning_from_ui(ui: &AppWindow) -> Option<TuningRecord> {
    use slint::Model;
    let model = ui.get_tuning_values();
    let len = model.row_count();
    if len != TUNING_LEN && len != RECORD_LEN {
        return None;
    }
    let mut out = [0u8; RECORD_LEN];
    for (i, slot) in out.iter_mut().take(len).enumerate() {
        *slot = model.row_data(i)?.clamp(0, 255) as u8;
    }
    if len == TUNING_LEN {
        // Legacy model without extension keys: right stick inherits.
        let legacy: [u8; TUNING_LEN] = out[..TUNING_LEN].try_into().ok()?;
        return Some(extend_record(&legacy));
    }
    Some(out)
}

/// One queued tuning edit. `current_min`/`current_max` are the trigger
/// range last confirmed by the controller; they order the range-key
/// writes (3 = low, 4 = high).
#[derive(Clone, Copy)]
struct PendingTuning {
    profile: i32,
    key: i32,
    value: i32,
    current_min: i32,
    current_max: i32,
}

struct TuningCoalescer {
    /// Last value per (profile, key): rapid slider/keyboard steps
    /// overwrite instead of each becoming a controller write.
    entries: BTreeMap<(i32, i32), PendingTuning>,
    /// Flush deadline; `None` parks entries after a failed write until
    /// the next edit or explicit flush, so the value is kept without
    /// retrying a dead controller in a loop.
    deadline: Option<Instant>,
    batch_start: Option<Instant>,
}

static TUNING_COALESCER: Mutex<TuningCoalescer> = Mutex::new(TuningCoalescer {
    entries: BTreeMap::new(),
    deadline: None,
    batch_start: None,
});
/// Trailing debounce after the last edit, capped by a max wait from
/// the first queued edit so continuous input still flushes.
const TUNING_DEBOUNCE: Duration = Duration::from_millis(350);
const TUNING_MAX_WAIT: Duration = Duration::from_millis(1200);
const TUNING_BUSY_RETRY: Duration = Duration::from_millis(150);

fn queue_tuning(entry: PendingTuning) {
    let mut state = TUNING_COALESCER.lock().unwrap();
    state.entries.insert((entry.profile, entry.key), entry);
    let now = Instant::now();
    let start = *state.batch_start.get_or_insert(now);
    state.deadline = Some((now + TUNING_DEBOUNCE).min(start + TUNING_MAX_WAIT));
}

fn drain_pending_tuning() -> Vec<PendingTuning> {
    let mut state = TUNING_COALESCER.lock().unwrap();
    state.deadline = None;
    state.batch_start = None;
    std::mem::take(&mut state.entries).into_values().collect()
}

fn cancel_pending_tuning() {
    let _ = drain_pending_tuning();
}

/// Takes the queue once its debounce deadline passes; while another
/// controller operation is busy the flush is postponed, not concurrent.
fn take_expired_tuning(busy: bool) -> Option<Vec<PendingTuning>> {
    let mut state = TUNING_COALESCER.lock().unwrap();
    let deadline = state.deadline?;
    let now = Instant::now();
    if deadline > now {
        return None;
    }
    if busy {
        state.deadline = Some(now + TUNING_BUSY_RETRY);
        return None;
    }
    state.deadline = None;
    state.batch_start = None;
    Some(std::mem::take(&mut state.entries).into_values().collect())
}

fn requeue_pending_tuning(entries: &[PendingTuning]) {
    let mut state = TUNING_COALESCER.lock().unwrap();
    for entry in entries {
        // A newer edit for the same key wins over the failed value.
        state
            .entries
            .entry((entry.profile, entry.key))
            .or_insert(*entry);
    }
    // Parked (no deadline set here): a deadline from an edit that
    // arrived during the flush is left alone, so that edit still
    // flushes on time and retries these entries with it.
}

/// Orders a batch for writing. Raising the trigger low (key 3) above
/// the confirmed high first bumps the high to the same value, unless
/// the batch carries an explicit high. With both range keys queued,
/// the one that keeps low < high against the confirmed range goes first.
fn order_pending_tuning(entries: Vec<PendingTuning>) -> Vec<PendingTuning> {
    let mut entries = entries;
    let bumps: Vec<PendingTuning> = entries
        .iter()
        .filter(|entry| entry.key == 3 && entry.value > entry.current_max)
        .filter(|low| {
            !entries
                .iter()
                .any(|entry| entry.profile == low.profile && entry.key == 4)
        })
        .map(|low| PendingTuning { key: 4, ..*low })
        .collect();
    entries.extend(bumps);
    let ranks: Vec<i32> = entries
        .iter()
        .map(|entry| {
            let pair = |key: i32| {
                entries
                    .iter()
                    .find(|other| other.profile == entry.profile && other.key == key)
            };
            match entry.key {
                3 => match pair(4) {
                    // Both lowered: low first, or the confirmed low
                    // would sit above the new high.
                    Some(high) if high.value <= entry.current_min => 0,
                    Some(_) => 1,
                    None => 0,
                },
                4 => match pair(3) {
                    Some(low) if entry.value <= low.current_min => 1,
                    _ => 0,
                },
                key => 2 + key,
            }
        })
        .collect();
    let mut indexed: Vec<(i32, i32, i32, PendingTuning)> = entries
        .into_iter()
        .zip(ranks)
        .map(|(entry, rank)| (entry.profile, rank, entry.key, entry))
        .collect();
    indexed.sort_by_key(|(profile, rank, key, _)| (*profile, *rank, *key));
    indexed.into_iter().map(|(_, _, _, entry)| entry).collect()
}

/// Writes a drained batch sequentially in the current worker, returning
/// the last confirmed (profile, record). Unconfirmed entries are parked
/// back in the queue for a later flush to retry.
fn flush_pending_tuning(entries: Vec<PendingTuning>) -> Result<(i32, TuningRecord), String> {
    let ordered = order_pending_tuning(entries);
    let mut confirmed = None;
    for (index, entry) in ordered.iter().enumerate() {
        let mut command = |op, payload: &[u8]| {
            if usb_is_open() {
                usb_cmd(op, payload)
            } else {
                ble_open()?.cmd(op, payload)
            }
        };
        match set_profile_tuning(
            &mut command,
            entry.profile as u8,
            entry.key as u8,
            entry.value as u8,
        ) {
            Ok(record) => confirmed = Some((entry.profile, record)),
            Err(error) => {
                requeue_pending_tuning(&ordered[index..]);
                return Err(error);
            }
        }
    }
    confirmed.ok_or_else(|| t("Firmware does not support tuning"))
}

/// Flush-before-action (Save, profile switch, remap, diagnostics):
/// same worker as the action, so ordering is exact.
fn flush_tuning_first(entries: Vec<PendingTuning>) -> Result<(), String> {
    if entries.is_empty() {
        Ok(())
    } else {
        flush_pending_tuning(entries).map(|_| ())
    }
}

static SYSTEM_ACCENTS: Mutex<Vec<u32>> = Mutex::new(Vec::new());
static ACCENTS_DIRTY: AtomicBool = AtomicBool::new(false);

/// Plays semantic haptic feedback. Kinds: 0 tick, 1 confirm, 2 segment
/// switch, 3 toggle on, 4 toggle off, 5 reject, 6 gesture threshold.
fn perform_haptic(kind: i32) {
    if let Err(error) = with_java_class(&NATIVE_BRIDGE_CLASS, |env, class| {
        env.call_static_method(class, jni_str!("haptic"), jni_sig!("(I)V"), &[JValue::Int(kind)])?;
        Ok(())
    }) {
        eprintln!("Android haptic feedback: {error}");
    }
}

fn sync_battery(ui: &AppWindow) {
    ui.set_battery_percent(BATTERY_PERCENT.load(Ordering::Relaxed));
    ui.set_battery_charging(BATTERY_CHARGING.load(Ordering::Relaxed));
}

fn read_diagnostics(
    mut cmd: impl FnMut(u8, &[u8]) -> Result<Rsp, String>,
) -> Result<String, String> {
    BATTERY_PERCENT.store(-1, Ordering::Relaxed);
    BATTERY_CHARGING.store(false, Ordering::Relaxed);
    let info = cmd(OP_INFO, &[])?;
    if info.status != 0 || info.payload.len() < 8 {
        return Err(t("firmware INFO unavailable"));
    }
    let caps = u16::from_le_bytes([info.payload[6], info.payload[7]]);
    let mut lines = vec![tf(
        "Firmware {}.{} · capabilities 0x{}",
        &[&info.payload[1], &info.payload[2], &format!("{caps:04x}")],
    )];
    if caps & CAP_TELEMETRY != 0 {
        let r = cmd(OP_TELEMETRY, &[])?;
        if r.status == 0 && r.payload.len() >= 16 {
            let flags = r.payload[0];
            let pct = r.payload[1];
            if flags & 1 != 0 && pct <= 100 {
                BATTERY_PERCENT.store(i32::from(pct), Ordering::Relaxed);
            }
            BATTERY_CHARGING.store(flags & 8 != 0 && flags & 16 != 0, Ordering::Relaxed);
            let charging = if flags & 8 != 0 && flags & 16 != 0 {
                t(" · charging")
            } else if flags & 8 != 0 && flags & 32 != 0 {
                t(" · USB power")
            } else {
                String::new()
            };
            lines.push(if flags & 1 != 0 && pct <= 100 {
                tf("Battery {}%{}", &[&pct, &charging])
            } else {
                tf("Battery level unavailable{}", &[&charging])
            });
            lines.push(tf(
                "Stick centers L({},{}) R({},{}) · offsets from 2048 L({},{}) R({},{}) · calibration state {}",
                &[
                    &u16::from_le_bytes([r.payload[8], r.payload[9]]),
                    &u16::from_le_bytes([r.payload[10], r.payload[11]]),
                    &u16::from_le_bytes([r.payload[12], r.payload[13]]),
                    &u16::from_le_bytes([r.payload[14], r.payload[15]]),
                    &(i32::from(u16::from_le_bytes([r.payload[8], r.payload[9]])) - 2048).abs(),
                    &(i32::from(u16::from_le_bytes([r.payload[10], r.payload[11]])) - 2048).abs(),
                    &(i32::from(u16::from_le_bytes([r.payload[12], r.payload[13]])) - 2048).abs(),
                    &(i32::from(u16::from_le_bytes([r.payload[14], r.payload[15]])) - 2048).abs(),
                    &r.payload[6],
                ],
            ));
            if flags & 2 != 0 {
                lines.push(tf(
                    "Battery voltage {} mV",
                    &[&u16::from_le_bytes([r.payload[2], r.payload[3]])],
                ));
            }
            if flags & 4 != 0 {
                lines.push(tf(
                    "Battery current {} mA",
                    &[&i16::from_le_bytes([r.payload[4], r.payload[5]])],
                ));
            }
        } else {
            lines.push(t("Telemetry unavailable"));
        }
    } else {
        lines.push(t("Firmware does not advertise telemetry"));
    }
    if caps & CAP_TUNING != 0 {
        let settings = cmd(OP_GET, &[])?;
        let profile = if settings.status == 0
            && settings.payload.len() > 1
            && settings.payload[0] == 3
            && settings.payload[1] != 0
        {
            1
        } else if settings.status == 0 && !settings.payload.is_empty() {
            settings.payload[0]
        } else {
            0
        };
        lines.push(match get_profile_tuning(&mut cmd, profile) {
            Ok(tuning) => tf(
                "{} tuning · deadzone {}% · curve {}",
                &[&PROFILES[profile as usize], &tuning[1], &tuning[2]],
            ),
            Err(error) => tf("Tuning unavailable · {}", &[&error]),
        });
    } else {
        lines.push(t("Live tuning is not supported by this firmware"));
    }
    if caps & CAP_CALIBRATION == 0 {
        lines.push(t("Stick calibration is not supported by this firmware"));
    }
    let nvm = cmd(OP_NVM_DIAGNOSTICS, &[])?;
    if nvm.status == 0 && nvm.payload.len() >= 6 {
        lines.push(tf(
            "NVM · load {} · save {} · BLE bonds {} · link keys {}",
            &[
                &nvm.payload[0],
                &nvm.payload[1],
                &nvm.payload[2],
                &nvm.payload[3],
            ],
        ));
    } else {
        lines.push(t("NVM diagnostics unavailable"));
    }
    Ok(lines.join("\n"))
}

/// Read (all pages) or clear the firmware's host packet log over an already
/// open transport. Old firmware is reported as an error outcome so the
/// session stays connected; transport failures stay `Err`.
fn host_log_with(
    mut cmd: impl FnMut(u8, &[u8]) -> Result<Rsp, String>,
    clear: bool,
) -> Result<BleOutcome, String> {
    let unsupported =
        t("The host packet log is not available on this controller yet. Update the firmware from the Firmware tab");
    let info = cmd(OP_INFO, &[])?;
    let caps = (info.status == 0 && info.payload.len() >= 8)
        .then(|| u16::from_le_bytes([info.payload[6], info.payload[7]]));
    if caps.is_none_or(|caps| caps & CAP_HOST_LOG == 0) {
        return Ok(BleOutcome::HostLog(unsupported.clone(), unsupported, true));
    }
    let fetch = |start: u8| {
        let reply = cmd(OP_HOST_LOG, &[start])?;
        if reply.is_unsupported() {
            Err(unsupported.clone())
        } else if reply.status != 0 {
            Err(tf("host packet log status {}", &[&reply.status]))
        } else {
            Ok(reply.payload)
        }
    };
    let result = if clear {
        clear_host_log(fetch).map(|()| {
            let text = t("Host packet log cleared");
            (text.clone(), text)
        })
    } else {
        read_host_log(fetch).map(|log| {
            let summary = tf(
                "Host packet log: {} entries · out {} · bad {}",
                &[&log.entries.len(), &log.out, &log.bad],
            );
            (format_host_log(&log.entries, log.out, log.bad), summary)
        })
    };
    match result {
        Ok((text, summary)) => Ok(BleOutcome::HostLog(text, summary, false)),
        Err(error) if error == unsupported => Ok(BleOutcome::HostLog(error.clone(), error, true)),
        Err(error) => Err(error),
    }
}

fn info_from_cmd(cmd: impl Fn(u8, &[u8]) -> Result<Rsp, String>) -> Result<BleInfo, String> {
    let i = cmd(OP_INFO, &[])?;
    let s = cmd(OP_GET, &[])?;
    if i.status != 0 || s.status != 0 || i.payload.len() < 6 || s.payload.len() < 10 {
        return Err(t("read failed"));
    }
    if i.payload[0] != 1 || i.payload[4] == 0 || i.payload[3] >= i.payload[4] {
        return Err(tf(
            "invalid INFO (proto {}, profile {}/{})",
            &[&i.payload[0], &i.payload[3], &i.payload[4]],
        ));
    }
    let xbox_ble = s.payload[1] != 0 && s.payload[0] == 3;
    Ok(BleInfo {
        info: tf(
            "FW {}.{} · NVM {} · profile {}/{}{}",
            &[
                &i.payload[1],
                &i.payload[2],
                &if i.payload[5] & 1 != 0 {
                    t("ok")
                } else {
                    t("empty")
                },
                &i.payload[3],
                &i.payload[4],
                &if xbox_ble { " · Xbox BLE" } else { "" },
            ],
        ),
        profile: if xbox_ble { 1 } else { s.payload[0] as i32 },
    })
}

fn ble_read_info(b: &Ble) -> Result<BleInfo, String> {
    info_from_cmd(|op, payload| b.cmd(op, payload))
}

fn ble_set_profile(idx: i32) -> Result<BleOutcome, String> {
    let b = ble_open()?;
    let r = b.cmd(OP_SET_PROFILE, &[idx as u8])?;
    if r.status != 0 {
        return Err(format!("status {}", r.status));
    }
    let tuning = get_profile_tuning(|op, p| b.cmd(op, p), idx as u8);
    let diagnostics = read_diagnostics(|op, p| b.cmd(op, p))
        .unwrap_or_else(|e| tf("Diagnostics unavailable: {}", &[&e]));
    Ok(BleOutcome::Profile(
        idx,
        tf(
            "mode -> {}",
            &[&PROFILES.get(idx as usize).copied().unwrap_or("?")],
        ),
        tuning.ok(),
        diagnostics,
    ))
}

fn ble_action(op: u8, msg: &'static str) -> Result<BleOutcome, String> {
    let b = ble_open()?;
    let r = b.cmd(op, &[])?;
    if r.status != 0 {
        return Err(format!("status {}", r.status));
    }
    Ok(BleOutcome::Log(t(msg)))
}

static USB_OPEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn usb_open() -> Result<(), String> {
    USB_OPEN.store(false, Ordering::SeqCst);
    usb_access("open")?;
    USB_OPEN.store(true, Ordering::SeqCst);
    Ok(())
}

fn usb_access(method: &str) -> Result<(), String> {
    match java_status(&USB_HID_CLASS, method)?.as_deref() {
        Some("OK") => Ok(()),
        Some(error) => Err(t(error)),
        None => Err(t("USB access failed")),
    }
}

fn usb_cmd(op: u8, payload: &[u8]) -> Result<Rsp, String> {
    if !USB_OPEN.load(std::sync::atomic::Ordering::SeqCst) {
        return Err(t("USB not connected"));
    }
    let f = frame(op, payload);
    let bytes = with_java_class(&USB_HID_CLASS, |env, class| {
        let arg = env.byte_array_from_slice(&f)?;
        let reply = env
            .call_static_method(class, jni_str!("command"), jni_sig!("([B)[B"), &[JValue::Object(&arg)])?
            .l()?;
        if reply.is_null() {
            return Ok(None);
        }
        let reply = env.cast_local::<JByteArray>(reply)?;
        Ok(Some(env.convert_byte_array(&reply)?))
    })?;
    let Some(bytes) = bytes else {
        // The transfer failed (e.g. the cable was pulled): drop the stale handle.
        USB_OPEN.store(false, Ordering::SeqCst);
        return Err(t("USB connection lost. Reconnect the controller"));
    };
    parse(&bytes).ok_or_else(|| t("bad USB reply"))
}

fn usb_read_info() -> Result<BleInfo, String> {
    info_from_cmd(usb_cmd)
}

fn usb_set_profile(idx: i32) -> Result<BleOutcome, String> {
    let r = usb_cmd(OP_SET_PROFILE, &[idx as u8])?;
    if r.status != 0 {
        return Err(format!("status {}", r.status));
    }
    let tuning = get_profile_tuning(usb_cmd, idx as u8);
    let diagnostics =
        read_diagnostics(usb_cmd).unwrap_or_else(|e| tf("Diagnostics unavailable: {}", &[&e]));
    Ok(BleOutcome::Profile(
        idx,
        tf(
            "mode -> {}",
            &[&PROFILES.get(idx as usize).copied().unwrap_or("?")],
        ),
        tuning.ok(),
        diagnostics,
    ))
}

fn usb_action(op: u8, msg: &'static str) -> Result<BleOutcome, String> {
    let r = usb_cmd(op, &[])?;
    if r.status != 0 {
        return Err(format!("status {}", r.status));
    }
    Ok(BleOutcome::Log(t(msg)))
}

/// FIELD_RETURN unlock checks (detection only; the burn is desktop-only).
/// The Kotlin side enumerates USB devices; the verdict logic is the shared
/// `stadia_core::fuse_checks`, same as desktop.
static FUSE_ACKNOWLEDGED: AtomicBool = AtomicBool::new(false);
static FUSE_SERIAL: Mutex<Option<String>> = Mutex::new(None);
static FUSE_STATE: Mutex<stadia_core::fuse_checks::UnlockState> =
    Mutex::new(stadia_core::fuse_checks::UnlockState::Unknown);

fn fuse_probe() -> Option<stadia_core::fuse_checks::ObservedDevice> {
    let raw = java_status(&USB_HID_CLASS, "fuseProbe").ok()??;
    let mut parts = raw.split('\t');
    let vendor_id: u16 = parts.next()?.trim().parse().ok()?;
    let product_id: u16 = parts.next()?.trim().parse().ok()?;
    let product = parts.next().unwrap_or_default().trim().to_string();
    let serial = parts.next().unwrap_or_default().trim().to_string();
    Some(stadia_core::fuse_checks::ObservedDevice {
        vendor_id,
        product_id,
        product_string: (!product.is_empty()).then_some(product),
        serial_number: (!serial.is_empty()).then_some(serial),
    })
}

/// Localized checklist + verdict key for the Bootloader status card.
/// Also the post-check: a locked -> FR Blank transition is announced once
/// as confirmed, which is how the result of the desktop unlock is verified.
fn fuse_checks_text() -> (String, &'static str) {
    use stadia_core::fuse_checks::{
        classify_serial, post_check, preflight, CheckId, CheckStatus, PostCheck, PreflightInput,
        PreflightVerdict, SerialVerdict, UnlockState,
    };
    let device = fuse_probe();
    if let Some(serial) = device.as_ref().and_then(|d| d.serial_number.clone()) {
        let mut known = FUSE_SERIAL.lock().unwrap();
        if known.as_deref() != Some(serial.as_str()) {
            *known = Some(serial);
            FUSE_ACKNOWLEDGED.store(false, Ordering::SeqCst);
        }
    }
    let serial = FUSE_SERIAL.lock().unwrap().clone();
    let report = preflight(&PreflightInput {
        device: device.clone(),
        serial_number: serial.clone(),
        // SDP exposes no telemetry; the card tells the user to charge first.
        battery_percent: None,
        charging: None,
        irreversibility_acknowledged: FUSE_ACKNOWLEDGED.load(Ordering::SeqCst),
    });
    let mut lines = Vec::new();
    {
        let mut previous = FUSE_STATE.lock().unwrap();
        if *previous == UnlockState::Locked
            && post_check(serial.as_deref(), device.as_ref()) == PostCheck::ConfirmedUnlocked
        {
            lines.push(t(
                "Unlock confirmed: the controller now reports FR Blank in update mode. No further unlock is needed",
            ));
        }
        *previous = report.state;
    }
    lines.push(match report.verdict {
        PreflightVerdict::Ready => {
            t("Checks pass. To burn the fuse, connect the controller to the Stadia+ desktop app — Android and web only check the state")
        }
        PreflightVerdict::AlreadyUnlocked => {
            t("Already unlocked (FR Blank): no unlock needed, do not burn again")
        }
        PreflightVerdict::Blocked => {
            t("Not ready to unlock: fix the failed checks below first")
        }
        PreflightVerdict::NotInSdpMode => {
            t("Unlock state unknown: enter SDP update mode to check it")
        }
    });
    for check in &report.checks {
        if check.status == CheckStatus::NotApplicable {
            continue;
        }
        // No ✓/✗ dingbats: Roboto has no glyphs for them and the
        // Skia font fallback on Android does not reach a symbol font,
        // so they rendered as tofu boxes. +/!/× are in Roboto.
        let mark = match check.status {
            CheckStatus::Pass => "+",
            CheckStatus::Warn => "!",
            _ => "×",
        };
        let text = match check.id {
            CheckId::InSdpMode => match &device {
                Some(d) => tf(
                    "Update mode (SDP): {}",
                    &[&format!("{:04X}:{:04X}", d.vendor_id, d.product_id)],
                ),
                None => t("No controller in update mode on USB"),
            },
            CheckId::LockState => match report.state {
                UnlockState::Locked => t("Locked (SP/SE Blank): secure boot is on"),
                UnlockState::Unlocked => t("Unlocked (FR Blank): FIELD_RETURN is already burned"),
                UnlockState::Unknown => {
                    t("Lock state unknown: the product string matches neither SP/SE Blank nor FR Blank")
                }
            },
            CheckId::Serial => match classify_serial(serial.as_deref()) {
                SerialVerdict::Allowed => t("Serial is not a 91–94 engineering sample"),
                SerialVerdict::Forbidden => {
                    t("Serial starts with 91–94: engineering sample, never unlock this controller")
                }
                SerialVerdict::Unknown => {
                    t("Serial could not be read: check the label — 91–94 engineering samples must never be unlocked")
                }
            },
            CheckId::Battery => {
                t("Battery level unknown in update mode: charge the controller before unlocking")
            }
            CheckId::IrreversibilityAcknowledged => {
                if FUSE_ACKNOWLEDGED.load(Ordering::SeqCst) {
                    t("Irreversibility confirmed")
                } else {
                    t("Confirm below that the unlock is one-time and irreversible")
                }
            }
        };
        lines.push(format!("{mark} {text}"));
    }
    (lines.join("\n"), report.verdict.key())
}

fn usb_is_open() -> bool {
    USB_OPEN.load(std::sync::atomic::Ordering::SeqCst)
}

fn usb_forget() -> Result<(), String> {
    with_java_class(&USB_HID_CLASS, |env, class| {
        env.call_static_method(class, jni_str!("close"), jni_sig!("()V"), &[])?;
        Ok(())
    })?;
    USB_OPEN.store(false, Ordering::SeqCst);
    Ok(())
}

fn calibration_step(payload: &[u8], done: &str) -> Result<BleOutcome, String> {
    let r = if usb_is_open() {
        usb_cmd(OP_CALIBRATE, payload)?
    } else {
        ble_open()?.cmd(OP_CALIBRATE, payload)?
    };
    if r.status != 0 {
        return Err(tf("calibration status {}", &[&r.status]));
    }
    Ok(BleOutcome::Log(t(done)))
}

/// Serializes controller operations so frames never interleave.
static CONTROLLER_OP_LOCK: Mutex<()> = Mutex::new(());

/// Runs a blocking controller operation on a worker thread; UI updates
/// happen on the Slint event loop, so the UI never hits the ANR watchdog.
fn spawn_ble<F>(ui: &AppWindow, log: &Log, f: F)
where
    F: FnOnce() -> Result<BleOutcome, String> + Send + 'static,
{
    spawn_with_access(ui, log, || Ok(()), f);
}

fn spawn_with_access<F>(ui: &AppWindow, log: &Log, prepare: fn() -> Result<(), String>, f: F)
where
    F: FnOnce() -> Result<BleOutcome, String> + Send + 'static,
{
    let weak = ui.as_weak();
    let log = log.clone();
    ui.set_ble_busy(true);
    std::thread::spawn(move || {
        let access = prepare();
        let started_transport = access.is_ok();
        // Operations that must observe queued tuning edits flush them
        // inside their own worker instead of relying on lock order.
        let res = access.and_then(|()| {
            let _guard = CONTROLLER_OP_LOCK
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            run_transport(f)
        });
        let _ = slint::invoke_from_event_loop(move || {
            let Some(ui) = weak.upgrade() else { return };
            ui.set_ble_busy(false);
            match res {
                Ok(BleOutcome::Connected(b, transport, tuning, diagnostics)) => {
                    ui.set_connected(true);
                    ui.set_transport(transport.into());
                    ui.set_info_text(b.info.into());
                    ui.set_current_profile(b.profile);
                    ui.set_tuning_values(ModelRc::new(VecModel::from(
                        tuning
                            .map(|values| values.into_iter().map(i32::from).collect::<Vec<_>>())
                            .unwrap_or_default(),
                    )));
                    ui.set_diagnostics_text(diagnostics.into());
                    sync_battery(&ui);
                    *SAVED_TUNING.lock().unwrap() = tuning_from_ui(&ui);
                    let message = tf("connected ({})", &[&transport]);
                    toast(&ui, &message, false);
                    activity_log::push(&ui, &log, message, false);
                }
                Ok(BleOutcome::Profile(idx, msg, tuning, diagnostics)) => {
                    ui.set_current_profile(idx);
                    ui.set_tuning_values(ModelRc::new(VecModel::from(
                        tuning
                            .map(|values| values.into_iter().map(i32::from).collect::<Vec<_>>())
                            .unwrap_or_default(),
                    )));
                    ui.set_diagnostics_text(diagnostics.into());
                    sync_battery(&ui);
                    *SAVED_TUNING.lock().unwrap() = tuning_from_ui(&ui);
                    toast(&ui, &msg, false);
                    activity_log::push(&ui, &log, msg, false);
                }
                Ok(BleOutcome::Diagnostics(text)) => {
                    ui.set_diagnostics_text(text.clone().into());
                    sync_battery(&ui);
                    activity_log::push(&ui, &log, text, false);
                }
                Ok(BleOutcome::HostLog(text, summary, error)) => {
                    ui.set_host_log_text(text.clone().into());
                    ui.set_host_log_open(true);
                    toast(&ui, &summary, error);
                    // One multi-line entry: the activity log's copy/share
                    // actions then copy the whole host packet log at once.
                    activity_log::push(&ui, &log, text, error);
                }
                Ok(BleOutcome::Tuning(tuning, profile)) => {
                    // A stale profile's record must not overwrite the
                    // current profile's tuning view.
                    if profile.is_none_or(|p| p == ui.get_current_profile()) {
                        if let Some(values) = tuning {
                            ui.set_tuning_values(ModelRc::new(VecModel::from(
                                values.into_iter().map(i32::from).collect::<Vec<_>>(),
                            )));
                        }
                    }
                }
                Ok(BleOutcome::TuningFailed(error)) => {
                    // The flushing action was aborted and its entries
                    // parked; restore the Save bar the click hid.
                    ui.set_unsaved(true);
                    toast(&ui, &error, true);
                    activity_log::push(&ui, &log, error, true);
                }
                Ok(BleOutcome::Log(msg)) => {
                    toast(&ui, &msg, false);
                    activity_log::push(&ui, &log, msg, false);
                }
                Ok(BleOutcome::Reverted(values)) => {
                    ui.set_tuning_values(ModelRc::new(VecModel::from(
                        values.into_iter().map(i32::from).collect::<Vec<_>>(),
                    )));
                    ui.set_unsaved(false);
                    let msg = t("Changes undone");
                    toast(&ui, &msg, false);
                    activity_log::push(&ui, &log, msg, false);
                }
                Err(e) => {
                    // Refusing access to a new transport leaves an existing session usable.
                    if started_transport {
                        ui.set_connected(false);
                        ui.set_transport("".into());
                        BATTERY_PERCENT.store(-1, Ordering::Relaxed);
                        sync_battery(&ui);
                    }
                    toast(&ui, &e, true);
                    activity_log::push(&ui, &log, e, true);
                }
            }
        });
    });
}

fn run_transport<F>(f: F) -> Result<BleOutcome, String>
where
    F: FnOnce() -> Result<BleOutcome, String> + Send + 'static,
{
    // Run the blocking GATT work in an inner thread so a system-owned
    // connection (e.g. HID gamepad) cannot leave the UI stuck forever.
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        // Keep the worker attached to the JVM for the whole operation
        // (connect + discover + write/read), not just ble_open().
        let ctx = ndk_context::android_context();
        let vm = unsafe { jni::JavaVM::from_raw(ctx.vm().cast()) };
        let _ = vm.attach_current_thread(|_| Ok(()));
        // A panic here must not take the whole app down.
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f))
            .unwrap_or_else(|_| Err(t("Unexpected error while talking to the controller")));
        let _ = tx.send(result);
    });
    match rx.recv_timeout(Duration::from_secs(30)) {
        Ok(r) => r,
        Err(_) => Err(t("timeout (controller busy / connected as gamepad?)")),
    }
}

/// Cache the app classes from Java for native threads, whose `FindClass`
/// may only see system classes. btleplug resolves its helpers on this thread too.
#[no_mangle]
pub extern "system" fn Java_dev_stadia_hidconfig_platform_NativeBridge_initJavaBridge(
    mut unowned: EnvUnowned<'_>,
    bridge_class: JClass,
    usb_class: JClass,
) {
    let outcome = unowned.with_env(|env| -> jni::errors::Result<()> {
        for (cache, class) in [
            (&NATIVE_BRIDGE_CLASS, &bridge_class),
            (&USB_HID_CLASS, &usb_class),
        ] {
            if cache.get().is_some() {
                continue;
            }
            match env.new_global_ref(class) {
                Ok(class) => {
                    let _ = cache.set(class);
                }
                Err(error) => {
                    env.exception_clear();
                    eprintln!("Android JNI bridge init failed: {error}");
                }
            }
        }
        BLE_BRIDGE_READY.get_or_init(|| {
            // jni-utils and the vendored btleplug still use jni 0.19.
            let env19 = match unsafe { jni_019::JNIEnv::from_raw(env.get_raw().cast()) } {
                Ok(env19) => env19,
                Err(error) => {
                    eprintln!("Android JNI bridge init failed: {error}");
                    return false;
                }
            };
            if let Err(error) = jni_utils::init(&env19) {
                let _ = env19.exception_clear();
                eprintln!("jni-utils init failed: {error:?}");
                return false;
            }
            if let Err(error) = btleplug::platform::init(&env19) {
                let _ = env19.exception_clear();
                eprintln!("btleplug init failed: {error:?}");
                return false;
            }
            true
        });
        Ok(())
    });
    let _ = outcome.resolve::<jni::errors::LogErrorAndDefault>();
}

#[no_mangle]
fn android_main(app: slint::android::AndroidApp) {
    slint::android::init(app).expect("slint android init");

    // Kotlin resolved the choice before this thread started.
    let language_choice = SAVED_LANG.load(Ordering::Relaxed).clamp(0, 2);
    set_language_choice(language_choice);

    let ui = AppWindow::new().expect("ui");
    *UI_WEAK.lock().unwrap() = Some(ui.as_weak());
    // Slint requires a component to exist before a bundled language is selected.
    let _ = slint::select_bundled_translation(i18n::language());
    ui.set_language_index(language_choice);
    ui.set_app_version(env!("CARGO_PKG_VERSION").into());
    ui.global::<M3Theme>()
        .set_system_dark(SYSTEM_DARK.load(Ordering::Relaxed));
    ui.global::<M3Haptics>().on_perform(perform_haptic);
    ui.global::<M3Theme>()
        .set_mode(SAVED_THEME.load(Ordering::Relaxed).clamp(0, 2));
    ui.global::<M3Theme>()
        .set_use_system_colors(SAVED_ACCENT.load(Ordering::Relaxed) == 1);
    ui.on_open_github(|| open_url("https://github.com/gdlbo/stadia-plus"));
    ui.on_unlock_guide_clicked(|| {
        open_url("https://github.com/gdlbo/stadia-plus/blob/main/docs/install-firmware.md")
    });
    ui.on_unlock_acknowledged_changed(|acknowledged| {
        FUSE_ACKNOWLEDGED.store(acknowledged, Ordering::SeqCst);
    });
    ui.on_unlock_check_clicked({
        let weak = ui.as_weak();
        move || {
            let weak = weak.clone();
            std::thread::spawn(move || {
                let (text, verdict) = fuse_checks_text();
                let _ = slint::invoke_from_event_loop(move || {
                    let Some(ui) = weak.upgrade() else { return };
                    ui.set_unlock_text(text.into());
                    ui.set_unlock_verdict(verdict.into());
                    ui.set_unlock_acknowledged(FUSE_ACKNOWLEDGED.load(Ordering::SeqCst));
                });
            });
        }
    });
    ui.on_language_chosen({
        let weak = ui.as_weak();
        move |index: i32| {
            if !(0..=2).contains(&index) {
                return;
            }
            SAVED_LANG.store(index, Ordering::Relaxed);
            set_language_choice(index);
            // Apply first for instant feedback; save_pref persists the
            // choice and syncs the system per-app language, whose echo
            // Kotlin recognises and does not push back.
            save_pref("lang", index);
            let _ = slint::select_bundled_translation(i18n::language());
            let Some(ui) = weak.upgrade() else { return };
            ui.set_language_index(index);
        }
    });
    let log = SESSION_LOG.get_or_init(Log::default).clone();
    activity_log::refresh(&ui, &log);
    let profiles: Vec<SharedString> = PROFILES.iter().map(|s| (*s).into()).collect();
    ui.set_profiles(ModelRc::new(VecModel::from(profiles)));
    let input_timer = slint::Timer::default();
    let input_ui = ui.as_weak();
    let timer_log = log.clone();
    let mut applied_insets = None;
    input_timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(33),
        move || {
            let Some(ui) = input_ui.upgrade() else { return };
            push_back_enabled(&ui);
            apply_pending_destination(&ui);
            if let Some(entries) = take_expired_tuning(ui.get_ble_busy()) {
                spawn_ble(&ui, &timer_log, move || {
                    match flush_pending_tuning(entries) {
                        Ok((profile, record)) => {
                            Ok(BleOutcome::Tuning(Some(record), Some(profile)))
                        }
                        Err(error) => Ok(BleOutcome::TuningFailed(error)),
                    }
                });
            }
            // Keep the latest measurement for a new Slint window after Activity recreation.
            let system_insets = *SYSTEM_INSETS.lock().unwrap();
            if let Some([left, top, right, bottom]) =
                system_insets.filter(|_| system_insets != applied_insets)
            {
                let mut insets = ui.get_system_insets();
                insets.left = left;
                insets.top = top;
                insets.right = right;
                insets.bottom = bottom;
                ui.set_system_insets(insets);
                applied_insets = system_insets;
            }
            if ACCENTS_DIRTY.swap(false, Ordering::Relaxed) {
                let colors: Vec<slint::Color> = SYSTEM_ACCENTS
                    .lock()
                    .unwrap()
                    .iter()
                    .map(|argb| slint::Color::from_argb_encoded(*argb))
                    .collect();
                ui.global::<M3Theme>()
                    .set_system_accents(ModelRc::new(VecModel::from(colors)));
            }
            let mode = ui.global::<M3Theme>().get_mode();
            if LAST_THEME.swap(mode, Ordering::Relaxed) != mode {
                save_pref("theme", mode);
            }
            let dark = SYSTEM_DARK.load(Ordering::Relaxed);
            if ui.global::<M3Theme>().get_system_dark() != dark {
                ui.global::<M3Theme>().set_system_dark(dark);
            }
            let font_scale = f32::from_bits(FONT_SCALE.load(Ordering::Relaxed));
            if (ui.global::<M3Type>().get_font_scale() - font_scale).abs() > f32::EPSILON {
                ui.global::<M3Type>().set_font_scale(font_scale);
            }
            let axes = std::array::from_fn::<_, 6, _>(|index| {
                f32::from_bits(PAD_AXES[index].load(Ordering::Relaxed))
            });
            let buttons = PAD_BUTTONS.load(Ordering::Relaxed);
            ui.set_pad_connected(PAD_CONNECTED.load(Ordering::Relaxed));
            ui.set_pad_lx(axes[0]);
            ui.set_pad_ly(axes[1]);
            ui.set_pad_rx(axes[2]);
            ui.set_pad_ry(axes[3]);
            ui.set_pad_lt(axes[4]);
            ui.set_pad_rt(axes[5]);
            ui.set_pad_a(buttons & (1 << 0) != 0);
            ui.set_pad_b(buttons & (1 << 1) != 0);
            ui.set_pad_x(buttons & (1 << 2) != 0);
            ui.set_pad_y(buttons & (1 << 3) != 0);
            ui.set_pad_lb(buttons & (1 << 4) != 0);
            ui.set_pad_rb(buttons & (1 << 5) != 0);
            ui.set_pad_ls(buttons & (1 << 6) != 0);
            ui.set_pad_rs(buttons & (1 << 7) != 0);
            ui.set_pad_start(buttons & (1 << 8) != 0);
            ui.set_pad_back(buttons & (1 << 9) != 0);
            ui.set_pad_guide(buttons & (1 << 10) != 0);
            ui.set_pad_up(buttons & (1 << 11) != 0);
            ui.set_pad_down(buttons & (1 << 12) != 0);
            ui.set_pad_left(buttons & (1 << 13) != 0);
            ui.set_pad_right(buttons & (1 << 14) != 0);
            ui.set_pad_capture(buttons & (1 << 15) != 0);
            let names = [
                "A", "B", "X", "Y", "LB", "RB", "L3", "R3", "Start", "Back", "Guide", "Up", "Down",
                "Left", "Right", "Capture",
            ];
            let latency: [f32; 3] = std::array::from_fn(|index| {
                f32::from_bits(PAD_LATENCY[index].load(Ordering::Relaxed))
            });
            ui.set_pad_latency(
                if !PAD_CONNECTED.load(Ordering::Relaxed) {
                    String::new()
                } else if latency[2] >= 0.0 {
                    tf(
                        "Latency estimate ~{} ms · interval {} ms · data age {} ms",
                        &[
                            &format!("{:.1}", latency[2]),
                            &format!("{:.0}", latency[0]),
                            &format!("{:.0}", latency[1]),
                        ],
                    )
                } else {
                    t("Latency estimate: measuring… move a stick")
                }
                .into(),
            );
            ui.set_pad_buttons(
                names
                    .iter()
                    .enumerate()
                    .filter_map(|(index, name)| (buttons & (1 << index) != 0).then_some(*name))
                    .collect::<Vec<_>>()
                    .join(" · ")
                    .into(),
            );
        },
    );

    ui.on_connect_clicked({
        let weak = ui.as_weak();
        let log = log.clone();
        move || {
            let Some(ui) = weak.upgrade() else { return };
            // A queued edit from the previous session must not land on
            // the new one, which re-reads tuning from the controller.
            cancel_pending_tuning();
            spawn_with_access(
                &ui,
                &log,
                || usb_access("requestAccess"),
                || {
                    usb_open()?;
                    let b = usb_read_info()?;
                    let tuning = get_profile_tuning(usb_cmd, b.profile as u8);
                    let diagnostics = read_diagnostics(usb_cmd)
                        .unwrap_or_else(|e| tf("Diagnostics unavailable: {}", &[&e]));
                    Ok(BleOutcome::Connected(
                        b,
                        "USB HID",
                        tuning.ok(),
                        diagnostics,
                    ))
                },
            );
        }
    });
    ui.on_ble_connect_clicked({
        let weak = ui.as_weak();
        let log = log.clone();
        move || {
            let Some(ui) = weak.upgrade() else { return };
            cancel_pending_tuning();
            spawn_with_access(
                &ui,
                &log,
                || ble_access("requestBluetoothAccess"),
                || {
                    usb_forget()?;
                    let c = ble_open()?;
                    let b = ble_read_info(&c)?;
                    let tuning = get_profile_tuning(|op, p| c.cmd(op, p), b.profile as u8);
                    let diagnostics = read_diagnostics(|op, p| c.cmd(op, p))
                        .unwrap_or_else(|e| tf("Diagnostics unavailable: {}", &[&e]));
                    Ok(BleOutcome::Connected(b, "BLE", tuning.ok(), diagnostics))
                },
            );
        }
    });
    ui.on_profile_chosen({
        let weak = ui.as_weak();
        let log = log.clone();
        move |idx: i32| {
            let Some(ui) = weak.upgrade() else { return };
            // Queued edits belong to the profile being left; write
            // them before switching, in the same worker.
            let pending = drain_pending_tuning();
            if usb_is_open() {
                spawn_ble(&ui, &log, move || {
                    if let Err(error) = flush_tuning_first(pending) {
                        return Ok(BleOutcome::TuningFailed(error));
                    }
                    usb_set_profile(idx)
                });
            } else {
                spawn_ble(&ui, &log, move || {
                    if let Err(error) = flush_tuning_first(pending) {
                        return Ok(BleOutcome::TuningFailed(error));
                    }
                    ble_set_profile(idx)
                });
            }
        }
    });
    ui.on_save_clicked({
        let weak = ui.as_weak();
        let log = log.clone();
        move || {
            let Some(ui) = weak.upgrade() else { return };
            // Queued edits are written first, in the same worker, so
            // Save cannot persist a stale record to flash.
            let pending = drain_pending_tuning();
            // After a successful save the current values become the undo baseline.
            let mut snapshot = tuning_from_ui(&ui);
            if let Some(record) = snapshot.as_mut() {
                let profile = ui.get_current_profile();
                for entry in pending.iter().filter(|entry| entry.profile == profile) {
                    record[entry.key as usize] = entry.value as u8;
                    // Mirror the flush's trigger-high bump.
                    if entry.key == 3
                        && entry.value > entry.current_max
                        && !pending
                            .iter()
                            .any(|other| other.profile == profile && other.key == 4)
                    {
                        record[4] = entry.value as u8;
                    }
                }
            }
            let use_usb = usb_is_open();
            spawn_ble(&ui, &log, move || {
                if let Err(error) = flush_tuning_first(pending) {
                    return Ok(BleOutcome::TuningFailed(error));
                }
                let result = if use_usb {
                    usb_action(OP_SAVE, "save: OK")
                } else {
                    ble_action(OP_SAVE, "save: OK")
                };
                if result.is_ok() {
                    *SAVED_TUNING.lock().unwrap() = snapshot;
                }
                result
            });
        }
    });
    ui.on_diagnostics_clicked({
        let weak = ui.as_weak();
        let log = log.clone();
        move || {
            let Some(ui) = weak.upgrade() else { return };
            let pending = drain_pending_tuning();
            if usb_is_open() {
                spawn_ble(&ui, &log, move || {
                    if let Err(error) = flush_tuning_first(pending) {
                        return Ok(BleOutcome::TuningFailed(error));
                    }
                    read_diagnostics(usb_cmd).map(BleOutcome::Diagnostics)
                });
            } else {
                spawn_ble(&ui, &log, move || {
                    if let Err(error) = flush_tuning_first(pending) {
                        return Ok(BleOutcome::TuningFailed(error));
                    }
                    let b = ble_open()?;
                    read_diagnostics(|op, p| b.cmd(op, p)).map(BleOutcome::Diagnostics)
                });
            }
        }
    });
    ui.on_host_log_clicked({
        let weak = ui.as_weak();
        let log = log.clone();
        move || {
            let Some(ui) = weak.upgrade() else { return };
            if usb_is_open() {
                spawn_ble(&ui, &log, || host_log_with(usb_cmd, false));
            } else {
                spawn_ble(&ui, &log, || {
                    let b = ble_open()?;
                    host_log_with(|op, p| b.cmd(op, p), false)
                });
            }
        }
    });
    ui.on_clear_host_log_clicked({
        let weak = ui.as_weak();
        let log = log.clone();
        move || {
            let Some(ui) = weak.upgrade() else { return };
            if usb_is_open() {
                spawn_ble(&ui, &log, || host_log_with(usb_cmd, true));
            } else {
                spawn_ble(&ui, &log, || {
                    let b = ble_open()?;
                    host_log_with(|op, p| b.cmd(op, p), true)
                });
            }
        }
    });
    ui.on_copy_host_log({
        let weak = ui.as_weak();
        move || {
            let Some(ui) = weak.upgrade() else { return };
            let text = ui.get_host_log_text();
            if !text.is_empty() {
                copy_text(&text);
                toast(&ui, &t("Host packet log copied"), false);
            }
        }
    });
    ui.on_calibrate_clicked({
        let weak = ui.as_weak();
        let log = log.clone();
        move || {
            let Some(ui) = weak.upgrade() else { return };
            spawn_ble(&ui, &log, || {
                calibration_step(
                    &[],
                    "stick calibration completed; keep sticks centered during the operation",
                )
            });
        }
    });
    ui.on_range_calibration_clicked({
        let weak = ui.as_weak();
        let log = log.clone();
        move |step: i32| {
            let Some(ui) = weak.upgrade() else { return };
            if !(1..=3).contains(&step) {
                return;
            }
            spawn_ble(&ui, &log, move || {
                calibration_step(
                    &[step as u8],
                    match step {
                        1 => "range calibration started; roll both sticks around their edges",
                        2 => "range calibration completed; save to keep it",
                        _ => "range calibration cancelled",
                    },
                )
            });
        }
    });
    ui.on_reset_calibration_clicked({
        let weak = ui.as_weak();
        let log = log.clone();
        move || {
            let Some(ui) = weak.upgrade() else { return };
            spawn_ble(&ui, &log, || {
                calibration_step(&[5], "calibration reset; save to keep it")
            });
        }
    });
    ui.on_rumble_clicked({
        let weak = ui.as_weak();
        let log = log.clone();
        move |motor: i32| {
            let Some(ui) = weak.upgrade() else { return };
            if !(0..=2).contains(&motor) {
                return;
            }
            spawn_ble(&ui, &log, move || {
                let info = if usb_is_open() {
                    usb_cmd(OP_INFO, &[])?
                } else {
                    ble_open()?.cmd(OP_INFO, &[])?
                };
                if info.status != 0 || info.payload.len() < 8 {
                    return Err(t("firmware INFO unavailable"));
                }
                let caps = u16::from_le_bytes([info.payload[6], info.payload[7]]);
                if caps & CAP_RUMBLE == 0 {
                    return Err(t("Firmware does not support rumble tests"));
                }
                let motors: &[u8] = if motor == 2 { &[0, 1] } else { &[motor as u8] };
                for (index, m) in motors.iter().enumerate() {
                    let reply = if usb_is_open() {
                        usb_cmd(OP_TEST_RUMBLE, &[*m])?
                    } else {
                        ble_open()?.cmd(OP_TEST_RUMBLE, &[*m])?
                    };
                    if reply.status != 0 {
                        return Err(tf("rumble status {}", &[&reply.status]));
                    }
                    if motors.len() > 1 && index == 0 {
                        std::thread::sleep(std::time::Duration::from_millis(250));
                    }
                }
                Ok(BleOutcome::Log(t(match motor {
                    0 => "left rumble test sent",
                    1 => "right rumble test sent",
                    _ => "rumble test sent",
                })))
            });
        }
    });
    ui.on_tuning_changed({
        let weak = ui.as_weak();
        move |key: i32, value: i32| {
            let Some(ui) = weak.upgrade() else { return };
            let profile = ui.get_current_profile();
            // Slider/segmented keys only; button remap has its own path.
            if !(0..5).contains(&profile)
                || !(0..=7).contains(&key)
                || !(0..=u8::MAX as i32).contains(&value)
            {
                return;
            }
            // Coalesced: repeats overwrite the queued value per key and
            // the UI timer writes one batch after the debounce. Save,
            // profile switch and remap flush first, in their own worker.
            let record = tuning_from_ui(&ui);
            queue_tuning(PendingTuning {
                profile,
                key,
                value,
                current_min: record.map(|record| i32::from(record[3])).unwrap_or(0),
                current_max: record.map(|record| i32::from(record[4])).unwrap_or(100),
            });
        }
    });
    ui.on_tuning_revert({
        let weak = ui.as_weak();
        let log = log.clone();
        move || {
            let Some(ui) = weak.upgrade() else { return };
            let profile = ui.get_current_profile();
            if !(0..5).contains(&profile) {
                return;
            }
            // Undo drops still-queued edits: never written, so the
            // model the diff below reads is the controller state.
            cancel_pending_tuning();
            let Some(saved) = *SAVED_TUNING.lock().unwrap() else {
                return;
            };
            let current = tuning_from_ui(&ui);
            spawn_ble(&ui, &log, move || {
                let mut command = |op, payload: &[u8]| {
                    if usb_is_open() {
                        usb_cmd(op, payload)
                    } else {
                        ble_open()?.cmd(op, payload)
                    }
                };
                // The firmware has no "reload from flash" operation, so write back
                // every value that differs from the last read or saved state.
                let mut record = saved;
                // Android edits only the legacy keys; the extension
                // (right stick and beyond) is read-only here.
                let mut keys: Vec<usize> = (0..TUNING_LEN).collect();
                if saved[4] > saved[3] {
                    keys.sort_by_key(|&key| if key == 4 { 0 } else { 1 });
                }
                for key in keys {
                    if current.map_or(true, |c| c[key] != saved[key]) {
                        record =
                            set_profile_tuning(&mut command, profile as u8, key as u8, saved[key])?;
                    }
                }
                Ok(BleOutcome::Reverted(record))
            });
        }
    });
    ui.on_copy_log({
        let log = log.clone();
        let weak = ui.as_weak();
        move || {
            let Some(ui) = weak.upgrade() else { return };
            let text = activity_log::export_results(&ui, &log);
            if !text.is_empty() {
                copy_text(&text);
                ui.invoke_log_feedback(t("Results copied").into(), false);
            }
        }
    });
    ui.on_copy_log_entry({
        let weak = ui.as_weak();
        move |entry| {
            copy_text(&activity_log::format_entry(&entry));
            if let Some(ui) = weak.upgrade() {
                ui.invoke_log_feedback(t("Entry copied").into(), false);
            }
        }
    });
    ui.on_share_log({
        let weak = ui.as_weak();
        let log = log.clone();
        move || {
            let Some(ui) = weak.upgrade() else { return };
            let text = activity_log::export_results(&ui, &log);
            if !text.is_empty() {
                bridge_string_action("shareLog", &text);
            }
        }
    });
    ui.on_log_filter_changed({
        let weak = ui.as_weak();
        let log = log.clone();
        move || {
            if let Some(ui) = weak.upgrade() {
                activity_log::refresh(&ui, &log);
            }
        }
    });
    ui.on_tuning_reset({
        let weak = ui.as_weak();
        let log = log.clone();
        move || {
            let Some(ui) = weak.upgrade() else { return };
            let profile = ui.get_current_profile();
            if !(0..5).contains(&profile) {
                return;
            }
            // Defaults overwrite every key, queued edits included.
            cancel_pending_tuning();
            spawn_ble(&ui, &log, move || {
                let mut command = |op, payload: &[u8]| {
                    if usb_is_open() {
                        usb_cmd(op, payload)
                    } else {
                        ble_open()?.cmd(op, payload)
                    }
                };
                // Firmware defaults (a20_tuning.h): tuning keys 0..8 then identity remap.
                let defaults: [u8; 8] = [4, 0, 0, 0, 100, 100, 3, 10];
                let mut record = None;
                for (key, value) in defaults.iter().enumerate() {
                    record = Some(set_profile_tuning(
                        &mut command,
                        profile as u8,
                        key as u8,
                        *value,
                    )?);
                }
                for button in 0..17u8 {
                    record = Some(set_profile_tuning(
                        &mut command,
                        profile as u8,
                        button + 8,
                        button,
                    )?);
                }
                let record = record.ok_or_else(|| t("firmware INFO unavailable"))?;
                Ok(BleOutcome::Tuning(Some(record), Some(profile)))
            });
        }
    });
    ui.on_remap_changed({
        let weak = ui.as_weak();
        let log = log.clone();
        move |button: i32, target: i32| {
            let Some(ui) = weak.upgrade() else { return };
            let profile = ui.get_current_profile();
            if !(0..5).contains(&profile)
                || !(0..17).contains(&target)
                || !(0..17).contains(&button)
            {
                return;
            }
            // Queued slider edits land first, so the confirmed record
            // returned here includes them.
            let pending = drain_pending_tuning();
            spawn_ble(&ui, &log, move || {
                if let Err(error) = flush_tuning_first(pending) {
                    return Ok(BleOutcome::TuningFailed(error));
                }
                let mut command = |op, payload: &[u8]| {
                    if usb_is_open() {
                        usb_cmd(op, payload)
                    } else {
                        ble_open()?.cmd(op, payload)
                    }
                };
                let record = set_profile_tuning(
                    &mut command,
                    profile as u8,
                    (button + 8) as u8,
                    target as u8,
                )?;
                Ok(BleOutcome::Tuning(Some(record), Some(profile)))
            });
        }
    });
    ui.on_reset_clicked({
        let weak = ui.as_weak();
        let log = log.clone();
        move || {
            let Some(ui) = weak.upgrade() else { return };
            cancel_pending_tuning();
            if usb_is_open() {
                spawn_ble(&ui, &log, || usb_action(OP_RESET, "reset: OK"));
            } else {
                spawn_ble(&ui, &log, || ble_action(OP_RESET, "reset: OK"));
            }
        }
    });
    ui.on_sdp_clicked({
        let weak = ui.as_weak();
        let log = log.clone();
        move || {
            let Some(ui) = weak.upgrade() else { return };
            // Minimum charge before entering update mode for flashing.
            // Unknown (-1, no telemetry) only warns via the dialog text:
            // SDP is also the recovery path and must stay reachable.
            let percent = BATTERY_PERCENT.load(Ordering::Relaxed);
            if percent >= 0
                && stadia_core::fuse_checks::flash_battery_check(Some(percent as u8))
                    != stadia_core::fuse_checks::FlashBatteryVerdict::Ok
            {
                toast(
                    &ui,
                    &tf(
                        "Battery {}% is below {}%: charge the controller before flashing",
                        &[
                            &percent,
                            &stadia_core::fuse_checks::MIN_FLASH_BATTERY_PERCENT,
                        ],
                    ),
                    true,
                );
                return;
            }
            // A queued unsaved edit must not race the reboot.
            cancel_pending_tuning();
            if usb_is_open() {
                spawn_ble(&ui, &log, || usb_action(OP_SDP, "reboot to SDP"));
            } else {
                spawn_ble(&ui, &log, || ble_action(OP_SDP, "reboot to SDP"));
            }
        }
    });

    ui.on_clear_log_clicked({
        let weak = ui.as_weak();
        let log = log.clone();
        move || {
            let Some(ui) = weak.upgrade() else { return };
            log.lock().unwrap().clear();
            activity_log::refresh(&ui, &log);
            ui.invoke_log_feedback(t("Log cleared").into(), false);
        }
    });

    ui.run().expect("ui run");
}

#[cfg(test)]
mod tests {
    use super::*;
    use stadia_core::protocol::{key, DEFAULT_RECORD, DEFAULT_TUNING, LEGACY_RECORD_LEN};
    use std::cell::RefCell;
    use std::rc::Rc;

    fn reply(op: u8, payload: Vec<u8>, status: u8) -> Rsp {
        Rsp {
            op,
            payload,
            status,
            tag: 0,
        }
    }

    /// INFO with the per-profile tuning flag (payload[5] bit 0x10).
    fn info_reply() -> Rsp {
        reply(OP_INFO, vec![1, 2, 0, 0, 5, 0x10, 0, 0], 0)
    }

    fn record_with_right(profile: u8) -> (TuningRecord, Vec<u8>) {
        let mut record = DEFAULT_RECORD;
        record[key::DEADZONE] = 5;
        record[key::RIGHT_DEADZONE] = 20;
        record[key::RIGHT_CURVE] = 2;
        let mut payload = vec![profile, LEGACY_RECORD_LEN as u8];
        payload.extend_from_slice(&record[..LEGACY_RECORD_LEN]);
        (record, payload)
    }

    #[test]
    fn tuning_load_reads_right_stick_keys_from_record() {
        let ops = Rc::new(RefCell::new(Vec::new()));
        let seen = ops.clone();
        let (_, payload) = record_with_right(2);
        let record = get_profile_tuning(
            move |op, args| {
                seen.borrow_mut().push(op);
                Ok(match op {
                    OP_INFO => info_reply(),
                    OP_GET_PROFILE_RECORD => {
                        assert_eq!(args, [2]);
                        reply(op, payload.clone(), 0)
                    }
                    other => panic!("unexpected op {other:#x}"),
                })
            },
            2,
        )
        .unwrap();
        assert_eq!(*ops.borrow(), [OP_INFO, OP_GET_PROFILE_RECORD]);
        assert_eq!(record[key::DEADZONE], 5);
        assert_eq!(record[key::RIGHT_DEADZONE], 20);
        assert_eq!(record[key::RIGHT_CURVE], 2);
    }

    #[test]
    fn tuning_load_falls_back_to_legacy_keys() {
        let ops = Rc::new(RefCell::new(Vec::new()));
        let seen = ops.clone();
        let mut legacy = DEFAULT_TUNING;
        legacy[key::DEADZONE] = 12;
        legacy[key::CURVE] = 1;
        let record = get_profile_tuning(
            move |op, _args| {
                seen.borrow_mut().push(op);
                Ok(match op {
                    OP_INFO => info_reply(),
                    // Old firmware: no record op.
                    OP_GET_PROFILE_RECORD => reply(op, Vec::new(), 3),
                    OP_GET_PROFILE_TUNING => {
                        let mut payload = vec![2];
                        payload.extend_from_slice(&legacy);
                        reply(op, payload, 0)
                    }
                    other => panic!("unexpected op {other:#x}"),
                })
            },
            2,
        )
        .unwrap();
        assert_eq!(
            *ops.borrow(),
            [OP_INFO, OP_GET_PROFILE_RECORD, OP_GET_PROFILE_TUNING]
        );
        // No extension on the wire: the right stick inherits 1/2.
        assert_eq!(record[key::RIGHT_DEADZONE], 12);
        assert_eq!(record[key::RIGHT_CURVE], 1);
    }

    #[test]
    fn tuning_write_keeps_right_stick_keys() {
        let (_, payload) = record_with_right(2);
        let record = set_profile_tuning(
            move |op, _args| {
                Ok(match op {
                    OP_INFO => info_reply(),
                    OP_SET_PROFILE_TUNING => {
                        let mut confirmation = vec![2];
                        confirmation.extend_from_slice(&DEFAULT_TUNING);
                        reply(op, confirmation, 0)
                    }
                    OP_GET_PROFILE_RECORD => reply(op, payload.clone(), 0),
                    other => panic!("unexpected op {other:#x}"),
                })
            },
            2,
            key::DEADZONE as u8,
            5,
        )
        .unwrap();
        assert_eq!(record[key::RIGHT_DEADZONE], 20);
        assert_eq!(record[key::RIGHT_CURVE], 2);
    }
}
