use stadia_core::fuse_checks::*;

fn sdp(product: Option<&str>, serial: Option<&str>) -> ObservedDevice {
    ObservedDevice {
        vendor_id: SDP_ID.0,
        product_id: SDP_ID.1,
        product_string: product.map(str::to_owned),
        serial_number: serial.map(str::to_owned),
    }
}

fn locked_input() -> PreflightInput {
    PreflightInput {
        device: Some(sdp(Some("SP Blank RT Family"), Some("95ABC123"))),
        serial_number: None,
        battery_percent: Some(80),
        charging: Some(true),
        irreversibility_acknowledged: true,
    }
}

#[test]
fn product_string_parses_locked_unlocked_unknown() {
    assert_eq!(
        unlock_state_from_product(Some("FR Blank RT Family")),
        UnlockState::Unlocked
    );
    assert_eq!(
        unlock_state_from_product(Some("SP Blank RT Family")),
        UnlockState::Locked
    );
    assert_eq!(
        unlock_state_from_product(Some("SE Blank RT Family")),
        UnlockState::Locked
    );
    assert_eq!(
        unlock_state_from_product(Some("fr blank rt family")),
        UnlockState::Unlocked
    );
    // Neither family, missing, or contradictory: unknown, never a guess.
    assert_eq!(
        unlock_state_from_product(Some("Stadia Controller")),
        UnlockState::Unknown
    );
    assert_eq!(unlock_state_from_product(Some("")), UnlockState::Unknown);
    assert_eq!(unlock_state_from_product(None), UnlockState::Unknown);
    assert_eq!(
        unlock_state_from_product(Some("FR Blank / SP Blank")),
        UnlockState::Unknown
    );
}

#[test]
fn fuse_state_is_only_known_in_sdp_mode() {
    for id in [FLASHLOADER_ID, STOCK_ID, BOOTLOADER_ID] {
        let device = ObservedDevice {
            vendor_id: id.0,
            product_id: id.1,
            // Even a cached FR name proves nothing outside SDP.
            product_string: Some("FR Blank RT Family".into()),
            serial_number: None,
        };
        assert_eq!(device.unlock_state(), UnlockState::Unknown);
    }
    assert_eq!(device_kind(SDP_ID.0, SDP_ID.1), DeviceKind::Sdp);
    assert_eq!(
        device_kind(FLASHLOADER_ID.0, FLASHLOADER_ID.1),
        DeviceKind::Flashloader
    );
    assert_eq!(device_kind(0x1234, 0x5678), DeviceKind::Other);
}

#[test]
fn serial_prefixes_91_to_94_are_forbidden() {
    for prefix in ["91", "92", "93", "94"] {
        assert_eq!(
            classify_serial(Some(&format!("{prefix}ABC123"))),
            SerialVerdict::Forbidden,
            "prefix {prefix}"
        );
    }
    assert_eq!(classify_serial(Some("95ABC123")), SerialVerdict::Allowed);
    assert_eq!(classify_serial(Some(" 98ABC123 ")), SerialVerdict::Allowed);
    assert_eq!(classify_serial(None), SerialVerdict::Unknown);
    assert_eq!(classify_serial(Some("")), SerialVerdict::Unknown);
    assert_eq!(classify_serial(Some("9")), SerialVerdict::Unknown);
    assert_eq!(classify_serial(Some("AB12345")), SerialVerdict::Unknown);
}

#[test]
fn locked_pvt_with_acknowledgement_is_ready() {
    let report = preflight(&locked_input());
    assert_eq!(report.state, UnlockState::Locked);
    assert_eq!(report.verdict, PreflightVerdict::Ready);
    assert!(report.checks.iter().all(|c| c.status == CheckStatus::Pass));
}

#[test]
fn already_unlocked_skips_the_burn_and_its_checks() {
    let mut input = locked_input();
    input.device = Some(sdp(Some("FR Blank RT Family"), Some("91ABC123")));
    input.irreversibility_acknowledged = false;
    input.battery_percent = Some(5);
    let report = preflight(&input);
    assert_eq!(report.verdict, PreflightVerdict::AlreadyUnlocked);
    for id in [
        CheckId::LockState,
        CheckId::Serial,
        CheckId::Battery,
        CheckId::IrreversibilityAcknowledged,
    ] {
        assert_eq!(
            report.check(id).unwrap().status,
            CheckStatus::NotApplicable,
            "{id:?}"
        );
    }
}

#[test]
fn engineering_sample_and_unknown_serial_block() {
    let mut input = locked_input();
    input.device = Some(sdp(Some("SE Blank RT Family"), Some("93ABC123")));
    let report = preflight(&input);
    assert_eq!(report.verdict, PreflightVerdict::Blocked);
    assert_eq!(
        report.check(CheckId::Serial).unwrap().status,
        CheckStatus::Fail
    );

    // Serial never read (SDP may not expose one): fail closed, with the
    // serial captured before SDP as the way through.
    input.device = Some(sdp(Some("SP Blank RT Family"), None));
    assert_eq!(preflight(&input).verdict, PreflightVerdict::Blocked);
    input.serial_number = Some("95ABC123".into());
    assert_eq!(preflight(&input).verdict, PreflightVerdict::Ready);
    input.serial_number = Some("92ABC123".into());
    assert_eq!(preflight(&input).verdict, PreflightVerdict::Blocked);
}

