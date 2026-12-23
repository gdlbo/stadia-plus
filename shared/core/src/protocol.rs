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
/// Host output-report log page, CAP_HOST_LOG. Request `[start]`: record
/// index counting from the oldest, or 0xFF to clear the log.
pub const OP_HOST_LOG: u8 = 0x2C;
/// Whole schema v2 tuning record of one profile, CAP_TUNING_V2. The v1 ops
/// above keep their 36-key size so older apps keep working.
pub const OP_GET_PROFILE_RECORD_V2: u8 = 0x2D;
/// Atomic write of a key range of one schema v2 record, CAP_TUNING_V2.
pub const OP_SET_PROFILE_RECORD_V2: u8 = 0x2E;
/// One macro slot image in chunks, CAP_MACROS. Request
/// `[slot, offset_lo, offset_hi]`, reply
/// `[slot, offset_lo, offset_hi, total_lo, total_hi, bytes...]`
/// (offset and total are little-endian u16).
pub const OP_GET_MACRO: u8 = 0x2F;
/// Chunked macro slot write, CAP_MACROS. Request
/// `[slot, offset_lo, offset_hi, flags, bytes...]`; flag bit 0 commits
/// the staged image (validate, store, save). Chunks go in order from offset 0.
pub const OP_SET_MACRO: u8 = 0x30;
pub const OP_NVM_DIAGNOSTICS: u8 = 0x70;

pub const CAP_TUNING: u16 = 1 << 0;
pub const CAP_TELEMETRY: u16 = 1 << 1;
pub const CAP_CALIBRATION: u16 = 1 << 2;
pub const CAP_RUMBLE: u16 = 1 << 3;
pub const CAP_PROFILE_TUNING: u16 = 1 << 4;
pub const CAP_RECORD: u16 = 1 << 5;
pub const CAP_RANGE_CALIBRATION: u16 = 1 << 6;
pub const CAP_OPTIONS: u16 = 1 << 7;
pub const CAP_HOST_LOG: u16 = 1 << 8;
pub const CAP_CALIBRATION_AUTOSAVE: u16 = 1 << 9;
/// Tuning schema v2: per-stick outer/anti/shape/exponent, per-trigger
/// deadzone/stop/curve/hair, SOCD, LED pattern, tournament lock option.
pub const CAP_TUNING_V2: u16 = 1 << 10;
/// Button macros (ops 0x2F/0x30).
pub const CAP_MACROS: u16 = 1 << 11;
/// Audio-to-rumble option bit in the global options.
pub const CAP_AUDIO_RUMBLE: u16 = 1 << 12;
pub const TUNING_LEN: usize = 25;
/// Schema v1 record: the 25 legacy keys plus the extension (keys 25..35).
pub const LEGACY_RECORD_LEN: usize = 36;
/// Full schema v2 record (keys 0..49).
pub const RECORD_LEN: usize = 50;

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
    // Schema v2. Keys 27/28/31 and 3/4/30 are the left stick and LT.
    pub const RIGHT_OUTER_DEADZONE: usize = 36;
    pub const RIGHT_ANTI_DEADZONE: usize = 37;
    pub const RIGHT_DEADZONE_SHAPE: usize = 38;
    /// Stick curve exponent x16 (8..48 = 0.50..3.00); 16 keeps the preset.
    pub const LEFT_EXPONENT: usize = 39;
    pub const RIGHT_EXPONENT: usize = 40;
    pub const RIGHT_TRIGGER_LOW: usize = 41;
    pub const RIGHT_TRIGGER_HIGH: usize = 42;
    pub const LEFT_TRIGGER_EXPONENT: usize = 43;
    pub const RIGHT_TRIGGER_EXPONENT: usize = 44;
    /// Hair trigger bits: 1 LT, 2 RT.
    pub const TRIGGER_HAIR: usize = 45;
    /// 0 off, 1 neutral, 2 last input, 3 up priority.
    pub const SOCD: usize = 46;
    pub const LED_PATTERN: usize = 47;
    pub const RIGHT_TRIGGER_DIGITAL: usize = 48;
    pub const V2_RESERVED: usize = 49;
}

/// Exponent key encoding: value / 16, linear at 16.
pub const EXPONENT_MIN: u8 = 8;
pub const EXPONENT_LINEAR: u8 = 16;
pub const EXPONENT_MAX: u8 = 48;

