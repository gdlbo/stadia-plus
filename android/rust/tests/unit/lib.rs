#[test]
fn catalogs_have_msgid_parity() {
    const EN: &str = include_str!("../../locales/en/LC_MESSAGES/stadia_hid_config_android.po");
    const RU: &str = include_str!("../../locales/ru/LC_MESSAGES/stadia_hid_config_android.po");
    const ZH: &str = include_str!("../../locales/zh_CN/LC_MESSAGES/stadia_hid_config_android.po");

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
            assert_eq!(
                text.matches("{}").count(),
                en_id.matches("{}").count(),
                "{name} placeholders in {en_id}"
            );
        }
    }
}
