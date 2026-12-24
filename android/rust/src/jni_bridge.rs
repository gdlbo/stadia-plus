use std::sync::atomic::Ordering;
use std::sync::OnceLock;

use jni::objects::{Global, JByteArray, JClass, JIntArray, JObjectArray, JString};
use jni::{jni_sig, jni_str, Env, EnvUnowned};

use crate::{
    flasher, i18n, AppWindow, ACCENTS_DIRTY, BACK_ENABLED_PUSHED, BACK_PUSH_ERROR_LOGGED,
    BACK_PUSH_TICKS, BONDED_ADDR, FONT_SCALE, LAST_LANGUAGE_UI, PAD_AXES, PAD_BUTTONS,
    PAD_CONNECTED, PAD_DIRTY, PAD_LATENCY, PENDING_DESTINATION, PENDING_USB_AUTOCONNECT,
    SAVED_ACCENT, SAVED_LANG, SAVED_THEME, SYSTEM_ACCENTS, SYSTEM_DARK, UI_WEAK,
};

pub(crate) static NATIVE_BRIDGE_CLASS: OnceLock<Global<JClass<'static>>> = OnceLock::new();
pub(crate) static USB_HID_CLASS: OnceLock<Global<JClass<'static>>> = OnceLock::new();
pub(crate) static BLE_BRIDGE_READY: OnceLock<bool> = OnceLock::new();

pub(crate) fn with_java_class<T>(
    class: &OnceLock<Global<JClass<'static>>>,
    call: impl FnOnce(&mut Env, &JClass) -> jni::errors::Result<T>,
) -> Result<T, String> {
    let class = class.get().ok_or("Android JNI bridge is not initialized")?;
    let ctx = ndk_context::android_context();
    let vm = unsafe { jni::JavaVM::from_raw(ctx.vm().cast()) };
    vm.attach_current_thread(|env| call(env, class))
        .map_err(|error| format!("Android JNI: {error}"))
}

/// Attach this thread to the JVM for its lifetime. btleplug attaches on
/// each JNI entry itself; this keeps the thread attached between calls.
pub(crate) fn attach_jvm_thread() {
    let ctx = ndk_context::android_context();
    let vm = unsafe { jni::JavaVM::from_raw(ctx.vm().cast()) };
    let _ = vm.attach_current_thread(|_| Ok::<(), jni::errors::Error>(()));
}

pub(crate) fn jni_describe_pending() {
    let ctx = ndk_context::android_context();
    let vm = unsafe { jni::JavaVM::from_raw(ctx.vm().cast()) };
    // Ignore policy: the pending exception is what this call describes
    // and clears, so it must still be pending inside the closure.
    let _ = vm.attach_current_thread_with_config(
        || jni::AttachConfig::new().exceptions_policy(jni::AttachmentExceptionPolicy::Ignore),
        None,
        |env| {
            if env.exception_check() {
                env.exception_describe();
                env.exception_clear();
            }
            Ok::<(), jni::errors::Error>(())
        },
    );
}

pub(crate) fn java_status(
    class: &OnceLock<Global<JClass<'static>>>,
    method: &str,
) -> Result<Option<String>, String> {
    let method = jni::strings::JNIString::new(method);
    with_java_class(class, |env, class| {
        let status = env
            .call_static_method(class, method, jni_sig!("()Ljava/lang/String;"), &[])?
            .l()?;
        if status.is_null() {
            return Ok(None);
        }
        Ok(Some(env.cast_local::<JString>(status)?.try_to_string(env)?))
    })
}

pub(crate) fn open_url(url: &str) {
    bridge_string_action("openUrl", url);
}

pub(crate) fn local_timestamp() -> Result<String, String> {
    with_java_class(&NATIVE_BRIDGE_CLASS, |env, class| {
        let time = env
            .call_static_method(
                class,
                jni_str!("timestamp"),
                jni_sig!("()Ljava/lang/String;"),
                &[],
            )?
            .l()?;
        env.cast_local::<JString>(time)?.try_to_string(env)
    })
}

