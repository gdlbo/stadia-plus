use super::*;

#[test]
fn xbox_usb_without_a_settings_target_uses_the_ble_settings_channel() {
    assert!(should_fallback_to_ble(None, true));
    assert!(!should_fallback_to_ble(None, false));

    let explicit_usb = TargetId::Usb(std::ffi::CString::new("usb-path").unwrap());
    assert!(!should_fallback_to_ble(Some(&explicit_usb), true));

    let explicit_ble = TargetId::Ble("ble-id".into());
    assert!(!should_fallback_to_ble(Some(&explicit_ble), true));
}

#[test]
fn profile_change_avoids_redundant_ble_retry() {
    assert!(!should_retry_ble_after_profile_change(true, None, false));
    assert!(!should_retry_ble_after_profile_change(true, None, true));
    assert!(should_retry_ble_after_profile_change(false, None, false));
    assert!(!should_retry_ble_after_profile_change(false, None, true));
}

#[test]
fn slider_values_coalesce_without_reordering_save() {
    let (send, receive) = mpsc::channel();
    send.send(Request::Tune(0, 2)).unwrap();
    send.send(Request::Tune(1, 10)).unwrap();
    send.send(Request::Tune(0, 4)).unwrap();
    send.send(Request::Save).unwrap();
    send.send(Request::Tune(0, 3)).unwrap();
    let (changes, pending) = drain_tuning(&receive, (0, 1));
    assert_eq!(changes, [(1, 10), (0, 4)]);
    assert!(matches!(pending, Some(Request::Save)));
    assert!(matches!(receive.try_recv(), Ok(Request::Tune(0, 3))));
}

#[test]
fn every_post_check_verdict_has_its_own_result_text() {
    let texts = [
        PostCheck::ConfirmedUnlocked,
        PostCheck::StillLocked,
        PostCheck::UnknownState,
        PostCheck::NotReconnectedInSdp,
        PostCheck::DifferentController,
    ]
    .map(fuse_post_check_text);
    assert!(texts.iter().all(|text| !text.is_empty()));
    let mut distinct = texts.to_vec();
    distinct.sort();
    distinct.dedup();
    assert_eq!(distinct.len(), texts.len());
    // Only FR Blank confirms, and the confirmed line names it in any
    // language (the product string is not translated).
    assert!(texts[0].contains("FR Blank"));
}
