//! Stadia HID configuration protocol v1 (see docs/hid-config-protocol.md).

mod host_log;
mod macros;
mod tuning;

pub use host_log::{format_host_log, HostLogEntry, HostLogPage};
pub use macros::{
    macro_write_payloads, MacroSlot, MacroStep, MACRO_BUTTONS, MACRO_FORBIDDEN_BITS,
    MACRO_MAX_STEPS, MACRO_SLOTS, MACRO_SLOT_BYTES, MACRO_STEP_BYTES, MACRO_VERSION,
};
pub use tuning::{
    export_record, extend_record, extend_record_v1, import_record, key, key_maximum, parse_record,
    parse_tuning, record_valid, record_write, Options, CALIBRATION_RESET, DEFAULT_EXTENSION,
    DEFAULT_RECORD, DEFAULT_TUNING, DEFAULT_V2_EXTENSION, EXPONENT_LINEAR, EXPONENT_MAX,
    EXPONENT_MIN, LEGACY_RECORD_LEN, OPTION_AUDIO_RUMBLE, OPTION_BATTERY_ALERT, OPTION_DEBUG,
    OPTION_TOURNAMENT_LOCK, RANGE_CANCEL, RANGE_FINISH, RANGE_FORGET, RANGE_START, RECORD_LEN,
    STICK_INVERT_LX, STICK_INVERT_LY, STICK_INVERT_RX, STICK_INVERT_RY, STICK_SWAP, TUNING_LEN,
};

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
pub const CAP_MACROS: u16 = 1 << 11;
/// Audio-to-rumble option bit in the global options.
pub const CAP_AUDIO_RUMBLE: u16 = 1 << 12;

pub const PROFILES: [&str; 5] = [
    "Switch Pro",
    "Xbox",
    "Stadia Classic",
    "Stadia BLE",
    "DualSense",
];

/// Profile descriptions in the current language, in [`PROFILES`] order.
/// Profile names themselves are not translated.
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
