pub(crate) fn test_language_guard() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    super::register();
    let guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    stadia_core::i18n::set_language("en");
    guard
}
