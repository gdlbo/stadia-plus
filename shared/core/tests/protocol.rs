use stadia_core::protocol::{
    export_record, extend_record, extend_record_v1, frame, import_record, key, parse, parse_record,
    parse_tuning, record_valid, record_write, request_frame, status_name, BuildInfo, BuildStamp,
    Info, Options, Settings, Telemetry, DEFAULT_RECORD, DEFAULT_TUNING, LEGACY_RECORD_LEN, MAGIC,
    OPTION_DEBUG, OPTION_TOURNAMENT_LOCK, OP_BUILD, OP_GET_PROFILE_RECORD_V2, OP_INFO, OP_SAVE,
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
fn schema_v2_migrates_v1_records_and_exports() {
    // A v1 record: shared outer/anti/shape and trigger values become the
    // right side's own, exponents stay linear, new modes stay off.
    let mut v1 = [0u8; LEGACY_RECORD_LEN];
    v1.copy_from_slice(&DEFAULT_RECORD[..LEGACY_RECORD_LEN]);
    v1[key::OUTER_DEADZONE] = 12;
    v1[key::ANTI_DEADZONE] = 9;
    v1[key::DEADZONE_SHAPE] = 1;
    v1[key::TRIGGER_LOW] = 5;
    v1[key::TRIGGER_HIGH] = 80;
    v1[key::TRIGGER_DIGITAL] = 45;
    let record = extend_record_v1(&v1);
    assert_eq!(record[key::RIGHT_OUTER_DEADZONE], 12);
    assert_eq!(record[key::RIGHT_ANTI_DEADZONE], 9);
    assert_eq!(record[key::RIGHT_DEADZONE_SHAPE], 1);
    assert_eq!(record[key::RIGHT_TRIGGER_LOW], 5);
    assert_eq!(record[key::RIGHT_TRIGGER_HIGH], 80);
    assert_eq!(record[key::RIGHT_TRIGGER_DIGITAL], 45);
    assert_eq!(record[key::LEFT_EXPONENT], 16);
    assert_eq!(record[key::SOCD], 0);
    assert!(record_valid(&record));

    // A v1 reply from older firmware parses and migrates the same way.
    let mut payload = vec![1, LEGACY_RECORD_LEN as u8];
    payload.extend_from_slice(&v1);
    assert_eq!(parse_record(&payload), Some((1, record)));

    // A v1 export code imports; a v2 export round-trips whole.
    let mut sum = 0u8;
    let mut text = String::from("STADIA1-");
    for byte in v1 {
        sum = sum.wrapping_add(byte);
        text.push_str(&format!("{byte:02X}"));
    }
    text.push_str(&format!("{:02X}", sum ^ 0xA5));
    assert_eq!(import_record(&text), Some(record));
    let mut v2 = record;
    v2[key::SOCD] = 2;
    v2[key::LED_PATTERN] = 3;
    v2[key::LEFT_EXPONENT] = 24;
    assert_eq!(import_record(&export_record(&v2)), Some(v2));

    // Validation: exponent floor, right trigger ordering, reserved key.
    let mut bad = v2;
    bad[key::LEFT_EXPONENT] = 7;
    assert!(!record_valid(&bad));
    bad = v2;
    bad[key::RIGHT_TRIGGER_LOW] = bad[key::RIGHT_TRIGGER_HIGH];
    assert!(!record_valid(&bad));
    bad = v2;
    bad[key::V2_RESERVED] = 1;
    assert!(!record_valid(&bad));
    bad = v2;
    bad[key::SOCD] = 4;
    assert!(!record_valid(&bad));

    // The v2 ops are tagged like the other config ops; lock status reads
    // as an instruction, not a code.
    let (_, tag) = request_frame(OP_GET_PROFILE_RECORD_V2, &[0], false);
    assert_ne!(tag, 0);
    assert!(status_name(8).contains("Tournament lock"));
    let options = Options::parse(&[1 | OPTION_TOURNAMENT_LOCK, 7, 0]).unwrap();
    assert!(options.has(OPTION_TOURNAMENT_LOCK));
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

#[test]
fn macro_slot_round_trip() {
    use stadia_core::protocol::{MacroSlot, MacroStep, MACRO_SLOT_BYTES};
    let slot = MacroSlot {
        enabled: true,
        trigger: 1 << 15, // Capture
        steps: vec![
            MacroStep {
                buttons: 1,
                lx: 100,
                lt: 100,
                duration_ms: 100,
                ..Default::default()
            },
            MacroStep {
                buttons: 2,
                ry: -50,
                duration_ms: 2550,
                ..Default::default()
            },
        ],
    };
    assert!(slot.valid());
    let image = slot.encode();
    assert_eq!(image.len(), MACRO_SLOT_BYTES);
    assert_eq!(MacroSlot::decode(&image), Some(slot));
    // A damaged image reads as no slot, like the firmware.
    let mut damaged = image;
    damaged[10] ^= 1;
    assert_eq!(MacroSlot::decode(&damaged), None);
    // Empty slot round-trips too.
    let empty = MacroSlot::default();
    assert_eq!(MacroSlot::decode(&empty.encode()), Some(empty));
}

#[test]
fn macro_slot_validation() {
    use stadia_core::protocol::{MacroSlot, MacroStep};
    let step = MacroStep {
        duration_ms: 100,
        ..Default::default()
    };
    // Steps without a trigger, forbidden trigger buttons, bad durations.
    assert!(!MacroSlot {
        trigger: 0,
        steps: vec![step],
        ..Default::default()
    }
    .valid());
    assert!(!MacroSlot {
        trigger: 1 << 16, // Assistant
        steps: vec![step],
        ..Default::default()
    }
    .valid());
    assert!(!MacroSlot {
        trigger: 1,
        steps: vec![MacroStep {
            duration_ms: 15,
            ..Default::default()
        }],
        ..Default::default()
    }
    .valid());
    // Total duration is capped.
    assert!(!MacroSlot {
        trigger: 1,
        steps: vec![
            MacroStep {
                duration_ms: 2550,
                ..Default::default()
            };
            12
        ],
        ..Default::default()
    }
    .valid());
}

#[test]
fn macro_write_payloads_chunk_and_commit() {
    use stadia_core::protocol::{macro_write_payloads, MacroSlot, MACRO_SLOT_BYTES};
    let image = MacroSlot::default().encode();
    let payloads = macro_write_payloads(2, &image);
    let mut offset = 0usize;
    for (i, payload) in payloads.iter().enumerate() {
        assert_eq!(payload[0], 2);
        assert_eq!(usize::from(payload[1]) | usize::from(payload[2]) << 8, offset);
        assert_eq!(payload[3], u8::from(i + 1 == payloads.len()));
        assert!(payload.len() <= 56);
        offset += payload.len() - 4;
    }
    assert_eq!(offset, MACRO_SLOT_BYTES);
}