/// Stick flag bits of [`key::STICK_FLAGS`].
pub const STICK_INVERT_LX: u8 = 1;
pub const STICK_INVERT_LY: u8 = 2;
pub const STICK_INVERT_RX: u8 = 4;
pub const STICK_INVERT_RY: u8 = 8;
pub const STICK_SWAP: u8 = 16;

/// Global option bits.
pub const OPTION_BATTERY_ALERT: u8 = 1;
pub const OPTION_DEBUG: u8 = 2;
pub const OPTION_TOURNAMENT_LOCK: u8 = 4;
/// USB headphone audio drives the motors while the host sends no rumble.
pub const OPTION_AUDIO_RUMBLE: u8 = 8;

/// Calibration sub-commands of [`OP_CALIBRATE`]. An empty payload starts
/// center calibration; these select the range steps and the full reset.
pub const RANGE_START: u8 = 1;
pub const RANGE_FINISH: u8 = 2;
pub const RANGE_CANCEL: u8 = 3;
pub const RANGE_FORGET: u8 = 4;
/// Reset center and range calibration to factory values.
pub const CALIBRATION_RESET: u8 = 5;

pub const DEFAULT_TUNING: [u8; TUNING_LEN] = [
    4, 0, 0, 0, 100, 100, 3, 10, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16,
];

pub const DEFAULT_EXTENSION: [u8; LEGACY_RECORD_LEN - TUNING_LEN] =
    [0, 0, 0, 0, 0, 30, 0, 0, 0, 0, 10];

pub const DEFAULT_V2_EXTENSION: [u8; RECORD_LEN - LEGACY_RECORD_LEN] =
    [0, 0, 0, 16, 16, 0, 100, 16, 16, 0, 0, 0, 30, 0];

pub const DEFAULT_RECORD: [u8; RECORD_LEN] = {
    let mut record = [0u8; RECORD_LEN];
    let mut i = 0;
    while i < TUNING_LEN {
        record[i] = DEFAULT_TUNING[i];
        i += 1;
    }
    while i < LEGACY_RECORD_LEN {
        record[i] = DEFAULT_EXTENSION[i - TUNING_LEN];
        i += 1;
    }
    while i < RECORD_LEN {
        record[i] = DEFAULT_V2_EXTENSION[i - LEGACY_RECORD_LEN];
        i += 1;
    }
    record
};

/// Upper bound of every record key, as the firmware validates it.
pub fn key_maximum(key: usize) -> u8 {
    match key {
        key::LED => 4,
        key::DEADZONE | key::RIGHT_DEADZONE | key::ANTI_DEADZONE | key::RIGHT_ANTI_DEADZONE => 40,
        key::CURVE | key::RIGHT_CURVE => 2,
        key::TRIGGER_LOW | key::RIGHT_TRIGGER_LOW => 99,
        key::TRIGGER_HIGH | key::RIGHT_TRIGGER_HIGH | key::RUMBLE | key::TRIGGER_DIGITAL
        | key::RIGHT_TRIGGER_DIGITAL => 100,
        key::IDLE | key::IDLE_LINKED => 60,
        k if (key::REMAP..key::REMAP + 17).contains(&k) => 16,
        key::OUTER_DEADZONE | key::RIGHT_OUTER_DEADZONE | key::TURBO_RATE => 30,
        key::STICK_FLAGS => 31,
        key::DEADZONE_SHAPE | key::RIGHT_DEADZONE_SHAPE => 1,
        key::LEFT_EXPONENT | key::RIGHT_EXPONENT | key::LEFT_TRIGGER_EXPONENT
        | key::RIGHT_TRIGGER_EXPONENT => EXPONENT_MAX,
        key::TRIGGER_HAIR | key::SOCD => 3,
        key::LED_PATTERN => 6,
        k if k == key::TURBO || k == key::TURBO + 1 => 255,
        k if k == key::TURBO + 2 => 1,
        _ => 0,
    }
}

