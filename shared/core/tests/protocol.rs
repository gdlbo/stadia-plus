use stadia_core::protocol::{
    export_record, extend_record, frame, import_record, key, parse, parse_record, parse_tuning,
    record_valid, record_write, request_frame, BuildInfo, BuildStamp, Info, Options, Settings,
    Telemetry, DEFAULT_RECORD, DEFAULT_TUNING, LEGACY_RECORD_LEN, MAGIC, OPTION_DEBUG, OP_BUILD,
    OP_INFO, OP_SAVE, OP_SET_PROFILE, OP_SET_TUNING, RECORD_LEN, REPORT_SIZE,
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
fn v1_record_keeps_right_stick_keys() {
    // Keys 25/26 are the right stick's own deadzone and curve; a v1
    // (36-key) reply must not collapse them onto the left stick's.
    let mut record = DEFAULT_RECORD;
    record[key::DEADZONE] = 5;
    record[key::RIGHT_DEADZONE] = 20;
    record[key::RIGHT_CURVE] = 2;
    let mut payload = vec![1, LEGACY_RECORD_LEN as u8];
    payload.extend_from_slice(&record[..LEGACY_RECORD_LEN]);
    let (profile, parsed) = parse_record(&payload).unwrap();
    assert_eq!(profile, 1);
    assert_eq!(parsed[key::DEADZONE], 5);
    assert_eq!(parsed[key::RIGHT_DEADZONE], 20);
    assert_eq!(parsed[key::RIGHT_CURVE], 2);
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
        assert_eq!(
            usize::from(payload[1]) | usize::from(payload[2]) << 8,
            offset
        );
        assert_eq!(payload[3], u8::from(i + 1 == payloads.len()));
        assert!(payload.len() <= 56);
        offset += payload.len() - 4;
    }
    assert_eq!(offset, MACRO_SLOT_BYTES);
}

fn host_log_page_payload() -> Vec<u8> {
    // ver, total, start, count, out=0x1234, bad=7, then two records.
    let mut payload = vec![1, 3, 0, 2, 0x34, 0x12, 7, 0];
    // seq 12, x50, usb-out, switch, accepted+rumble, len 64.
    payload.extend([12, 0, 50, 0, 0, 0, 2, 64]);
    payload.extend([0x10, 0x00, 0x74, 0xc8, 0x3d, 0x72, 0, 0, 0, 0, 0, 0]);
    // seq 62, x1, usb-ep0, switch, accepted, len 12.
    payload.extend([62, 0, 1, 0, 1, 0, 1, 12]);
    payload.extend([
        0x01, 0, 0, 0x01, 0x40, 0x40, 0, 0x01, 0x40, 0x40, 0x48, 0x01,
    ]);
    payload
}

#[test]
fn host_log_page_parses() {
    use stadia_core::protocol::HostLogPage;
    let page = HostLogPage::parse(&host_log_page_payload()).unwrap();
    assert_eq!(
        (page.total, page.start, page.out, page.bad),
        (3, 0, 0x1234, 7)
    );
    assert_eq!(page.entries.len(), 2);
    let first = page.entries[0];
    assert_eq!((first.seq, first.repeats, first.transport), (12, 50, 0));
    assert_eq!((first.profile, first.result, first.len), (0, 2, 64));
    assert_eq!(&first.data[..4], &[0x10, 0x00, 0x74, 0xc8]);
    assert_eq!(page.entries[1].seq, 62);
    // Empty page past the end is how a finished walk looks.
    let empty = HostLogPage::parse(&[1, 3, 3, 0, 0, 0, 0, 0]).unwrap();
    assert!(empty.entries.is_empty());
}

#[test]
fn host_log_page_rejects_malformed() {
    use stadia_core::protocol::HostLogPage;
    assert!(HostLogPage::parse(&[]).is_none());
    let mut bad = host_log_page_payload();
    bad[0] = 2; // version
    assert!(HostLogPage::parse(&bad).is_none());
    let mut bad = host_log_page_payload();
    bad[3] = 3; // more than a page holds
    assert!(HostLogPage::parse(&bad).is_none());
    let mut bad = host_log_page_payload();
    bad[1] = 1; // count runs past total
    assert!(HostLogPage::parse(&bad).is_none());
    let mut bad = host_log_page_payload();
    bad[10] = 0;
    bad[11] = 0; // repeats 0
    assert!(HostLogPage::parse(&bad).is_none());
    assert!(HostLogPage::parse(&host_log_page_payload()[..20]).is_none()); // truncated record
}

#[test]
fn host_log_formats() {
    use stadia_core::protocol::{format_host_log, HostLogEntry, HostLogPage};
    let page = HostLogPage::parse(&host_log_page_payload()).unwrap();
    assert_eq!(
        format_host_log(&page.entries, page.out, page.bad),
        "out=4660 bad=7\n\
         #12 x50 usb-out profile=switch result=accepted+rumble len=64 \
         data=10 00 74 c8 3d 72 00 00 00 00 00 00 ...\n\
         #62 x1 usb-ep0 profile=switch result=accepted len=12 \
         data=01 00 00 01 40 40 00 01 40 40 48 01"
    );
    assert_eq!(format_host_log(&[], 0, 0), "out=0 bad=0\n(empty)");
    let unknown = HostLogEntry {
        seq: 1,
        repeats: 1,
        transport: 9,
        profile: 9,
        result: 9,
        len: 0,
        data: [0; 12],
    };
    assert_eq!(
        format_host_log(&[unknown], 1, 2),
        "out=1 bad=2\n#1 x1 transport-9 profile=unknown-9 result=unknown-9 len=0 data=-"
    );
}

#[test]
fn host_log_request_is_tagged_and_advertised() {
    use stadia_core::protocol::{CAP_HOST_LOG, CAP_OPTIONS, OP_HOST_LOG};
    let (request, tag) = request_frame(OP_HOST_LOG, &[0], false);
    assert_ne!(tag, 0);
    assert_eq!(request[62], tag);
    let response = parse(&request).unwrap();
    assert_eq!((response.op, response.tag), (OP_HOST_LOG, tag));
    assert_eq!(response.payload, [0]);
    let build = BuildInfo::parse(&[1, 0xFF, 0x01, b'x']).unwrap();
    assert!(build.supports(CAP_HOST_LOG | CAP_OPTIONS));
}
