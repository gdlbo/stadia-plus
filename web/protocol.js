// Port of shared/core/src/protocol.rs (stadia-core) and the image checks
// from desktop/src/tools_data.rs. Keep in sync with the Rust originals.

export const MAGIC = 0x5a;
export const REPORT_ID = 0x10;
export const REPORT_SIZE = 64;

export const OP = {
  INFO: 0x01,
  GET: 0x02,
  SET_PROFILE: 0x03,
  SET_OPTION: 0x04,
  SAVE: 0x05,
  RESET: 0x06,
  SDP: 0x0a,
  BUILD: 0x20,
  GET_TUNING: 0x21,
  SET_TUNING: 0x22,
  TELEMETRY: 0x23,
  CALIBRATE: 0x24,
  TEST_RUMBLE: 0x25,
  GET_PROFILE_TUNING: 0x26,
  SET_PROFILE_TUNING: 0x27,
  GET_PROFILE_RECORD: 0x28,
  SET_PROFILE_RECORD: 0x29,
  GET_OPTIONS: 0x2a,
  SET_OPTIONS: 0x2b,
  HOST_LOG: 0x2c,
  GET_PROFILE_RECORD_V2: 0x2d,
  SET_PROFILE_RECORD_V2: 0x2e,
  GET_MACRO: 0x2f,
  SET_MACRO: 0x30,
  NVM_DIAGNOSTICS: 0x70,
};

export const CAP = {
  TUNING: 1,
  TELEMETRY: 2,
  CALIBRATION: 4,
  RUMBLE: 8,
  PROFILE_TUNING: 16,
  RECORD: 32,
  RANGE_CALIBRATION: 64,
  OPTIONS: 128,
  HOST_LOG: 1 << 8,
  CALIBRATION_AUTOSAVE: 1 << 9,
  TUNING_V2: 1 << 10,
  MACROS: 1 << 11,
  AUDIO_RUMBLE: 1 << 12,
};

export const OPTION = {
  BATTERY_ALERT: 1,
  DEBUG: 2,
  TOURNAMENT_LOCK: 4,
  AUDIO_RUMBLE: 8,
};

export const TUNING_LEN = 25;
export const LEGACY_RECORD_LEN = 36;
export const RECORD_LEN = 50;

export const KEY = {
  LED: 0,
  DEADZONE: 1,
  CURVE: 2,
  TRIGGER_LOW: 3,
  TRIGGER_HIGH: 4,
  RUMBLE: 5,
  IDLE: 6,
  IDLE_LINKED: 7,
  REMAP: 8,
  RIGHT_DEADZONE: 25,
  RIGHT_CURVE: 26,
  OUTER_DEADZONE: 27,
  ANTI_DEADZONE: 28,
  STICK_FLAGS: 29,
  TRIGGER_DIGITAL: 30,
  DEADZONE_SHAPE: 31,
  TURBO: 32,
  TURBO_RATE: 35,
  RIGHT_OUTER_DEADZONE: 36,
  RIGHT_ANTI_DEADZONE: 37,
  RIGHT_DEADZONE_SHAPE: 38,
  LEFT_EXPONENT: 39,
  RIGHT_EXPONENT: 40,
  RIGHT_TRIGGER_LOW: 41,
  RIGHT_TRIGGER_HIGH: 42,
  LEFT_TRIGGER_EXPONENT: 43,
  RIGHT_TRIGGER_EXPONENT: 44,
  TRIGGER_HAIR: 45,
  SOCD: 46,
  LED_PATTERN: 47,
  RIGHT_TRIGGER_DIGITAL: 48,
  V2_RESERVED: 49,
};

export const EXPONENT_MIN = 8;
export const EXPONENT_MAX = 48;

export const DEFAULT_TUNING = [
  4, 0, 0, 0, 100, 100, 3, 10, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14,
  15, 16,
];
export const DEFAULT_EXTENSION = [0, 0, 0, 0, 0, 30, 0, 0, 0, 0, 10];
export const DEFAULT_V2_EXTENSION = [
  0, 0, 0, 16, 16, 0, 100, 16, 16, 0, 0, 0, 30, 0,
];
export const DEFAULT_RECORD = new Uint8Array([
  ...DEFAULT_TUNING,
  ...DEFAULT_EXTENSION,
  ...DEFAULT_V2_EXTENSION,
]);