/// Same rules as the firmware's `a20_valid`.
pub fn record_valid(record: &[u8; RECORD_LEN]) -> bool {
    record
        .iter()
        .enumerate()
        .all(|(key, &value)| value <= key_maximum(key))
        && record[key::TRIGGER_LOW] < record[key::TRIGGER_HIGH]
        && record[key::TRIGGER_HIGH] >= 1
        && record[key::TRIGGER_DIGITAL] >= 1
        && record[key::TURBO_RATE] >= 2
        && record[key::RIGHT_TRIGGER_LOW] < record[key::RIGHT_TRIGGER_HIGH]
        && record[key::RIGHT_TRIGGER_HIGH] >= 1
        && record[key::RIGHT_TRIGGER_DIGITAL] >= 1
        && [
            key::LEFT_EXPONENT,
            key::RIGHT_EXPONENT,
            key::LEFT_TRIGGER_EXPONENT,
            key::RIGHT_TRIGGER_EXPONENT,
        ]
        .iter()
        .all(|&k| record[k] >= EXPONENT_MIN)
}

/// Fill the schema v2 keys the way the firmware migrates a v1 record: the
/// right stick and RT inherit the values that used to be shared, exponents
/// stay linear and the new modes stay off.
fn v2_defaults(record: &mut [u8; RECORD_LEN]) {
    record[key::RIGHT_OUTER_DEADZONE] = record[key::OUTER_DEADZONE];
    record[key::RIGHT_ANTI_DEADZONE] = record[key::ANTI_DEADZONE];
    record[key::RIGHT_DEADZONE_SHAPE] = record[key::DEADZONE_SHAPE];
    record[key::RIGHT_TRIGGER_LOW] = record[key::TRIGGER_LOW];
    record[key::RIGHT_TRIGGER_HIGH] = record[key::TRIGGER_HIGH];
    record[key::RIGHT_TRIGGER_DIGITAL] = record[key::TRIGGER_DIGITAL];
}

/// Extend a schema v1 record to schema v2 with migrated defaults.
pub fn extend_record_v1(legacy: &[u8; LEGACY_RECORD_LEN]) -> [u8; RECORD_LEN] {
    let mut record = DEFAULT_RECORD;
    record[..LEGACY_RECORD_LEN].copy_from_slice(legacy);
    v2_defaults(&mut record);
    record
}

/// Extend a legacy 25-key record the way the firmware does: extension
/// defaults, the right stick inheriting the single deadzone and curve.
pub fn extend_record(legacy: &[u8; TUNING_LEN]) -> [u8; RECORD_LEN] {
    let mut record = DEFAULT_RECORD;
    record[..TUNING_LEN].copy_from_slice(legacy);
    record[key::RIGHT_DEADZONE] = legacy[key::DEADZONE];
    record[key::RIGHT_CURVE] = legacy[key::CURVE];
    v2_defaults(&mut record);
    record
}

/// Reply of the record ops: `[profile, size, record...]`. A schema v1
/// reply (36 keys, older firmware) is extended with migrated defaults.
pub fn parse_record(payload: &[u8]) -> Option<(u8, [u8; RECORD_LEN])> {
    let [profile, size, rest @ ..] = payload else {
        return None;
    };
    if *profile >= 5 || rest.len() < usize::from(*size) {
        return None;
    }
    let record = match usize::from(*size) {
        RECORD_LEN => rest[..RECORD_LEN].try_into().ok()?,
        LEGACY_RECORD_LEN => {
            let legacy: [u8; LEGACY_RECORD_LEN] = rest[..LEGACY_RECORD_LEN].try_into().ok()?;
            extend_record_v1(&legacy)
        }
        _ => return None,
    };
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

/// Parse [`export_record`] output (whitespace ignored). Legacy 25-key and
/// schema v1 36-key exports are extended like old NVM records.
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
        LEGACY_RECORD_LEN => extend_record_v1(&data.try_into().ok()?),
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
        Some(Self {
            value: *value,
            supported: *supported,
            console_active: *active != 0,
        })
    }

    pub fn has(&self, bit: u8) -> bool {
        self.value & bit != 0
    }
}

/// One host output report from the firmware log ([`OP_HOST_LOG`]).
/// Identical consecutive packets coalesce into one entry: `repeats` is
/// how many packets it stands for and `seq` is the first one's sequence
/// number (seq grows by one per packet, so the next entry's seq jumps
/// by `repeats`). Only the first 12 packet bytes are kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HostLogEntry {
    pub seq: u16,
    pub repeats: u16,
    /// 0 USB interrupt OUT, 1 USB EP0 SET_REPORT, 2 Bluetooth.
    pub transport: u8,
    /// Firmware profile: 0 Switch, 1 Xbox, 2 Stadia, 3 Stadia BLE,
    /// 4 DualSense (the Xbox-shaped identities report 1).
    pub profile: u8,
    /// 0 rejected, 1 accepted without a motor command, 2 accepted with
    /// the motors left nonzero, 3 accepted with the motors left zero.
    pub result: u8,
    /// Packet length, capped at 255.
    pub len: u8,
    pub data: [u8; 12],
}

