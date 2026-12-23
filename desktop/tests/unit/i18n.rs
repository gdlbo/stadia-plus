pub(crate) fn test_language_guard() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    super::register();
    let guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    stadia_core::i18n::set_language("en");
    guard
}

#[test]
fn chinese_catalog_translates_rust_strings() {
    let _guard = test_language_guard();
    super::set_language("zh_CN.UTF-8");
    assert_eq!(super::language(), "zh_CN");
    assert_eq!(super::language_index(), 2);
    assert_eq!(super::t("Settings"), "设置");
    assert_eq!(super::t("Language"), "语言");
    assert_eq!(super::tf("Version {}.{}", &[&1, &2]), "版本 1.2");
    super::set_language(super::language_for_index(1));
    assert_eq!(super::language(), "ru");
    assert_eq!(super::t("Settings"), "Настройки");
    super::set_language(super::language_for_index(0));
    assert_eq!(super::t("Settings"), "Settings");
}

/// Every catalog carries the same msgids in the same order, Russian and
/// Chinese translate all of them, and `{}` placeholders survive.
#[test]
fn catalogs_have_msgid_parity() {
    const EN: &str = include_str!("../../locales/en/LC_MESSAGES/stadia-hid-config.po");
    const RU: &str = include_str!("../../locales/ru/LC_MESSAGES/stadia-hid-config.po");
    const ZH: &str = include_str!("../../locales/zh_CN/LC_MESSAGES/stadia-hid-config.po");

    fn entries(po: &str) -> Vec<(&str, &str)> {
        let mut entries = Vec::new();
        let mut msgid = None;
        for line in po.lines() {
            if let Some(rest) = line.strip_prefix("msgid ") {
                msgid = Some(rest);
            } else if let Some(rest) = line.strip_prefix("msgstr ") {
                entries.push((msgid.take().expect("msgstr without msgid"), rest));
            }
        }
        entries
    }

    let en = entries(EN);
    for (name, po) in [("ru", RU), ("zh_CN", ZH)] {
        let catalog = entries(po);
        assert_eq!(catalog.len(), en.len(), "{name} entry count");
        for ((en_id, _), (id, text)) in en.iter().zip(&catalog) {
            assert_eq!(id, en_id, "{name} msgid order");
            if *en_id != "\"\"" {
                assert_ne!(*text, "\"\"", "{name} untranslated {en_id}");
            }
            assert_eq!(
                text.matches("{}").count(),
                en_id.matches("{}").count(),
                "{name} placeholders in {en_id}"
            );
        }
    }
}