pub(crate) fn save_pref(key: &str, value: i32) {
    if let Err(error) = with_java_class(&NATIVE_BRIDGE_CLASS, |env, class| {
        let key = env.new_string(key)?;
        env.call_static_method(
            class,
            jni_str!("savePref"),
            jni_sig!("(Ljava/lang/String;I)V"),
            &[(&key).into(), value.into()],
        )?;
        Ok(())
    }) {
        eprintln!("Cannot save Android UI preference {key}: {error}");
    }
}

pub(crate) fn copy_text(text: &str) {
    bridge_string_action("copyText", text);
}

pub(crate) fn paste_text() -> String {
    java_status(&NATIVE_BRIDGE_CLASS, "pasteText")
        .ok()
        .flatten()
        .unwrap_or_default()
}

pub(crate) fn pick_firmware_file() {
    let _ = with_java_class(&NATIVE_BRIDGE_CLASS, |env, class| {
        env.call_static_method(class, jni_str!("pickFirmwareFile"), jni_sig!("()V"), &[])?;
        Ok(())
    });
}

pub(crate) fn pick_flashloader_files(slot: i32) {
    let _ = with_java_class(&NATIVE_BRIDGE_CLASS, |env, class| {
        env.call_static_method(
            class,
            jni_str!("pickFlashloaderFiles"),
            jni_sig!("(I)V"),
            &[slot.into()],
        )?;
        Ok(())
    });
}

pub(crate) fn bridge_string_action(method: &str, value: &str) {
    let method_name = jni::strings::JNIString::new(method);
    if let Err(error) = with_java_class(&NATIVE_BRIDGE_CLASS, |env, class| {
        let value = env.new_string(value)?;
        env.call_static_method(
            class,
            method_name,
            jni_sig!("(Ljava/lang/String;)V"),
            &[(&value).into()],
        )?;
        Ok(())
    }) {
        eprintln!("Android bridge {method}: {error}");
    }
}

/// Plays semantic haptic feedback. Kinds: 0 tick, 1 confirm, 2 segment
/// switch, 3 toggle on, 4 toggle off, 5 reject, 6 gesture threshold.
pub(crate) fn perform_haptic(kind: i32) {
    if let Err(error) = with_java_class(&NATIVE_BRIDGE_CLASS, |env, class| {
        env.call_static_method(class, jni_str!("haptic"), jni_sig!("(I)V"), &[kind.into()])?;
        Ok(())
    }) {
        eprintln!("Android haptic feedback: {error}");
    }
}