/// One reply page of [`OP_HOST_LOG`]: at most 2 entries, starting at
/// `start` counting from the oldest of `total` records. `out`/`bad`
/// are the wired accepted/rejected counters (16-bit truncated). Fetch
/// pages at `start`, `start + entries.len()`, ... until `total`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostLogPage {
    pub total: u8,
    pub start: u8,
    pub out: u16,
    pub bad: u16,
    pub entries: Vec<HostLogEntry>,
}

impl HostLogPage {
    pub fn parse(payload: &[u8]) -> Option<Self> {
        let [1, total, start, count, out_lo, out_hi, bad_lo, bad_hi, rest @ ..] = payload else {
            return None;
        };
        let (total, start, count) = (*total, *start, *count);
        if total > 32 || count > 2 || rest.len() < usize::from(count) * 20 {
            return None;
        }
        // An empty page may start past the end; a non-empty one may not.
        if count > 0 && u16::from(start) + u16::from(count) > u16::from(total) {
            return None;
        }
        let mut entries = Vec::with_capacity(usize::from(count));
        for record in rest[..usize::from(count) * 20].chunks_exact(20) {
            let entry = HostLogEntry {
                seq: u16::from_le_bytes([record[0], record[1]]),
                repeats: u16::from_le_bytes([record[2], record[3]]),
                transport: record[4],
                profile: record[5],
                result: record[6],
                len: record[7],
                data: record[8..20].try_into().ok()?,
            };
            if entry.repeats == 0 {
                return None;
            }
            entries.push(entry);
        }
        Some(Self {
            total,
            start,
            out: u16::from_le_bytes([*out_lo, *out_hi]),
            bad: u16::from_le_bytes([*bad_lo, *bad_hi]),
            entries,
        })
    }
}

/// Human-readable host log for diagnostics screens and bug reports:
///
/// ```text
/// out=123 bad=4
/// #12 x50 usb-out profile=switch result=accepted+rumble len=64 data=10 00 ...
/// ```
pub fn format_host_log(entries: &[HostLogEntry], out: u16, bad: u16) -> String {
    use std::fmt::Write as _;

    let mut text = format!("out={out} bad={bad}");
    if entries.is_empty() {
        text.push_str("\n(empty)");
    }
    for entry in entries {
        let transport = match entry.transport {
            0 => "usb-out".to_owned(),
            1 => "usb-ep0".to_owned(),
            2 => "bluetooth".to_owned(),
            other => format!("transport-{other}"),
        };
        let profile = match entry.profile {
            0 => "switch".to_owned(),
            1 => "xbox".to_owned(),
            2 => "stadia".to_owned(),
            3 => "stadia-ble".to_owned(),
            4 => "dualsense".to_owned(),
            other => format!("unknown-{other}"),
        };
        let result = match entry.result {
            0 => "rejected".to_owned(),
            1 => "accepted".to_owned(),
            2 => "accepted+rumble".to_owned(),
            3 => "accepted+motors-zero".to_owned(),
            other => format!("unknown-{other}"),
        };
        let shown = usize::from(entry.len).min(entry.data.len());
        let mut data = entry.data[..shown]
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<Vec<_>>()
            .join(" ");
        if shown == 0 {
            data.push('-');
        } else if usize::from(entry.len) > shown {
            data.push_str(" ...");
        }
        let _ = write!(
            text,
            "\n#{} x{} {transport} profile={profile} result={result} len={} data={data}",
            entry.seq, entry.repeats, entry.len
        );
    }
    text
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
        8 => "Tournament lock is on: hold Capture + Options + Menu on the controller to unlock",
        _ => "ERROR",
    }
}

