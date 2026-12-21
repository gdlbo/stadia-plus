use stadia_core::protocol::{
    export_record, extend_record, frame, import_record, key, parse, parse_record, parse_tuning,
    record_valid, record_write, request_frame, BuildInfo, BuildStamp, Info, Options, Settings,
    Telemetry, DEFAULT_RECORD, DEFAULT_TUNING, MAGIC, OPTION_DEBUG, OP_BUILD, OP_INFO, OP_SAVE,
    OP_SET_PROFILE, OP_SET_TUNING, RECORD_LEN, REPORT_SIZE,
};

#[test]
fn build_stamp_parses_release_ids_and_image_markers() {
    let stamp = BuildStamp::parse("0.1.0+1a2b3c4-dirty.20261221T1430Z").unwrap();
    assert_eq!(stamp.version, "0.1.0");
    assert_eq!(stamp.commit, "1a2b3c4-dirty");
    assert_eq!(stamp.built, "2026-12-21 14:30 UTC");
    assert!(BuildStamp::parse("a20-extension-dev").is_none());
    assert!(BuildStamp::parse("0.1.0+abc.2026T1430Z").is_none());
    let mut image = vec![0u8; 64];
    image.extend_from_slice(b"@STADIA-BUILD@0.2.0+deadbee.20270102T0304Z\0rest");
    assert_eq!(BuildStamp::from_image(&image).unwrap().version, "0.2.0");
    assert!(BuildStamp::from_image(&[0u8; 64]).is_none());
}

#[test]
fn records_validate_extend_and_round_trip() {
    assert!(record_valid(&DEFAULT_RECORD));
    assert_eq!(DEFAULT_RECORD[key::TRIGGER_DIGITAL], 30);
    let mut legacy = DEFAULT_TUNING;
    legacy[key::DEADZONE] = 12;
    legacy[key::CURVE] = 1;
    let record = extend_record(&legacy);
    assert_eq!(record[key::RIGHT_DEADZONE], 12);
    assert_eq!(record[key::RIGHT_CURVE], 1);
    let mut bad = DEFAULT_RECORD;
    bad[key::STICK_FLAGS] = 32;
    assert!(!record_valid(&bad));
    bad = DEFAULT_RECORD;
    bad[key::TURBO + 2] = 2;
    assert!(!record_valid(&bad));

    let mut payload = vec![2, RECORD_LEN as u8];
    payload.extend_from_slice(&record);
    assert_eq!(parse_record(&payload), Some((2, record)));
    assert!(parse_record(&payload[..10]).is_none());
    assert_eq!(record_write(1, 25, &[3, 4]), vec![1, 25, 2, 3, 4]);

    let text = export_record(&record);
    assert!(text.starts_with("STADIA1-"));
    assert_eq!(import_record(&format!(" {text}\n")), Some(record));
    let mut broken = text.clone();
    broken.replace_range(10..12, "FF");
    assert_eq!(import_record(&broken), None);
    assert_eq!(import_record("hello"), None);
}

#[test]
fn options_and_telemetry_range() {
    let options = Options::parse(&[3, 3, 1]).unwrap();
    assert!(options.has(OPTION_DEBUG) && options.console_active);
    let mut payload = [0u8; 16];
    payload[7] = 2;
    assert_eq!(Telemetry::parse(&payload).unwrap().range, 2);
}

#[test]
fn frame_layout_and_checksum() {
    let b = frame(OP_SET_PROFILE, &[3]);
    assert_eq!(b.len(), REPORT_SIZE);
    assert_eq!(&b[..4], &[MAGIC, OP_SET_PROFILE, 1, 3]);
    let x = b[..REPORT_SIZE - 1].iter().fold(0u8, |a, v| a ^ v);
    assert_eq!(b[REPORT_SIZE - 1], x);
}

#[test]
fn parse_ok_and_error() {
    let payload = [1u8, 2, 0, 3, 5, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    let f = frame(OP_INFO | 0x80, &payload);
    let r = parse(&f).unwrap();
    assert_eq!(r.op, OP_INFO | 0x80);
    assert_eq!(r.payload[3], 3);
    let info = Info::parse(&r.payload).unwrap();
    assert_eq!(info.profile, 3);
    assert_eq!(info.profile_count, 5);

    let mut e = frame(0, &[]);
    e[1] = 0xFF;
    e[2] = 2;
    e[3] = 3;
    e[4] = OP_INFO;
    let x = e[..REPORT_SIZE - 1].iter().fold(0u8, |a, v| a ^ v);
    e[REPORT_SIZE - 1] = x;
    let r = parse(&e).unwrap();
    assert_eq!(r.status, 3);
    assert_eq!(r.op, OP_INFO);
}

#[test]
fn rejects_bad_checksum() {
    let mut f = frame(OP_INFO, &[]);
    f[REPORT_SIZE - 1] ^= 0xFF;
    assert_eq!(parse(&f).unwrap_err(), "bad checksum");
}

#[test]
fn extension_tags_match_only_the_current_request() {
    let (request, tag) = request_frame(OP_SET_TUNING, &[0, 3], false);
    assert_ne!(tag, 0);
    assert_eq!(parse(&request).unwrap().tag, tag);
    let old_reply = parse(&frame(OP_SET_TUNING | 0x80, &DEFAULT_TUNING)).unwrap();
    assert!(!old_reply.matches(OP_SET_TUNING, tag));
    let legacy = parse(&frame(0xFF, &[3, OP_BUILD])).unwrap();
    assert!(legacy.matches(OP_BUILD, tag));
    let (old_request, old_tag) = request_frame(OP_INFO, &[], false);
    assert_eq!(old_tag, 0);
    assert_eq!(old_request, frame(OP_INFO, &[]));
    let save_reply = parse(&frame(OP_SAVE | 0x80, &[])).unwrap();
    let (_, save_tag) = request_frame(OP_SAVE, &[], true);
    assert!(!save_reply.matches(OP_SAVE, save_tag));
}

#[test]
fn tuning_and_telemetry_reject_invalid_payloads() {
    assert_eq!(parse_tuning(&DEFAULT_TUNING), Some(DEFAULT_TUNING));
    let mut invalid = DEFAULT_TUNING;
    invalid[4] = 0;
    assert!(parse_tuning(&invalid).is_none());
    invalid = DEFAULT_TUNING;
    invalid[8] = 17;
    assert!(parse_tuning(&invalid).is_none());
    assert!(BuildInfo::parse(&[2, 0, 0, b'x']).is_none());

    let data = [
        0x3F, 85, 0xA0, 0x0F, 0xCE, 0xFF, 2, 0, 1, 0, 2, 0, 3, 0, 4, 0,
    ];
    let telemetry = Telemetry::parse(&data).unwrap();
    assert_eq!(telemetry.percent, Some(85));
    assert_eq!(telemetry.millivolts, Some(4000));
    assert_eq!(telemetry.milliamps, Some(-50));
    assert_eq!(telemetry.charging, Some(true));
    assert_eq!(telemetry.centers, [1, 2, 3, 4]);
    assert!(Telemetry::parse(&data[..15]).is_none());
}

#[test]
fn xbox_ble_uses_its_user_profile_tuning_index() {
    let settings = Settings {
        profile: 3,
        xbox_ble: true,
        load_rc: 0,
    };
    assert_eq!(settings.ui_profile_index(), 1);
    let stadia_ble = Settings {
        xbox_ble: false,
        ..settings
    };
    assert_eq!(stadia_ble.ui_profile_index(), 3);
}
