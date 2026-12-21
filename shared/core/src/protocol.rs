//! Stadia HID configuration protocol v1 (see docs/hid-config-protocol.md).

use crate::i18n::t;

pub const MAGIC: u8 = 0x5A;
pub const REPORT_ID: u8 = 0x10;
pub const REPORT_SIZE: usize = 64;

pub const OP_INFO: u8 = 0x01;
pub const OP_GET: u8 = 0x02;
pub const OP_SET_PROFILE: u8 = 0x03;
pub const OP_SET_OPTION: u8 = 0x04;
pub const OP_SAVE: u8 = 0x05;
pub const OP_RESET: u8 = 0x06;
pub const OP_SDP: u8 = 0x0A;
pub const OP_BUILD: u8 = 0x20;
pub const OP_GET_TUNING: u8 = 0x21;
pub const OP_SET_TUNING: u8 = 0x22;
pub const OP_TELEMETRY: u8 = 0x23;
pub const OP_CALIBRATE: u8 = 0x24;
pub const OP_TEST_RUMBLE: u8 = 0x25;
pub const OP_GET_PROFILE_TUNING: u8 = 0x26;
pub const OP_SET_PROFILE_TUNING: u8 = 0x27;
/// Whole tuning record of one profile (base keys and extension), CAP_RECORD.
pub const OP_GET_PROFILE_RECORD: u8 = 0x28;
/// Atomic write of a key range of one profile record, CAP_RECORD.
pub const OP_SET_PROFILE_RECORD: u8 = 0x29;
/// Global options (low-battery alert, debug mode), CAP_OPTIONS.
pub const OP_GET_OPTIONS: u8 = 0x2A;
pub const OP_SET_OPTIONS: u8 = 0x2B;
pub const OP_NVM_DIAGNOSTICS: u8 = 0x70;

pub const CAP_TUNING: u16 = 1 << 0;
pub const CAP_TELEMETRY: u16 = 1 << 1;
pub const CAP_CALIBRATION: u16 = 1 << 2;
pub const CAP_RUMBLE: u16 = 1 << 3;
pub const CAP_PROFILE_TUNING: u16 = 1 << 4;
pub const CAP_RECORD: u16 = 1 << 5;
pub const CAP_RANGE_CALIBRATION: u16 = 1 << 6;
pub const CAP_OPTIONS: u16 = 1 << 7;
pub const TUNING_LEN: usize = 25;
/// Full record: the 25 legacy keys plus the extension (keys 25..35).
pub const RECORD_LEN: usize = 36;

/// Tuning record keys (firmware `a20_tuning.h`).
pub mod key {
    pub const LED: usize = 0;
    pub const DEADZONE: usize = 1;
    pub const CURVE: usize = 2;
    pub const TRIGGER_LOW: usize = 3;
    pub const TRIGGER_HIGH: usize = 4;
    pub const RUMBLE: usize = 5;
    pub const IDLE: usize = 6;
    pub const IDLE_LINKED: usize = 7;
    /// First of 17 remap targets, one per physical button.
    pub const REMAP: usize = 8;
    pub const RIGHT_DEADZONE: usize = 25;
    pub const RIGHT_CURVE: usize = 26;
    pub const OUTER_DEADZONE: usize = 27;
    pub const ANTI_DEADZONE: usize = 28;
    /// bit0..3 invert LX LY RX RY, bit4 swap sticks.
    pub const STICK_FLAGS: usize = 29;
    pub const TRIGGER_DIGITAL: usize = 30;
    /// 0 radial (round), 1 per axis (square).
    pub const DEADZONE_SHAPE: usize = 31;
    /// Three bytes, one bit per output button.
    pub const TURBO: usize = 32;
    pub const TURBO_RATE: usize = 35;
}

/// Stick flag bits of [`key::STICK_FLAGS`].
pub const STICK_INVERT_LX: u8 = 1;
pub const STICK_INVERT_LY: u8 = 2;
pub const STICK_INVERT_RX: u8 = 4;
pub const STICK_INVERT_RY: u8 = 8;
pub const STICK_SWAP: u8 = 16;

/// Global option bits.
pub const OPTION_BATTERY_ALERT: u8 = 1;
pub const OPTION_DEBUG: u8 = 2;

