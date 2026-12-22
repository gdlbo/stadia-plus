//! Android localization: the shared runtime in `stadia-core` plus this app's
//! Russian catalog (the same `.po` file Slint bundles for `@tr` strings).

pub use stadia_core::i18n::{language, language_index, t, tf};

const RU_CATALOG_PO: &str = include_str!("../locales/ru/LC_MESSAGES/stadia_hid_config_android.po");
const ZH_CATALOG_PO: &str = include_str!("../locales/zh/LC_MESSAGES/stadia_hid_config_android.po");

fn register() {
    stadia_core::i18n::register_catalog(RU_CATALOG_PO);
    stadia_core::i18n::register_catalog(ZH_CATALOG_PO);
}

#[allow(dead_code)]
pub fn init() {
    register();
    stadia_core::i18n::init();
}

pub fn set_language(code: &str) {
    register();
    stadia_core::i18n::set_language(code);
}
