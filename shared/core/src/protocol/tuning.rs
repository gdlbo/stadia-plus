//! Tuning record schema (v1 and v2), share-code export/import, and global options.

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

pub const STICK_INVERT_LX: u8 = 1;
pub const STICK_INVERT_LY: u8 = 2;
pub const STICK_INVERT_RX: u8 = 4;
pub const STICK_INVERT_RY: u8 = 8;
pub const STICK_SWAP: u8 = 16;

pub const OPTION_BATTERY_ALERT: u8 = 1;
pub const OPTION_DEBUG: u8 = 2;
pub const OPTION_TOURNAMENT_LOCK: u8 = 4;
/// USB headphone audio drives the motors while the host sends no rumble.
pub const OPTION_AUDIO_RUMBLE: u8 = 8;

/// Calibration sub-commands of [`super::OP_CALIBRATE`]. An empty payload starts
/// center calibration; these select the range steps and the full reset.
pub const RANGE_START: u8 = 1;
pub const RANGE_FINISH: u8 = 2;
pub const RANGE_CANCEL: u8 = 3;
pub const RANGE_FORGET: u8 = 4;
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
        key::TRIGGER_HIGH
        | key::RIGHT_TRIGGER_HIGH
        | key::RUMBLE
        | key::TRIGGER_DIGITAL
        | key::RIGHT_TRIGGER_DIGITAL => 100,
        key::IDLE | key::IDLE_LINKED => 60,
        k if (key::REMAP..key::REMAP + 17).contains(&k) => 16,
        key::OUTER_DEADZONE | key::RIGHT_OUTER_DEADZONE | key::TURBO_RATE => 30,
        key::STICK_FLAGS => 31,
        key::DEADZONE_SHAPE | key::RIGHT_DEADZONE_SHAPE => 1,
        key::LEFT_EXPONENT
        | key::RIGHT_EXPONENT
        | key::LEFT_TRIGGER_EXPONENT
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