/// Range-calibration sub-commands of [`OP_CALIBRATE`].
pub const RANGE_START: u8 = 1;
pub const RANGE_FINISH: u8 = 2;
pub const RANGE_CANCEL: u8 = 3;
pub const RANGE_FORGET: u8 = 4;

pub const DEFAULT_TUNING: [u8; TUNING_LEN] = [
    4, 0, 0, 0, 100, 100, 3, 10, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16,
];

pub const DEFAULT_EXTENSION: [u8; RECORD_LEN - TUNING_LEN] = [0, 0, 0, 0, 0, 30, 0, 0, 0, 0, 10];

pub const DEFAULT_RECORD: [u8; RECORD_LEN] = {
    let mut record = [0u8; RECORD_LEN];
    let mut i = 0;
    while i < TUNING_LEN {
        record[i] = DEFAULT_TUNING[i];
        i += 1;
    }
    while i < RECORD_LEN {
        record[i] = DEFAULT_EXTENSION[i - TUNING_LEN];
        i += 1;
    }
    record
};

/// Upper bound of every record key, as the firmware validates it.
pub fn key_maximum(key: usize) -> u8 {
    match key {
        key::LED => 4,
        key::DEADZONE | key::RIGHT_DEADZONE | key::ANTI_DEADZONE => 40,
        key::CURVE | key::RIGHT_CURVE => 2,
        key::TRIGGER_LOW => 99,
        key::TRIGGER_HIGH | key::RUMBLE | key::TRIGGER_DIGITAL => 100,
        key::IDLE | key::IDLE_LINKED => 60,
        k if (key::REMAP..key::REMAP + 17).contains(&k) => 16,
        key::OUTER_DEADZONE | key::TURBO_RATE => 30,
        key::STICK_FLAGS => 31,
        key::DEADZONE_SHAPE => 1,
        k if k == key::TURBO || k == key::TURBO + 1 => 255,
        k if k == key::TURBO + 2 => 1,
        _ => 0,
    }
}

/// Same rules as the firmware's `a20_valid`.
pub fn record_valid(record: &[u8; RECORD_LEN]) -> bool {
    record.iter().enumerate().all(|(key, &value)| value <= key_maximum(key))
        && record[key::TRIGGER_LOW] < record[key::TRIGGER_HIGH]
        && record[key::TRIGGER_HIGH] >= 1
        && record[key::TRIGGER_DIGITAL] >= 1
        && record[key::TURBO_RATE] >= 2
}

/// Extend a legacy 25-key record the way the firmware does: extension
/// defaults, the right stick inheriting the single deadzone and curve.
pub fn extend_record(legacy: &[u8; TUNING_LEN]) -> [u8; RECORD_LEN] {
    let mut record = DEFAULT_RECORD;
    record[..TUNING_LEN].copy_from_slice(legacy);
    record[key::RIGHT_DEADZONE] = legacy[key::DEADZONE];
    record[key::RIGHT_CURVE] = legacy[key::CURVE];
    record
}

/// Reply of [`OP_GET_PROFILE_RECORD`] / [`OP_SET_PROFILE_RECORD`]:
/// `[profile, size, record...]`.
pub fn parse_record(payload: &[u8]) -> Option<(u8, [u8; RECORD_LEN])> {
    let [profile, size, rest @ ..] = payload else {
        return None;
    };
    if usize::from(*size) != RECORD_LEN || rest.len() < RECORD_LEN || *profile >= 5 {
        return None;
    }
    let record: [u8; RECORD_LEN] = rest[..RECORD_LEN].try_into().ok()?;
    record_valid(&record).then_some((*profile, record))
}

/// Payload of [`OP_SET_PROFILE_RECORD`] writing `values` from `first`.
pub fn record_write(profile: u8, first: usize, values: &[u8]) -> Vec<u8> {
    assert!(first + values.len() <= RECORD_LEN && values.len() <= 56);
    let mut payload = vec![profile, first as u8, values.len() as u8];
    payload.extend_from_slice(values);
    payload
}

const EXPORT_PREFIX: &str = "STADIA1-";

