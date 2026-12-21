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