/// Status for display: machine-readable codes stay as-is, the
/// human-readable statuses (7, 8) are translated.
pub fn status_message(s: u8) -> String {
    if s == 7 || s == 8 {
        t(status_name(s))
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
    let tag = if (OP_BUILD..=OP_SET_MACRO).contains(&op) || (op == OP_SAVE && tagged_save) {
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
        let start = image
            .windows(MARKER.len())
            .position(|window| window == MARKER)?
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

    fn page_payload() -> Vec<u8> {
        // ver, total, start, count, out=0x1234, bad=7, then two records.
        let mut payload = vec![1, 3, 0, 2, 0x34, 0x12, 7, 0];
        // seq 12, x50, usb-out, switch, accepted+rumble, len 64.
        payload.extend([12, 0, 50, 0, 0, 0, 2, 64]);
        payload.extend([0x10, 0x00, 0x74, 0xc8, 0x3d, 0x72, 0, 0, 0, 0, 0, 0]);
        // seq 62, x1, usb-ep0, switch, accepted, len 12.
        payload.extend([62, 0, 1, 0, 1, 0, 1, 12]);
        payload.extend([0x01, 0, 0, 0x01, 0x40, 0x40, 0, 0x01, 0x40, 0x40, 0x48, 0x01]);
        payload
    }

    #[test]
    fn host_log_page_parses() {
        let page = HostLogPage::parse(&page_payload()).unwrap();
        assert_eq!((page.total, page.start, page.out, page.bad), (3, 0, 0x1234, 7));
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
        assert!(HostLogPage::parse(&[]).is_none());
        let mut bad = page_payload();
        bad[0] = 2; // version
        assert!(HostLogPage::parse(&bad).is_none());
        let mut bad = page_payload();
        bad[3] = 3; // more than a page holds
        assert!(HostLogPage::parse(&bad).is_none());
        let mut bad = page_payload();
        bad[1] = 1; // count runs past total
        assert!(HostLogPage::parse(&bad).is_none());
        let mut bad = page_payload();
        bad[10] = 0;
        bad[11] = 0; // repeats 0
        assert!(HostLogPage::parse(&bad).is_none());
        assert!(HostLogPage::parse(&page_payload()[..20]).is_none()); // truncated record
    }

    #[test]
    fn host_log_formats() {
        let page = HostLogPage::parse(&page_payload()).unwrap();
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
        let (request, tag) = request_frame(OP_HOST_LOG, &[0], false);
        assert_ne!(tag, 0);
        assert_eq!(request[62], tag);
        let response = parse(&request).unwrap();
        assert_eq!((response.op, response.tag), (OP_HOST_LOG, tag));
        assert_eq!(response.payload, [0]);
        let build = BuildInfo::parse(&[1, 0xFF, 0x01, b'x']).unwrap();
        assert!(build.supports(CAP_HOST_LOG | CAP_OPTIONS));
    }
}

/// Button macros (firmware `macro.h`): 4 slots of up to 32 steps. The
/// slot image below is the NVM record itself, CRC included, transferred
/// in chunks with [`OP_GET_MACRO`]/[`OP_SET_MACRO`].
pub const MACRO_SLOTS: usize = 4;
pub const MACRO_MAX_STEPS: usize = 32;
pub const MACRO_STEP_BYTES: usize = 10;
pub const MACRO_SLOT_BYTES: usize = 8 + MACRO_MAX_STEPS * MACRO_STEP_BYTES + 4;
pub const MACRO_VERSION: u8 = 1;
/// Canonical buttons in a macro mask (the remap order).
pub const MACRO_BUTTONS: usize = 17;
/// Stadia and Assistant: their chords belong to controller gestures, so
/// they cannot trigger or appear in a macro.
pub const MACRO_FORBIDDEN_BITS: u32 = (1 << 10) | (1 << 16);

/// One macro step: buttons held, stick and trigger positions as
/// percentages (sticks -100..100, triggers 0..100), for `duration_ms`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MacroStep {
    pub buttons: u32,
    pub lx: i8,
    pub ly: i8,
    pub rx: i8,
    pub ry: i8,
    pub lt: u8,
    pub rt: u8,
    pub duration_ms: u16,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MacroSlot {
    pub enabled: bool,
    /// Canonical button mask of the trigger chord.
    pub trigger: u32,
    pub steps: Vec<MacroStep>,
}

fn macro_crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xEDB8_8320 & 0u32.wrapping_sub(crc & 1));
        }
    }
    !crc
}

