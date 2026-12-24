use super::*;

#[test]
fn log_filter_matches_case_insensitively_without_reordering() {
    let source = ModelRc::new(VecModel::from(vec![
        SharedString::from("[12:00] BLE ready"),
        SharedString::from("[11:59] Settings saved"),
        SharedString::from("[11:58] Ble scanning"),
    ]));
    let filtered = filter_log(source.clone(), " bLe ".into());
    assert_eq!(
        filtered.iter().collect::<Vec<_>>(),
        vec![
            SharedString::from("[12:00] BLE ready"),
            SharedString::from("[11:58] Ble scanning"),
        ]
    );
    assert_eq!(filter_log(source.clone(), "none".into()).row_count(), 0);
    assert_eq!(filter_log(source, " ".into()).row_count(), 3);
}