#[test]
fn unknown_sdp_product_blocks_instead_of_reporting_locked() {
    let mut input = locked_input();
    input.device = Some(sdp(None, Some("95ABC123")));
    let report = preflight(&input);
    assert_eq!(report.state, UnlockState::Unknown);
    assert_eq!(report.verdict, PreflightVerdict::Blocked);
    assert_eq!(
        report.check(CheckId::LockState).unwrap().status,
        CheckStatus::Fail
    );
}

#[test]
fn not_in_sdp_mode_cannot_be_checked() {
    for device in [
        None,
        Some(ObservedDevice {
            vendor_id: STOCK_ID.0,
            product_id: STOCK_ID.1,
            product_string: Some("Stadia Controller".into()),
            serial_number: Some("95ABC123".into()),
        }),
        Some(ObservedDevice {
            vendor_id: FLASHLOADER_ID.0,
            product_id: FLASHLOADER_ID.1,
            product_string: None,
            serial_number: None,
        }),
    ] {
        let mut input = locked_input();
        input.device = device;
        let report = preflight(&input);
        assert_eq!(report.verdict, PreflightVerdict::NotInSdpMode);
        assert_eq!(
            report.check(CheckId::InSdpMode).unwrap().status,
            CheckStatus::Fail
        );
    }
}

#[test]
fn battery_and_acknowledgement_gate_the_burn() {
    let mut input = locked_input();
    input.irreversibility_acknowledged = false;
    assert_eq!(preflight(&input).verdict, PreflightVerdict::Blocked);

    input.irreversibility_acknowledged = true;
    input.battery_percent = Some(MIN_BATTERY_PERCENT - 1);
    input.charging = Some(false);
    let report = preflight(&input);
    assert_eq!(report.verdict, PreflightVerdict::Blocked);
    assert_eq!(
        report.check(CheckId::Battery).unwrap().status,
        CheckStatus::Fail
    );

    // Known-low on USB power, and unknown (normal in SDP), only warn.
    input.charging = Some(true);
    let report = preflight(&input);
    assert_eq!(report.verdict, PreflightVerdict::Ready);
    assert_eq!(
        report.check(CheckId::Battery).unwrap().status,
        CheckStatus::Warn
    );
    input.battery_percent = None;
    input.charging = None;
    let report = preflight(&input);
    assert_eq!(report.verdict, PreflightVerdict::Ready);
    assert_eq!(
        report.check(CheckId::Battery).unwrap().status,
        CheckStatus::Warn
    );
}

#[test]
fn post_check_confirms_only_fr_blank_in_sdp() {
    let fr = sdp(Some("FR Blank RT Family"), Some("95ABC123"));
    assert_eq!(
        post_check(Some("95ABC123"), Some(&fr)),
        PostCheck::ConfirmedUnlocked
    );
    let fr_no_serial = sdp(Some("FR Blank RT Family"), None);
    assert_eq!(
        post_check(Some("95ABC123"), Some(&fr_no_serial)),
        PostCheck::ConfirmedUnlocked
    );

    let sp = sdp(Some("SP Blank RT Family"), Some("95ABC123"));
    assert_eq!(
        post_check(Some("95ABC123"), Some(&sp)),
        PostCheck::StillLocked
    );

    let unnamed = sdp(None, Some("95ABC123"));
    assert_eq!(
        post_check(Some("95ABC123"), Some(&unnamed)),
        PostCheck::UnknownState
    );

    assert_eq!(
        post_check(Some("95ABC123"), None),
        PostCheck::NotReconnectedInSdp
    );
    let stock = ObservedDevice {
        vendor_id: STOCK_ID.0,
        product_id: STOCK_ID.1,
        product_string: Some("Stadia Controller".into()),
        serial_number: Some("95ABC123".into()),
    };
    assert_eq!(
        post_check(Some("95ABC123"), Some(&stock)),
        PostCheck::NotReconnectedInSdp
    );

    let other = sdp(Some("FR Blank RT Family"), Some("96XYZ789"));
    assert_eq!(
        post_check(Some("95ABC123"), Some(&other)),
        PostCheck::DifferentController
    );
}

#[test]
fn flash_battery_threshold() {
    assert_eq!(flash_battery_check(Some(100)), FlashBatteryVerdict::Ok);
    assert_eq!(
        flash_battery_check(Some(MIN_FLASH_BATTERY_PERCENT)),
        FlashBatteryVerdict::Ok
    );
    assert_eq!(
        flash_battery_check(Some(MIN_FLASH_BATTERY_PERCENT - 1)),
        FlashBatteryVerdict::Low(MIN_FLASH_BATTERY_PERCENT - 1)
    );
    assert_eq!(flash_battery_check(Some(0)), FlashBatteryVerdict::Low(0));
    assert_eq!(flash_battery_check(None), FlashBatteryVerdict::Unknown);
}
