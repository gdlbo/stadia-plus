//! Desktop localization: the shared runtime in `stadia-core` plus this app's
//! catalogs (the same `.po` files Slint bundles for `@tr` strings).

pub use stadia_core::i18n::{language, language_for_index, language_index, t, tf};

const RU_CATALOG_PO: &str = include_str!("../locales/ru/LC_MESSAGES/stadia-hid-config.po");
const ZH_CATALOG_PO: &str = include_str!("../locales/zh_CN/LC_MESSAGES/stadia-hid-config.po");

fn register() {
    stadia_core::i18n::register_catalog_for("ru", RU_CATALOG_PO);
    stadia_core::i18n::register_catalog_for("zh_CN", ZH_CATALOG_PO);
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

#[cfg(all(test, feature = "gui"))]
#[path = "../tests/unit/i18n.rs"]
mod tests;

#[cfg(all(test, feature = "gui"))]
pub(crate) use tests::test_language_guard;
