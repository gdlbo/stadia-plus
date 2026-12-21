//! Desktop localization: the shared runtime in `stadia-core` plus this app's
//! Russian catalog (the same `.po` file Slint bundles for `@tr` strings).

pub use stadia_core::i18n::{language, language_index, t, tf};

const RU_CATALOG_PO: &str = include_str!("../locales/ru/LC_MESSAGES/stadia-hid-config.po");

fn register() {
    stadia_core::i18n::register_catalog(RU_CATALOG_PO);
}

/// Pick the initial language from the environment (see `stadia-core`).
pub fn init() {
    register();
    stadia_core::i18n::init();
}

pub fn set_language(code: &str) {
    register();
    stadia_core::i18n::set_language(code);
}

#[cfg(test)]
pub(crate) fn test_language_guard() -> std::sync::MutexGuard<'static, ()> {
    register();
    stadia_core::i18n::test_language_guard()
}