export const PROFILES = [
  "Switch Pro",
  "Xbox",
  "Stadia Classic",
  "Stadia BLE",
  "DualSense",
];

// Known profile VID/PIDs from desktop/src/hid.rs
// is_configuration_interface(), narrowed to the vendor collection.
const KNOWN = [
  [0x18d1, 0x9400],
  [0x057e, 0x2009],
  [0x054c, 0x0ce6],
  [0x045e, 0x028e],
  [0x045e, 0x5d10],
  [0x045e, 0x0b13],
  [0x045e, 0x0b20],
];
export const CONFIG_FILTERS = KNOWN.map(([vendorId, productId]) => ({
  vendorId,
  productId,
  usagePage: 0xff00,
  usage: 0x01,
}));

// Mirror of stadia_core::fuse_checks flash battery gate: a known level
// below the minimum blocks flashing, an unknown level (already in SDP,
// stock firmware) only warns so recovery flashing stays possible.
export const MIN_FLASH_BATTERY_PERCENT = 10;
export function flashBatteryCheck(percent) {
  if (percent == null) return "unknown";
  return percent >= MIN_FLASH_BATTERY_PERCENT ? "ok" : "low";
}

export const SDP_ID = { vendorId: 0x1fc9, productId: 0x0135 };
export const FLASHLOADER_ID = { vendorId: 0x15a2, productId: 0x0073 };

export function keyMaximum(key) {
  switch (key) {
    case KEY.LED:
      return 4;
    case KEY.DEADZONE:
    case KEY.RIGHT_DEADZONE:
    case KEY.ANTI_DEADZONE:
    case KEY.RIGHT_ANTI_DEADZONE:
      return 40;
    case KEY.CURVE:
    case KEY.RIGHT_CURVE:
      return 2;
    case KEY.TRIGGER_LOW:
    case KEY.RIGHT_TRIGGER_LOW:
      return 99;
    case KEY.TRIGGER_HIGH:
    case KEY.RIGHT_TRIGGER_HIGH:
    case KEY.RUMBLE:
    case KEY.TRIGGER_DIGITAL:
    case KEY.RIGHT_TRIGGER_DIGITAL:
      return 100;
    case KEY.IDLE:
    case KEY.IDLE_LINKED:
      return 60;
    case KEY.OUTER_DEADZONE:
    case KEY.RIGHT_OUTER_DEADZONE:
    case KEY.TURBO_RATE:
      return 30;
    case KEY.STICK_FLAGS:
      return 31;
    case KEY.DEADZONE_SHAPE:
    case KEY.RIGHT_DEADZONE_SHAPE:
      return 1;
    case KEY.LEFT_EXPONENT:
    case KEY.RIGHT_EXPONENT:
    case KEY.LEFT_TRIGGER_EXPONENT:
    case KEY.RIGHT_TRIGGER_EXPONENT:
      return EXPONENT_MAX;
    case KEY.TRIGGER_HAIR:
    case KEY.SOCD:
      return 3;
    case KEY.LED_PATTERN:
      return 6;
    case KEY.TURBO:
    case KEY.TURBO + 1:
      return 255;
    case KEY.TURBO + 2:
      return 1;
    default:
      return key >= KEY.REMAP && key < KEY.REMAP + 17 ? 16 : 0;
  }
}

export function recordValid(record) {
  if (record.length !== RECORD_LEN) return false;
  for (let k = 0; k < RECORD_LEN; k++)
    if (record[k] > keyMaximum(k)) return false;
  return (
    record[KEY.TRIGGER_LOW] < record[KEY.TRIGGER_HIGH] &&
    record[KEY.TRIGGER_HIGH] >= 1 &&
    record[KEY.TRIGGER_DIGITAL] >= 1 &&
    record[KEY.TURBO_RATE] >= 2 &&
    record[KEY.RIGHT_TRIGGER_LOW] < record[KEY.RIGHT_TRIGGER_HIGH] &&
    record[KEY.RIGHT_TRIGGER_HIGH] >= 1 &&
    record[KEY.RIGHT_TRIGGER_DIGITAL] >= 1 &&
    [
      KEY.LEFT_EXPONENT,
      KEY.RIGHT_EXPONENT,
      KEY.LEFT_TRIGGER_EXPONENT,
      KEY.RIGHT_TRIGGER_EXPONENT,
    ].every((k) => record[k] >= EXPONENT_MIN)
  );
}