/// Shareable text form of a profile record: `STADIA1-` + hex + checksum byte.
pub fn export_record(record: &[u8; RECORD_LEN]) -> String {
    let mut text = String::from(EXPORT_PREFIX);
    let mut sum = 0u8;
    for byte in record {
        sum = sum.wrapping_add(*byte);
        text.push_str(&format!("{byte:02X}"));
    }
    text.push_str(&format!("{:02X}", sum ^ 0xA5));
    text
}

/// Parse [`export_record`] output (whitespace ignored). Legacy 25-key
/// exports are extended like old NVM records.
pub fn import_record(text: &str) -> Option<[u8; RECORD_LEN]> {
    let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    let hex = compact.strip_prefix(EXPORT_PREFIX)?;
    if !hex.is_ascii() {
        return None;
    }
    if hex.len() % 2 != 0 {
        return None;
    }
    let bytes: Vec<u8> = (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).ok())
        .collect::<Option<_>>()?;
    let (data, check) = bytes.split_at(bytes.len().checked_sub(1)?);
    let sum = data.iter().fold(0u8, |a, b| a.wrapping_add(*b));
    if check[0] != sum ^ 0xA5 {
        return None;
    }
    let record = match data.len() {
        RECORD_LEN => data.try_into().ok()?,
        TUNING_LEN => extend_record(&parse_tuning(data)?),
        _ => return None,
    };
    record_valid(&record).then_some(record)
}

/// Reply of [`OP_GET_OPTIONS`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Options {
    pub value: u8,
    pub supported: u8,
    /// The CDC debug console is enumerated right now.
    pub console_active: bool,
}

impl Options {
    pub fn parse(payload: &[u8]) -> Option<Self> {
        let [value, supported, active, ..] = payload else {
            return None;
        };
        Some(Self { value: *value, supported: *supported, console_active: *active != 0 })
    }

    pub fn has(&self, bit: u8) -> bool {
        self.value & bit != 0
    }
}

pub const PROFILES: [&str; 5] = [
    "Switch Pro",
    "Xbox",
    "Stadia Classic",
    "Stadia BLE",
    "DualSense",
];

/// English profile descriptions; profile names themselves are not translated.
pub const PROFILE_DETAILS: [&str; 5] = [
    "Switch Pro layout · classic Bluetooth · no USB audio",
    "Xbox BLE identity · XUSB input · BLE settings",
    "Stadia Classic HID · wired settings · USB audio",
    "Stadia BLE HID · BLE settings · USB audio",
    "DualSense-compatible USB input · USB audio",
];

/// Profile descriptions in the current language, in [`PROFILES`] order.
pub fn profile_details() -> [String; 5] {
    [
        t("Switch Pro layout · classic Bluetooth · no USB audio"),
        t("Xbox BLE identity · XUSB input · BLE settings"),
        t("Stadia Classic HID · wired settings · USB audio"),
        t("Stadia BLE HID · BLE settings · USB audio"),
        t("DualSense-compatible USB input · USB audio"),
    ]
}

pub fn status_name(s: u8) -> &'static str {
    match s {
        0 => "OK",
        1 => "BAD_MAGIC",
        2 => "BAD_CRC",
        3 => "UNKNOWN_OP",
        4 => "BAD_ARG",
        5 => "BUSY",
        6 => "NOT_SUPPORTED",
        7 => "Pair the controller in Bluetooth settings, then reconnect",
        _ => "ERROR",
    }
}

/// Status for display: machine-readable codes stay as-is, the one
/// human-readable status (7) is translated.
pub fn status_message(s: u8) -> String {
    if s == 7 {
        t("Pair the controller in Bluetooth settings, then reconnect")
    } else {
        status_name(s).to_owned()
    }
}

/// Build a fixed 64-byte request frame.
///
/// Layout: `[0]` magic 0x5A, `[1]` opcode, `[2]` payload length,
/// `[3..3+n]` payload, `[63]` XOR of bytes 0..62.  The frame is sent as a
/// HID feature report with report ID 0x10 (or the same bytes over GATT).
pub fn frame(op: u8, payload: &[u8]) -> [u8; REPORT_SIZE] {
    assert!(payload.len() <= 59, "payload too long");
    let mut b = [0u8; REPORT_SIZE];
    b[0] = MAGIC;
    b[1] = op;
    b[2] = payload.len() as u8;
    b[3..3 + payload.len()].copy_from_slice(payload);
    let mut x = 0u8;
    for v in &b[..REPORT_SIZE - 1] {
        x ^= *v;
    }
    b[REPORT_SIZE - 1] = x;
    b
}