impl MacroSlot {
    /// Same rules as the firmware's `macro_slot_valid` (without the CRC,
    /// which only the stored image carries).
    pub fn valid(&self) -> bool {
        if self.steps.len() > MACRO_MAX_STEPS {
            return false;
        }
        let mask_ok = |mask: u32| {
            mask & !((1 << MACRO_BUTTONS) - 1) == 0 && mask & MACRO_FORBIDDEN_BITS == 0
        };
        if !mask_ok(self.trigger) || (!self.steps.is_empty() && self.trigger == 0) {
            return false;
        }
        let mut total_ms = 0u32;
        for step in &self.steps {
            if !mask_ok(step.buttons)
                || [step.lx, step.ly, step.rx, step.ry]
                    .iter()
                    .any(|&v| !(-100..=100).contains(&v))
                || step.lt > 100
                || step.rt > 100
                || step.duration_ms == 0
                || step.duration_ms % 10 != 0
                || step.duration_ms > 2550
            {
                return false;
            }
            total_ms += u32::from(step.duration_ms);
        }
        total_ms <= 30_000
    }

    /// The stored slot image: header, 32 step slots (unused zeroed), CRC.
    pub fn encode(&self) -> [u8; MACRO_SLOT_BYTES] {
        let mut image = [0u8; MACRO_SLOT_BYTES];
        image[0] = MACRO_VERSION;
        image[1] = self.steps.len() as u8;
        image[2..5].copy_from_slice(&self.trigger.to_le_bytes()[..3]);
        image[5] = u8::from(self.enabled);
        for (i, step) in self.steps.iter().enumerate() {
            let at = 8 + i * MACRO_STEP_BYTES;
            image[at..at + 3].copy_from_slice(&step.buttons.to_le_bytes()[..3]);
            image[at + 3] = step.lx as u8;
            image[at + 4] = step.ly as u8;
            image[at + 5] = step.rx as u8;
            image[at + 6] = step.ry as u8;
            image[at + 7] = step.lt;
            image[at + 8] = step.rt;
            image[at + 9] = (step.duration_ms / 10) as u8;
        }
        let crc = macro_crc32(&image[..MACRO_SLOT_BYTES - 4]);
        image[MACRO_SLOT_BYTES - 4..].copy_from_slice(&crc.to_le_bytes());
        image
    }

    /// Parse a stored slot image. A slot with a bad CRC or version reads
    /// as empty, matching the firmware.
    pub fn decode(image: &[u8]) -> Option<Self> {
        if image.len() != MACRO_SLOT_BYTES
            || image[0] != MACRO_VERSION
            || image[5] & !1 != 0
            || image[6] != 0
            || image[7] != 0
        {
            return None;
        }
        let stored = u32::from_le_bytes(image[MACRO_SLOT_BYTES - 4..].try_into().ok()?);
        if stored != macro_crc32(&image[..MACRO_SLOT_BYTES - 4]) {
            return None;
        }
        let count = usize::from(image[1]);
        if count > MACRO_MAX_STEPS {
            return None;
        }
        let mask = |at: usize| {
            u32::from(image[at]) | u32::from(image[at + 1]) << 8 | u32::from(image[at + 2]) << 16
        };
        let steps = (0..count)
            .map(|i| {
                let at = 8 + i * MACRO_STEP_BYTES;
                MacroStep {
                    buttons: mask(at),
                    lx: image[at + 3] as i8,
                    ly: image[at + 4] as i8,
                    rx: image[at + 5] as i8,
                    ry: image[at + 6] as i8,
                    lt: image[at + 7],
                    rt: image[at + 8],
                    duration_ms: u16::from(image[at + 9]) * 10,
                }
            })
            .collect();
        let slot = Self {
            enabled: image[5] & 1 != 0,
            trigger: mask(2),
            steps,
        };
        slot.valid().then_some(slot)
    }
}

/// Payloads of [`OP_SET_MACRO`] staging `image` into `slot`: chunks of at
/// most 52 bytes, the last one flagged as the commit.
pub fn macro_write_payloads(slot: u8, image: &[u8; MACRO_SLOT_BYTES]) -> Vec<Vec<u8>> {
    let mut payloads = Vec::new();
    let mut offset = 0usize;
    loop {
        let chunk = (MACRO_SLOT_BYTES - offset).min(52);
        let last = offset + chunk == MACRO_SLOT_BYTES;
        let mut payload = vec![
            slot,
            offset as u8,
            (offset >> 8) as u8,
            u8::from(last),
        ];
        payload.extend_from_slice(&image[offset..offset + chunk]);
        payloads.push(payload);
        offset += chunk;
        if last {
            return payloads;
        }
    }
}