function v2Defaults(record) {
  record[KEY.RIGHT_OUTER_DEADZONE] = record[KEY.OUTER_DEADZONE];
  record[KEY.RIGHT_ANTI_DEADZONE] = record[KEY.ANTI_DEADZONE];
  record[KEY.RIGHT_DEADZONE_SHAPE] = record[KEY.DEADZONE_SHAPE];
  record[KEY.RIGHT_TRIGGER_LOW] = record[KEY.TRIGGER_LOW];
  record[KEY.RIGHT_TRIGGER_HIGH] = record[KEY.TRIGGER_HIGH];
  record[KEY.RIGHT_TRIGGER_DIGITAL] = record[KEY.TRIGGER_DIGITAL];
  return record;
}

export function extendRecordV1(legacy) {
  const record = new Uint8Array(DEFAULT_RECORD);
  record.set(legacy.subarray(0, LEGACY_RECORD_LEN));
  return v2Defaults(record);
}

export function extendRecord(legacy) {
  const record = new Uint8Array(DEFAULT_RECORD);
  record.set(legacy.subarray(0, TUNING_LEN));
  record[KEY.RIGHT_DEADZONE] = legacy[KEY.DEADZONE];
  record[KEY.RIGHT_CURVE] = legacy[KEY.CURVE];
  return v2Defaults(record);
}

export function parseRecord(payload) {
  if (payload.length < 2) return null;
  const [profile, size] = payload;
  if (profile >= 5 || payload.length < 2 + size) return null;
  let record = null;
  if (size === RECORD_LEN) record = payload.slice(2, 2 + RECORD_LEN);
  else if (size === LEGACY_RECORD_LEN) {
    record = extendRecordV1(payload.slice(2, 2 + LEGACY_RECORD_LEN));
  }
  return record && recordValid(record) ? { profile, record } : null;
}

export function recordWrite(profile, first, values) {
  if (first + values.length > RECORD_LEN || values.length > 56)
    throw new Error("record write out of range");
  const payload = new Uint8Array(3 + values.length);
  payload.set([profile, first, values.length]);
  payload.set(values, 3);
  return payload;
}

const EXPORT_PREFIX = "STADIA1-";

export function exportRecord(record) {
  let sum = 0,
    text = EXPORT_PREFIX;
  for (const byte of record) {
    sum = (sum + byte) & 0xff;
    text += byte.toString(16).toUpperCase().padStart(2, "0");
  }
  return text + (sum ^ 0xa5).toString(16).toUpperCase().padStart(2, "0");
}

export function importRecord(text) {
  const compact = text.replace(/\s+/g, "");
  if (!compact.startsWith(EXPORT_PREFIX)) return null;
  const hex = compact.slice(EXPORT_PREFIX.length);
  if (!/^[0-9a-fA-F]+$/.test(hex) || hex.length % 2) return null;
  const bytes = new Uint8Array(hex.length / 2);
  for (let i = 0; i < bytes.length; i++)
    bytes[i] = parseInt(hex.slice(i * 2, i * 2 + 2), 16);
  if (!bytes.length) return null;
  const data = bytes.subarray(0, -1);
  const sum = data.reduce((a, b) => (a + b) & 0xff, 0);
  if (bytes[bytes.length - 1] !== (sum ^ 0xa5)) return null;
  let record = null;
  if (data.length === RECORD_LEN) record = new Uint8Array(data);
  else if (data.length === LEGACY_RECORD_LEN) record = extendRecordV1(data);
  else if (data.length === TUNING_LEN && parseTuning(data))
    record = extendRecord(data);
  return record && recordValid(record) ? record : null;
}

export function parseOptions(p) {
  if (p.length < 3) return null;
  return { value: p[0], supported: p[1], consoleActive: p[2] !== 0 };
}

export function statusName(s) {
  return (
    {
      0: "OK",
      1: "BAD_MAGIC",
      2: "BAD_CRC",
      3: "UNKNOWN_OP",
      4: "BAD_ARG",
      5: "BUSY",
      6: "NOT_SUPPORTED",
      7: "Pair the controller in Bluetooth settings, then reconnect",
      8: "Tournament lock is on: hold Capture + Options + Menu on the controller to unlock",
    }[s] || "ERROR"
  );
}