/// Tells Kotlin whether Back has an in-app destination; it registers
/// its callback only then, so at the root Back exits the app.
pub(crate) fn push_back_enabled(ui: &AppWindow) {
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
        env.call_static_method(
            class,
            jni_str!("setBackEnabled"),
            jni_sig!("(I)V"),
            &[enabled.into()],
        )?;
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

/// Applies a language choice: 0 = English, 1 = Russian,
/// 2 = Simplified Chinese. Kotlin resolves the first-start device
/// language before pushing, so there is no Auto choice here.
pub(crate) fn set_language_choice(choice: i32) {
    match choice {
        1 => i18n::set_language("ru"),
        2 => i18n::set_language("zh"),
        _ => i18n::set_language("en"),
    }
}

#[no_mangle]
pub extern "system" fn Java_dev_stadia_hidconfig_platform_NativeBridge_usbDeviceAttached(
    _env: EnvUnowned,
    _class: JClass,
) {
    PENDING_USB_AUTOCONNECT.store(true, Ordering::Relaxed);
}

#[no_mangle]
pub extern "system" fn Java_dev_stadia_hidconfig_platform_NativeBridge_setSystemDark(
    _env: EnvUnowned,
    _class: JClass,
    dark: jni::sys::jboolean,
) {
    SYSTEM_DARK.store(dark, Ordering::Relaxed);
}

/// Material You accent palette from the Android bridge: exactly 40
/// colours (accent pairs, then neutral1/neutral2 ramps; see theme.slint).
#[no_mangle]
pub extern "system" fn Java_dev_stadia_hidconfig_platform_NativeBridge_setSystemAccents(
    mut env: EnvUnowned,
    _class: JClass,
    colors: JIntArray,
) {
    env.with_env(|env| -> jni::errors::Result<()> {
        if colors.len(env)? != 40 {
            return Ok(());
        }
        let mut buf = [0i32; 40];
        colors.get_region(env, 0, &mut buf)?;
        *SYSTEM_ACCENTS.lock().unwrap() = buf.iter().map(|v| *v as u32).collect();
        ACCENTS_DIRTY.store(true, Ordering::Relaxed);
        Ok(())
    })
    .resolve::<jni::errors::LogErrorAndDefault>();
}

#[no_mangle]
pub extern "system" fn Java_dev_stadia_hidconfig_platform_NativeBridge_setFontScale(
    _env: EnvUnowned,
    _class: JClass,
    scale: jni::sys::jfloat,
) {
    FONT_SCALE.store(scale.clamp(0.85, 1.75).to_bits(), Ordering::Relaxed);
}

#[no_mangle]
pub extern "system" fn Java_dev_stadia_hidconfig_platform_NativeBridge_setSavedPrefs(
    _env: EnvUnowned,
    _class: JClass,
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
    mut env: EnvUnowned,
    _class: JClass,
    addr: JString,
) {
    env.with_env(|env| -> jni::errors::Result<()> {
        let s = addr.try_to_string(env)?;
        *BONDED_ADDR.lock().unwrap() = if s.is_empty() { None } else { Some(s) };
        Ok(())
    })
    .resolve::<jni::errors::LogErrorAndDefault>();
}

#[no_mangle]
pub extern "system" fn Java_dev_stadia_hidconfig_platform_NativeBridge_updateGamepad(
    _env: EnvUnowned,
    _class: JClass,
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
    PAD_CONNECTED.store(connected, Ordering::Relaxed);
    for (slot, value) in PAD_LATENCY.iter().zip([interval_ms, age_ms, estimate_ms]) {
        slot.store(value.to_bits(), Ordering::Relaxed);
    }
    PAD_DIRTY.store(true, Ordering::Relaxed);
}

/// Back pressed with an in-app destination (Android 13+ callback);
/// closes the topmost layer. Below 13 the UI gets Key.Back instead.
#[no_mangle]
pub extern "system" fn Java_dev_stadia_hidconfig_platform_NativeBridge_backPressed(
    _env: EnvUnowned,
    _class: JClass,
) {
    let weak = UI_WEAK.lock().unwrap().clone();
    if let Some(weak) = weak {
        let _ = weak.upgrade_in_event_loop(|ui| {
            ui.invoke_commit_back();
        });
    }
}

#[no_mangle]
pub extern "system" fn Java_dev_stadia_hidconfig_platform_NativeBridge_backGestureStart(
    _env: EnvUnowned,
    _class: JClass,
    edge: jni::sys::jint,
) {
    let weak = UI_WEAK.lock().unwrap().clone();
    if let Some(weak) = weak {
        let _ = weak.upgrade_in_event_loop(move |ui| {
            ui.invoke_start_back_gesture(edge);
        });
    }
}

#[no_mangle]
pub extern "system" fn Java_dev_stadia_hidconfig_platform_NativeBridge_backGestureProgress(
    _env: EnvUnowned,
    _class: JClass,
    progress: f32,
    edge: jni::sys::jint,
) {
    let clamped = progress.clamp(0.0, 1.0);
    let weak = UI_WEAK.lock().unwrap().clone();
    if let Some(weak) = weak {
        let _ = weak.upgrade_in_event_loop(move |ui| {
            ui.invoke_update_back_gesture(clamped, edge);
        });
    }
}

#[no_mangle]
pub extern "system" fn Java_dev_stadia_hidconfig_platform_NativeBridge_backGestureCancel(
    _env: EnvUnowned,
    _class: JClass,
) {
    let weak = UI_WEAK.lock().unwrap().clone();
    if let Some(weak) = weak {
        let _ = weak.upgrade_in_event_loop(|ui| {
            ui.invoke_cancel_back_gesture();
        });
    }
}

/// Live language switch from Kotlin (system per-app language picker).
/// Locale is in configChanges, so the activity is not recreated and
/// the startup statics are not re-read. Does not save_pref: Kotlin
/// already mirrored the choice, writing it back would echo into
/// LocaleManager.
#[no_mangle]
pub extern "system" fn Java_dev_stadia_hidconfig_platform_NativeBridge_applyLanguageChoice(
    _env: EnvUnowned,
    _class: JClass,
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
            LAST_LANGUAGE_UI.store(choice, Ordering::Relaxed);
            ui.set_language_index(choice);
        });
    }
}