/// Extended requests echo a transaction tag from the byte after the payload.
/// Legacy devices return an untagged UNKNOWN_OP or NOT_SUPPORTED for discovery.
pub fn request_frame(op: u8, payload: &[u8], tagged_save: bool) -> ([u8; REPORT_SIZE], u8) {
    use std::sync::atomic::{AtomicU8, Ordering};

    static NEXT_TAG: AtomicU8 = AtomicU8::new(0);
    let mut request = frame(op, payload);
    let tag = if (OP_BUILD..=OP_SET_OPTIONS).contains(&op) || (op == OP_SAVE && tagged_save) {
        loop {
            let tag = NEXT_TAG.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
            if tag != 0 {
                break tag;
            }
        }
    } else {
        0
    };
    request[62] = tag;
    request[63] ^= tag;
    (request, tag)
}

#[derive(Debug, Clone)]
pub struct Response {
    pub op: u8,
    pub payload: Vec<u8>,
    pub status: u8,
    pub tag: u8,
}

impl Response {
    pub fn matches(&self, request_op: u8, tag: u8) -> bool {
        (self.op == request_op || self.op == (request_op | 0x80))
            && (self.tag == tag
                || (request_op == OP_BUILD && self.tag == 0 && self.is_unsupported()))
    }

    pub fn is_unsupported(&self) -> bool {
        matches!(self.status, 3 | 6)
    }

    pub fn checked_payload(&self) -> Result<&[u8], String> {
        if self.status == 0 {
            Ok(&self.payload)
        } else {
            Err(status_message(self.status))
        }
    }
}

pub fn parse(buf: &[u8]) -> Result<Response, &'static str> {
    if buf.len() < REPORT_SIZE {
        return Err("short report");
    }
    let b = &buf[..REPORT_SIZE];
    if b[0] != MAGIC {
        return Err("bad magic");
    }
    let mut x = 0u8;
    for v in &b[..REPORT_SIZE - 1] {
        x ^= *v;
    }
    if b[REPORT_SIZE - 1] != x {
        return Err("bad checksum");
    }
    let op = b[1];
    let n = b[2] as usize;
    if n > 59 {
        return Err("bad length");
    }
    if op == 0xFF {
        // Error frame: status is in byte 3 and the failing opcode in byte 4.
        if n < 2 {
            return Err("short error payload");
        }
        return Ok(Response {
            op: b[4],
            payload: Vec::new(),
            status: b[3],
            tag: b[62],
        });
    }
    Ok(Response {
        op,
        payload: b[3..3 + n].to_vec(),
        status: 0,
        tag: b[62],
    })
}

#[derive(Debug, Clone)]
pub struct BuildInfo {
    pub id: String,
    pub capabilities: u16,
}

impl BuildInfo {
    pub fn parse(payload: &[u8]) -> Option<Self> {
        let [1, low, high, id @ ..] = payload else {
            return None;
        };
        if id.is_empty() || !id.iter().all(|byte| byte.is_ascii_graphic()) {
            return None;
        }
        Some(Self {
            id: std::str::from_utf8(id).ok()?.into(),
            capabilities: u16::from_le_bytes([*low, *high]),
        })
    }

    pub fn supports(&self, capabilities: u16) -> bool {
        self.capabilities & capabilities == capabilities
    }

    /// Split the identifier into its stamped parts.
    pub fn stamp(&self) -> Option<BuildStamp> {
        BuildStamp::parse(&self.id)
    }
}

/// Firmware build identifier `<version>+<commit>.<YYYYMMDD>T<HHMM>Z`, written
/// by `firmware/tools/build.ps1` (for example `0.1.0+1a2b3c4.20261221T1430Z`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildStamp {
    pub version: String,
    pub commit: String,
    /// `2026-12-21 14:30 UTC`
    pub built: String,
}