export function frame(op, payload = new Uint8Array(0)) {
  if (payload.length > 59) throw new Error("payload too long");
  const b = new Uint8Array(REPORT_SIZE);
  b[0] = MAGIC;
  b[1] = op;
  b[2] = payload.length;
  b.set(payload, 3);
  let x = 0;
  for (let i = 0; i < REPORT_SIZE - 1; i++) x ^= b[i];
  b[REPORT_SIZE - 1] = x;
  return b;
}

let nextTag = 0;
export function requestFrame(
  op,
  payload = new Uint8Array(0),
  taggedSave = false,
) {
  const request = frame(op, payload);
  let tag = 0;
  if (
    (op >= OP.BUILD && op <= OP.SET_MACRO) ||
    (op === OP.SAVE && taggedSave)
  ) {
    do {
      nextTag = (nextTag + 1) & 0xff;
    } while (nextTag === 0);
    tag = nextTag;
  }
  request[62] = tag;
  request[63] ^= tag;
  return { request, tag };
}

export function parseResponse(buf) {
  if (buf.length < REPORT_SIZE) throw new Error("short report");
  const b = buf.slice(0, REPORT_SIZE);
  if (b[0] !== MAGIC) throw new Error("bad magic");
  let x = 0;
  for (let i = 0; i < REPORT_SIZE - 1; i++) x ^= b[i];
  if (b[REPORT_SIZE - 1] !== x) throw new Error("bad checksum");
  const op = b[1],
    n = b[2];
  if (n > 59) throw new Error("bad length");
  if (op === 0xff) {
    if (n < 2) throw new Error("short error payload");
    return { op: b[4], payload: new Uint8Array(0), status: b[3], tag: b[62] };
  }
  return { op, payload: b.slice(3, 3 + n), status: 0, tag: b[62] };
}

export function responseMatches(r, requestOp, tag) {
  return (
    (r.op === requestOp || r.op === (requestOp | 0x80)) &&
    (r.tag === tag ||
      (requestOp === OP.BUILD &&
        r.tag === 0 &&
        (r.status === 3 || r.status === 6)) ||
      // HOST_LOG firmware may not echo the request tag yet; accept an
      // untagged reply and let the caller check the page start instead.
      (requestOp === OP.HOST_LOG && r.tag === 0))
  );
}

export function parseInfo(p) {
  if (p.length < 6) return null;
  return {
    proto: p[0],
    fw: [p[1], p[2]],
    profile: p[3],
    profileCount: p[4],
    nvmLoaded: (p[5] & 1) !== 0,
    usbXbox: (p[5] & 2) !== 0,
  };
}

export function parseBuild(p) {
  if (p.length < 4 || p[0] !== 1) return null;
  const id = p.slice(3);
  if (!id.length || ![...id].every((c) => c > 0x20 && c < 0x7f)) return null;
  return { id: new TextDecoder().decode(id), capabilities: p[1] | (p[2] << 8) };
}

export function parseBuildStamp(id) {
  const m = /^([^+\s]+)\+([^.\s]+)\.(\d{8})T(\d{4})Z$/.exec(id);
  if (!m) return null;
  const [, version, commit, date, clock] = m;
  return {
    version,
    commit,
    built: `${date.slice(0, 4)}-${date.slice(4, 6)}-${date.slice(6)} ${clock.slice(0, 2)}:${clock.slice(2)} UTC`,
  };
}

export function buildStampFromImage(image) {
  const marker = new TextEncoder().encode("@STADIA-BUILD@");
  outer: for (let i = 0; i + marker.length <= image.length; i++) {
    for (let j = 0; j < marker.length; j++)
      if (image[i + j] !== marker[j]) continue outer;
    let end = i + marker.length;
    while (end < image.length && image[end] > 0x20 && image[end] < 0x7f) end++;
    return parseBuildStamp(
      new TextDecoder().decode(image.slice(i + marker.length, end)),
    );
  }
  return null;
}