#[no_mangle]
pub extern "system" fn Java_dev_stadia_hidconfig_platform_NativeBridge_openDestination(
    _env: EnvUnowned,
    _class: JClass,
    destination: jni::sys::jint,
) {
    if (0..=2).contains(&destination) {
        PENDING_DESTINATION.store(destination, Ordering::Relaxed);
    }
}

#[no_mangle]
pub extern "system" fn Java_dev_stadia_hidconfig_platform_NativeBridge_firmwareFilesPicked(
    mut env: EnvUnowned,
    _class: JClass,
    names: JObjectArray<JString>,
    files: JObjectArray<JByteArray>,
) {
    let parsed = env
        .with_env(|env| {
            (0..names.len(env)?.min(files.len(env)?))
                .map(|index| {
                    let name = names.get_element(env, index)?.try_to_string(env)?;
                    let bytes = files.get_element(env, index)?;
                    Ok((name, env.convert_byte_array(&bytes)?))
                })
                .collect::<jni::errors::Result<Vec<_>>>()
        })
        .resolve::<jni::errors::LogErrorAndDefault>();
    flasher::handle_picked_update_files(parsed);
}

#[no_mangle]
pub extern "system" fn Java_dev_stadia_hidconfig_platform_NativeBridge_canDropFirmwareFiles(
    _env: EnvUnowned,
    _class: JClass,
) -> jni::sys::jboolean {
    (flasher::FIRMWARE_PAGE_OPEN.load(Ordering::Relaxed)
        && !flasher::FLASH_BUSY.load(Ordering::SeqCst)) as jni::sys::jboolean
}

#[no_mangle]
pub extern "system" fn Java_dev_stadia_hidconfig_platform_NativeBridge_flashloaderFilePicked(
    mut env: EnvUnowned,
    _class: JClass,
    slot: jni::sys::jint,
    name: JString,
    bytes: JByteArray,
) {
    let parsed = env
        .with_env(|env| -> jni::errors::Result<(String, Vec<u8>)> {
            let filename = name.try_to_string(env)?;
            let raw = env.convert_byte_array(&bytes)?;
            Ok((filename, raw))
        })
        .resolve::<jni::errors::LogErrorAndDefault>();
    flasher::handle_picked_flashloader(slot, parsed.0, parsed.1);
}

/// Cache the app classes from Java for native threads, whose `FindClass`
/// may only see system classes. btleplug resolves its helpers on this thread too.
#[no_mangle]
pub extern "system" fn Java_dev_stadia_hidconfig_platform_NativeBridge_initJavaBridge(
    mut env: EnvUnowned,
    bridge_class: JClass,
    usb_class: JClass,
) {
    env.with_env(|env| -> jni::errors::Result<()> {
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
        // btleplug's init also registers its vendored jni-utils helpers.
        BLE_BRIDGE_READY.get_or_init(|| match btleplug::platform::init(env) {
            Ok(()) => true,
            Err(error) => {
                env.exception_clear();
                eprintln!("btleplug init failed: {error:?}");
                false
            }
        });
        Ok(())
    })
    .resolve::<jni::errors::LogErrorAndDefault>();
}