impl BuildStamp {
    pub fn parse(id: &str) -> Option<Self> {
        let (version, rest) = id.split_once('+')?;
        let (commit, time) = rest.rsplit_once('.')?;
        let digits = time.strip_suffix('Z')?;
        let (date, clock) = digits.split_once('T')?;
        let numeric = |text: &str, len: usize| {
            text.len() == len && text.bytes().all(|byte| byte.is_ascii_digit())
        };
        if version.is_empty() || commit.is_empty() || !numeric(date, 8) || !numeric(clock, 4) {
            return None;
        }
        Some(Self {
            version: version.to_owned(),
            commit: commit.to_owned(),
            built: format!(
                "{}-{}-{} {}:{} UTC",
                &date[..4],
                &date[4..6],
                &date[6..],
                &clock[..2],
                &clock[2..]
            ),
        })
    }

    /// Find the stamp compiled into a firmware image (`@STADIA-BUILD@` marker).
    pub fn from_image(image: &[u8]) -> Option<Self> {
        const MARKER: &[u8] = b"@STADIA-BUILD@";
        let start = image.windows(MARKER.len()).position(|window| window == MARKER)?
            + MARKER.len();
        let end = image[start..]
            .iter()
            .position(|byte| !byte.is_ascii_graphic())
            .map_or(image.len(), |len| start + len);
        Self::parse(std::str::from_utf8(&image[start..end]).ok()?)
    }
}

pub fn parse_tuning(payload: &[u8]) -> Option<[u8; TUNING_LEN]> {
    let tuning: [u8; TUNING_LEN] = payload.try_into().ok()?;
    let maxima = [4, 40, 2, 99, 100, 100, 60, 60];
    if tuning[..8]
        .iter()
        .zip(maxima)
        .any(|(&value, max)| value > max)
        || tuning[3] >= tuning[4]
        || tuning[8..].iter().any(|&target| target >= 17)
    {
        return None;
    }
    Some(tuning)
}

#[derive(Debug, Clone, Copy)]
pub struct Telemetry {
    pub percent: Option<u8>,
    pub millivolts: Option<u16>,
    pub milliamps: Option<i16>,
    pub charging: Option<bool>,
    pub usb_power: Option<bool>,
    pub calibration: u8,
    /// Range calibration: 0 none, 1 capturing, 2 calibrated.
    pub range: u8,
    pub centers: [u16; 4],
}

impl Telemetry {
    pub fn parse(payload: &[u8]) -> Option<Self> {
        if payload.len() < 16 || payload[6] > 2 {
            return None;
        }
        let flags = payload[0];
        Some(Self {
            percent: (flags & 1 != 0 && payload[1] <= 100).then_some(payload[1]),
            millivolts: (flags & 2 != 0).then(|| u16::from_le_bytes([payload[2], payload[3]])),
            milliamps: (flags & 4 != 0).then(|| i16::from_le_bytes([payload[4], payload[5]])),
            charging: (flags & 8 != 0).then_some(flags & 16 != 0),
            usb_power: (flags & 8 != 0).then_some(flags & 32 != 0),
            calibration: payload[6],
            range: if payload[7] <= 2 { payload[7] } else { 0 },
            centers: std::array::from_fn(|axis| {
                let i = 8 + axis * 2;
                u16::from_le_bytes([payload[i], payload[i + 1]])
            }),
        })
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Info {
    pub proto: u8,
    pub fw: (u8, u8),
    pub profile: u8,
    pub profile_count: u8,
    pub nvm_loaded: bool,
    pub usb_xbox: bool,
}

impl Info {
    pub fn parse(p: &[u8]) -> Option<Info> {
        if p.len() < 6 {
            return None;
        }
        Some(Info {
            proto: p[0],
            fw: (p[1], p[2]),
            profile: p[3],
            profile_count: p[4],
            nvm_loaded: p[5] & 1 != 0,
            usb_xbox: p[5] & 2 != 0,
        })
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Settings {
    pub profile: u8,
    pub xbox_ble: bool,
    pub load_rc: i8,
}

impl Settings {
    pub fn ui_profile_index(self) -> u8 {
        if self.xbox_ble && self.profile == 3 {
            1
        } else {
            self.profile
        }
    }

    pub fn parse(p: &[u8]) -> Option<Settings> {
        if p.len() < 10 {
            return None;
        }
        Some(Settings {
            profile: p[0],
            xbox_ble: p[1] != 0,
            load_rc: p[9] as i8,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