export function parseTuning(payload) {
  if (payload.length !== TUNING_LEN) return null;
  const maxima = [4, 40, 2, 99, 100, 100, 60, 60];
  for (let i = 0; i < 8; i++) if (payload[i] > maxima[i]) return null;
  if (payload[3] >= payload[4]) return null;
  for (let i = 8; i < TUNING_LEN; i++) if (payload[i] >= 17) return null;
  return new Uint8Array(payload);
}

export function parseTelemetry(p) {
  if (p.length < 16 || p[6] > 2) return null;
  const flags = p[0];
  const u16 = (i) => p[i] | (p[i + 1] << 8);
  const i16 = (i) => {
    const v = u16(i);
    return v > 0x7fff ? v - 0x10000 : v;
  };
  return {
    percent: flags & 1 && p[1] <= 100 ? p[1] : null,
    millivolts: flags & 2 ? u16(2) : null,
    milliamps: flags & 4 ? i16(4) : null,
    charging: flags & 8 ? (flags & 16) !== 0 : null,
    usbPower: flags & 8 ? (flags & 32) !== 0 : null,
    calibration: p[6],
    range: p[7] <= 2 ? p[7] : 0,
    centers: [u16(8), u16(10), u16(12), u16(14)],
  };
}

// ---- Host packet log (OP.HOST_LOG) ----
// Request payload is [start], the index from the oldest entry, or
// [HOST_LOG_CLEAR] to empty the log. The reply payload is
// [version=1, total, start, count, out u16le, bad u16le, entries...]
// with at most HOST_LOG_PAGE_MAX entries of HOST_LOG_ENTRY_LEN bytes:
// seq u16le, repeats u16le, transport, profile, result, len, bytes[12].
// len is the original packet length; only the first 12 bytes are kept,
// so len > 12 means the captured bytes are truncated.
export const HOST_LOG_CLEAR = 0xff;
export const HOST_LOG_ENTRY_LEN = 20;
export const HOST_LOG_PAGE_MAX = 2;
export const HOST_LOG_TRANSPORTS = ["usb-out", "usb-ep0", "bluetooth"];
export const HOST_LOG_PROFILES = [
  "switch",
  "xbox",
  "stadia",
  "stadia-ble",
  "dualsense",
];
export const HOST_LOG_RESULTS = [
  "rejected",
  "accepted",
  "accepted+rumble",
  "accepted+no-rumble",
];

export function parseHostLogPage(p) {
  if (p.length < 8 || p[0] !== 1) return null;
  const total = p[1],
    start = p[2],
    count = p[3];
  if (count > HOST_LOG_PAGE_MAX || start > total || count > total - start)
    return null;
  if (p.length < 8 + count * HOST_LOG_ENTRY_LEN) return null;
  const u16 = (i) => p[i] | (p[i + 1] << 8);
  const entries = [];
  for (let n = 0; n < count; n++) {
    const o = 8 + n * HOST_LOG_ENTRY_LEN;
    const len = p[o + 7];
    entries.push({
      seq: p[o] | (p[o + 1] << 8),
      repeats: p[o + 2] | (p[o + 3] << 8),
      transport: p[o + 4],
      profile: p[o + 5],
      result: p[o + 6],
      len,
      bytes: p.slice(o + 8, o + 8 + Math.min(len, 12)),
    });
  }
  return {
    version: p[0],
    total,
    start,
    count,
    out: u16(4),
    bad: u16(6),
    entries,
  };
}

export function formatHostLogBytes(bytes) {
  return [...bytes]
    .map((b) => b.toString(16).toUpperCase().padStart(2, "0"))
    .join(" ");
}

const hostLogName = (names, value, label) =>
  names[value] ?? `${label}=${value}`;

export function formatHostLogEntry(entry) {
  const hex = formatHostLogBytes(entry.bytes);
  return (
    `#${entry.seq} repeats=${entry.repeats}` +
    ` ${hostLogName(HOST_LOG_TRANSPORTS, entry.transport, "transport")}` +
    ` ${hostLogName(HOST_LOG_PROFILES, entry.profile, "profile")}` +
    ` ${hostLogName(HOST_LOG_RESULTS, entry.result, "result")}` +
    ` len=${entry.len} ${hex || "-"}`
  );
}

