use super::*;
use std::sync::{Mutex, MutexGuard};

// Language is process-global, so language-sensitive tests share a lock.
fn test_language_guard() -> MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    let guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    set_language("en");
    guard
}

#[test]
fn parse_po_reads_simple_and_multiline_entries() {
    let po = "\
# comment
msgid \"\"
msgstr \"Content-Type: text/plain; charset=UTF-8\\n\"

msgid \"Connected\"
msgstr \"Подключено\"

msgid \"First line\\n\"
\"second line\"
msgstr \"Первая строка\\n\"
\"вторая строка\"

msgid \"Quote \\\" and tab\\t here\"
msgstr \"Кавычка \\\" и табуляция\\t здесь\"
";
    let catalog = parse_po(po);
    assert_eq!(catalog.len(), 3);
    assert_eq!(catalog["Connected"], "Подключено");
    assert_eq!(
        catalog["First line\nsecond line"],
        "Первая строка\nвторая строка"
    );
    assert_eq!(
        catalog["Quote \" and tab\t here"],
        "Кавычка \" и табуляция\t здесь"
    );
}

#[test]
fn parse_po_skips_untranslated_plural_and_obsolete_entries() {
    let po = "\
msgid \"Untranslated\"
msgstr \"\"

msgid \"One thing\"
msgid_plural \"Many things\"
msgstr[0] \"Одна вещь\"
msgstr[1] \"Много вещей\"

#~ msgid \"Old string\"
#~ msgstr \"Старая строка\"

msgid \"Kept\"
msgstr \"Сохранено\"
";
    let catalog = parse_po(po);
    assert_eq!(catalog.len(), 1);
    assert_eq!(catalog["Kept"], "Сохранено");
}

#[test]
fn tf_substitutes_placeholders_in_order() {
    let _guard = test_language_guard();
    assert_eq!(tf("Profile {} of {}", &[&2, &5]), "Profile 2 of 5");
    assert_eq!(tf("No placeholders", &[&1]), "No placeholders");
    // Missing arguments leave the placeholder visible instead of panicking.
    assert_eq!(tf("{} and {}", &[&"only"]), "only and {}");
    // Substituted values are not rescanned for placeholders.
    assert_eq!(tf("Value: {}", &[&"{}"]), "Value: {}");
}

#[test]
fn unknown_messages_fall_back_to_the_msgid() {
    let _guard = test_language_guard();
    set_language("ru");
    assert_eq!(language(), "ru");
    assert_eq!(language_index(), 1);
    assert_eq!(
        t("This string is not in the catalog"),
        "This string is not in the catalog"
    );
    set_language("en_US.UTF-8");
    assert_eq!(language(), "en");
    assert_eq!(language_index(), 0);
    assert_eq!(t("Connected"), "Connected");
}

#[test]
fn chinese_codes_select_simplified_chinese() {
    let _guard = test_language_guard();
    for code in ["zh", "zh_CN", "zh_CN.UTF-8", "zh-Hans-CN", "ZH-cn"] {
        set_language(code);
        // The code doubles as the Slint bundled-translation folder name.
        assert_eq!(language(), "zh_CN", "{code}");
        assert_eq!(language_index(), 2, "{code}");
    }
    set_language("de_DE.UTF-8");
    assert_eq!(language(), "en");
    assert_eq!(language_index(), 0);
}

#[test]
fn language_for_index_inverts_language_index() {
    let _guard = test_language_guard();
    for (index, code) in [(0, "en"), (1, "ru"), (2, "zh_CN")] {
        assert_eq!(language_for_index(index), code);
        set_language(language_for_index(index));
        assert_eq!(language_index(), index);
        assert_eq!(language(), code);
    }
    assert_eq!(language_for_index(3), "en");
    assert_eq!(language_for_index(-1), "en");
}

#[test]
fn registered_catalogs_translate_per_language() {
    let _guard = test_language_guard();
    register_catalog("msgid \"Connected\"\nmsgstr \"Подключено\"\n");
    register_catalog_for(
        "zh_CN",
        "msgid \"Connected\"\nmsgstr \"已连接\"\n\nmsgid \"Profile {} of {}\"\nmsgstr \"模式 {} / {}\"\n",
    );
    set_language("ru");
    assert_eq!(t("Connected"), "Подключено");
    set_language("zh_CN");
    assert_eq!(t("Connected"), "已连接");
    assert_eq!(tf("Profile {} of {}", &[&2, &5]), "模式 2 / 5");
    assert_eq!(
        t("This string is not in the catalog"),
        "This string is not in the catalog"
    );
    set_language("en");
    assert_eq!(t("Connected"), "Connected");
}