// log is { total, out, bad, entries } as aggregated over all pages.
export function formatHostLog(log) {
  const lines = [`host log: total=${log.total} out=${log.out} bad=${log.bad}`];
  for (const entry of log.entries) lines.push(formatHostLogEntry(entry));
  return lines.join("\n");
}

// ---- Firmware image validation (desktop/src/tools_data.rs) ----

export const IMAGE_SIZE = 1050984;
export const OFFICIAL_IMAGE_SHA256 = [
  "466ddd2dbcd8d1a66e2826f25849a6e5e45d9bb7e696e3fe0d500af56a5507a3",
  "e0bbada02813b3bae8657261502bf36c6f93d1f46da3005b2bfae27a794bcaf0",
  "2ba45219a35403c43a1a65130b278823b04f05635efe1c4a5a6989a0c78b7245",
];
export const CATALOG = [
  [
    "stadia_profiles_a20_hidcfg_ble_prod_startfix2.bin",
    "Start button fix",
    "0e42bfc36086109271149163eceb285d0599e780bc4e22bab270f9808348dc88",
  ],
  [
    "stadia_profiles_a20_hidcfg_ble_prod.bin",
    "Previous release",
    "be15211a012a95b0ba50a3f596230d3de4016275d157306eabb217a1a713a8ff",
  ],
  [
    "stadia_profiles_a20_hidcfg_ble.bin",
    "Diagnostic release",
    "289a83d0dc56f33cf546caea4ede8fcf965e24bcfa6aa6b13aa2d9ea72acd1c1",
  ],
];

const u32le = (b, o) =>
  (b[o] | (b[o + 1] << 8) | (b[o + 2] << 16) | (b[o + 3] << 24)) >>> 0;

export async function validateImage(bytes, filename) {
  if (bytes.length !== IMAGE_SIZE)
    throw new Error(`expected a ${IMAGE_SIZE}-byte image, got ${bytes.length}`);
  const digest = await crypto.subtle.digest("SHA-256", bytes);
  const sha256 = [...new Uint8Array(digest)]
    .map((x) => x.toString(16).padStart(2, "0"))
    .join("");
  const bootable = u32le(bytes, 0) === 0x4120_00d1; // 0xD1002041 big-endian
  if (bootable)
    throw new Error(
      "bootloader images are not supported; choose an application image",
    );
  if (
    u32le(bytes, 0x400) !== 0x747315a2 ||
    u32le(bytes, 0x4fc) !== 0x4786cd88 ||
    u32le(bytes, 0x408) !== 0x100
  ) {
    throw new Error(
      "not a Stadia Controller application image (invalid BuildInfo)",
    );
  }
  const resetHandler = u32le(bytes, 4);
  let partition, offset, slot;
  if (resetHandler >= 0x60040000 && resetHandler <= 0x60800000) {
    partition = "Application A";
    offset = 0x60040000;
    slot = 1;
  } else if (resetHandler >= 0x60840000 && resetHandler <= 0x61000000) {
    partition = "Application B";
    offset = 0x60840000;
    slot = 2;
  } else
    throw new Error(
      `cannot determine target partition for reset handler 0x${resetHandler.toString(16)}`,
    );
  const known =
    sha256 === OFFICIAL_IMAGE_SHA256[0]
      ? "Official Google-signed stock image: Bruce PVT A"
      : (CATALOG.find((c) => c[2] === sha256)?.[1] ?? null);
  return {
    filename,
    size: bytes.length,
    sha256,
    partition,
    offset,
    slot,
    known,
    official: OFFICIAL_IMAGE_SHA256.includes(sha256),
    build: buildStampFromImage(bytes),
  };
}

// Button macros (firmware macro.h): 4 slots of up to 32 steps. The slot
// image is the NVM record itself, CRC included, moved in chunks.
export const MACRO_SLOTS = 4;
export const MACRO_MAX_STEPS = 32;
export const MACRO_SLOT_BYTES = 8 + MACRO_MAX_STEPS * 10 + 4;
export const MACRO_FORBIDDEN_BITS = (1 << 10) | (1 << 16); // Stadia, Assistant

function macroCrc32(data) {
  let crc = 0xffffffff;
  for (const byte of data) {
    crc ^= byte;
    for (let bit = 0; bit < 8; bit++)
      crc = (crc >>> 1) ^ (0xedb88320 & -(crc & 1));
  }
  return ~crc >>> 0;
}

export function macroSlotValid(slot) {
  if (!slot || slot.steps.length > MACRO_MAX_STEPS) return false;
  const maskOk = (mask) =>
    (mask & ~((1 << 17) - 1)) === 0 && (mask & MACRO_FORBIDDEN_BITS) === 0;
  if (!maskOk(slot.trigger) || (slot.steps.length && !slot.trigger))
    return false;
  let total = 0;
  for (const step of slot.steps) {
    if (
      !maskOk(step.buttons) ||
      [step.lx, step.ly, step.rx, step.ry].some((v) => v < -100 || v > 100) ||
      step.lt > 100 ||
      step.rt > 100 ||
      !step.durationMs ||
      step.durationMs % 10 ||
      step.durationMs > 2550
    )
      return false;
    total += step.durationMs;
  }
  return total <= 30000;
}

export function encodeMacroSlot(slot) {
  const image = new Uint8Array(MACRO_SLOT_BYTES);
  image[0] = 1;
  image[1] = slot.steps.length;
  image.set(
    [
      slot.trigger & 0xff,
      (slot.trigger >> 8) & 0xff,
      (slot.trigger >> 16) & 0xff,
    ],
    2,
  );
  image[5] = slot.enabled ? 1 : 0;
  slot.steps.forEach((step, i) => {
    const at = 8 + i * 10;
    image.set(
      [
        step.buttons & 0xff,
        (step.buttons >> 8) & 0xff,
        (step.buttons >> 16) & 0xff,
      ],
      at,
    );
    image[at + 3] = step.lx & 0xff;
    image[at + 4] = step.ly & 0xff;
    image[at + 5] = step.rx & 0xff;
    image[at + 6] = step.ry & 0xff;
    image[at + 7] = step.lt;
    image[at + 8] = step.rt;
    image[at + 9] = step.durationMs / 10;
  });
  const crc = macroCrc32(image.subarray(0, MACRO_SLOT_BYTES - 4));
  image.set(
    [crc & 0xff, (crc >> 8) & 0xff, (crc >> 16) & 0xff, (crc >> 24) & 0xff],
    MACRO_SLOT_BYTES - 4,
  );
  return image;
}

export function decodeMacroSlot(image) {
  if (
    !image ||
    image.length !== MACRO_SLOT_BYTES ||
    image[0] !== 1 ||
    (image[5] & ~1) !== 0 ||
    image[6] !== 0 ||
    image[7] !== 0
  )
    return null;
  const stored =
    (image[MACRO_SLOT_BYTES - 4] |
      (image[MACRO_SLOT_BYTES - 3] << 8) |
      (image[MACRO_SLOT_BYTES - 2] << 16) |
      (image[MACRO_SLOT_BYTES - 1] << 24)) >>>
    0;
  if (stored !== macroCrc32(image.subarray(0, MACRO_SLOT_BYTES - 4)))
    return null;
  const count = image[1];
  if (count > MACRO_MAX_STEPS) return null;
  const mask = (at) => image[at] | (image[at + 1] << 8) | (image[at + 2] << 16);
  const i8 = (v) => (v > 127 ? v - 256 : v);
  const steps = [];
  for (let i = 0; i < count; i++) {
    const at = 8 + i * 10;
    steps.push({
      buttons: mask(at),
      lx: i8(image[at + 3]),
      ly: i8(image[at + 4]),
      rx: i8(image[at + 5]),
      ry: i8(image[at + 6]),
      lt: image[at + 7],
      rt: image[at + 8],
      durationMs: image[at + 9] * 10,
    });
  }
  const slot = { enabled: (image[5] & 1) !== 0, trigger: mask(2), steps };
  return macroSlotValid(slot) ? slot : null;
}

export function macroWritePayloads(slot, image) {
  const payloads = [];
  let offset = 0;
  for (;;) {
    const chunk = Math.min(MACRO_SLOT_BYTES - offset, 52);
    const last = offset + chunk === MACRO_SLOT_BYTES;
    const payload = new Uint8Array(4 + chunk);
    payload.set([slot, offset & 0xff, offset >> 8, last ? 1 : 0]);
    payload.set(image.subarray(offset, offset + chunk), 4);
    payloads.push(payload);
    offset += chunk;
    if (last) return payloads;
  }
}
