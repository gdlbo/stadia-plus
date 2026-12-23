// Node tests: protocol vectors + the flasher against a fake transport,
// mirroring desktop/tests/unit/flasher.rs. Run: node tests/run.mjs
import assert from "node:assert";
import { readFileSync } from "node:fs";
import {
  OP,
  CAP,
  KEY,
  frame,
  requestFrame,
  parseResponse,
  responseMatches,
  parseInfo,
  parseRecord,
  recordWrite,
  recordValid,
  exportRecord,
  importRecord,
  DEFAULT_RECORD,
  statusName,
  validateImage,
  IMAGE_SIZE,
  HOST_LOG_CLEAR,
  parseHostLogPage,
  formatHostLog,
  formatHostLogEntry,
  MIN_FLASH_BATTERY_PERCENT,
  flashBatteryCheck,
  MACRO_SLOT_BYTES,
  macroSlotValid,
  encodeMacroSlot,
  decodeMacroSlot,
  macroWritePayloads,
} from "../protocol.js";
import {
  Flashloader,
  loadFlashloader,
  sdpUnlocked,
  sdpUnlockState,
  WebHidTransport,
  outputReportSizes,
  pickHidDevice,
} from "../flasher.js";

// flash battery gate: known-low blocks, unknown (SDP/stock) only warns
{
  assert.equal(MIN_FLASH_BATTERY_PERCENT, 10);
  assert.equal(flashBatteryCheck(100), "ok");
  assert.equal(flashBatteryCheck(10), "ok");
  assert.equal(flashBatteryCheck(9), "low");
  assert.equal(flashBatteryCheck(0), "low");
  assert.equal(flashBatteryCheck(null), "unknown");
  assert.equal(flashBatteryCheck(undefined), "unknown");
}
// frame/parse round-trip + checksum
{
  const f = frame(OP.INFO);
  assert.equal(f[0], 0x5a);
  assert.equal(f[1], OP.INFO);
  assert.equal(f[2], 0);
  const r = parseResponse(f);
  assert.equal(r.op, OP.INFO);
  assert.equal(r.status, 0);
  const bad = new Uint8Array(f);
  bad[10] ^= 1;
  assert.throws(() => parseResponse(bad), /checksum/);
}
// tagged extended requests
{
  const { request, tag } = requestFrame(OP.BUILD);
  assert.ok(tag !== 0);
  assert.equal(request[62], tag);
  const r = parseResponse(request);
  assert.ok(responseMatches(r, OP.BUILD, tag));
  const legacy = frame(OP.BUILD);
  assert.equal(requestFrame(OP.INFO).tag, 0);
  assert.equal(legacy[62], 0);
}
// error frame
{
  const f = frame(0xff, new Uint8Array([6, OP.BUILD]));
  const r = parseResponse(f);
  assert.equal(r.op, OP.BUILD);
  assert.equal(r.status, 6);
}
// INFO
{
  const info = parseInfo(new Uint8Array([1, 2, 3, 4, 5, 3]));
  assert.deepEqual(info, {
    proto: 1,
    fw: [2, 3],
    profile: 4,
    profileCount: 5,
    nvmLoaded: true,
    usbXbox: true,
  });
}
// record write/parse + export/import
{
  assert.equal(DEFAULT_RECORD.length, 50);
  assert.equal(OP.GET_MACRO, 0x2f);
  assert.equal(OP.SET_MACRO, 0x30);
  assert.equal(CAP.MACROS, 1 << 11);
  assert.equal(CAP.AUDIO_RUMBLE, 1 << 12);
  const payload = recordWrite(2, 0, DEFAULT_RECORD);
  assert.deepEqual([...payload.slice(0, 3)], [2, 0, 50]);
  const reply = new Uint8Array([2, 50, ...DEFAULT_RECORD]);
  assert.deepEqual(parseRecord(reply).record, DEFAULT_RECORD);
  const text = exportRecord(DEFAULT_RECORD);
  assert.ok(text.startsWith("STADIA1-"));
  assert.deepEqual(importRecord(text), DEFAULT_RECORD);
  assert.equal(importRecord(text.slice(0, -2) + "00"), null);
}
// host packet log page parse/format
{
  assert.equal(OP.HOST_LOG, 0x2c);
  assert.equal(CAP.HOST_LOG, 1 << 8);
  assert.equal(HOST_LOG_CLEAR, 0xff);
  const entry = (
    seq,
    repeats,
    transport,
    profile,
    result,
    bytes,
    len = bytes.length,
  ) => {
    const e = new Uint8Array(20);
    e.set([
      seq & 0xff,
      seq >> 8,
      repeats & 0xff,
      repeats >> 8,
      transport,
      profile,
      result,
      len,
    ]);
    e.set(bytes.slice(0, 12), 8);
    return e;
  };
  // two entries: Switch rumble over USB, then a rejected BT packet whose
  // original length exceeds the 12 captured bytes
  const payload = new Uint8Array([
    1,
    3,
    0,
    2,
    0x2c,
    0x01,
    5,
    0,
    ...entry(0x1234, 7, 0, 0, 2, [0x01, 0x00, 0xff]),
    ...entry(
      0x1235,
      0,
      2,
      4,
      0,
      [0xa2, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb],
      48,
    ),
  ]);
  const page = parseHostLogPage(payload);
  assert.equal(page.total, 3);
  assert.equal(page.start, 0);
  assert.equal(page.count, 2);
  assert.equal(page.out, 0x012c);
  assert.equal(page.bad, 5);
  assert.deepEqual(page.entries[0], {
    seq: 0x1234,
    repeats: 7,
    transport: 0,
    profile: 0,
    result: 2,
    len: 3,
    bytes: new Uint8Array([0x01, 0x00, 0xff]),
  });
  assert.equal(page.entries[1].len, 48);
  assert.equal(page.entries[1].bytes.length, 12);
  assert.equal(
    formatHostLogEntry(page.entries[0]),
    "#4660 repeats=7 usb-out switch accepted+rumble len=3 01 00 FF",
  );
  assert.equal(
    formatHostLog({
      total: page.total,
      out: page.out,
      bad: page.bad,
      entries: page.entries,
    }),
    "host log: total=3 out=300 bad=5\n" +
      "#4660 repeats=7 usb-out switch accepted+rumble len=3 01 00 FF\n" +
      "#4661 repeats=0 bluetooth dualsense rejected len=48 A2 11 22 33 44 55 66 77 88 99 AA BB",
  );
  // last page / empty log / unknown enum values stay readable
  const tail = parseHostLogPage(
    new Uint8Array([1, 3, 2, 1, 0x2c, 0x01, 5, 0, ...entry(9, 1, 1, 3, 3, [])]),
  );
  assert.equal(
    formatHostLogEntry(tail.entries[0]),
    "#9 repeats=1 usb-ep0 stadia-ble accepted+no-rumble len=0 -",
  );
  assert.deepEqual(
    parseHostLogPage(new Uint8Array([1, 0, 0, 0, 0, 0, 0, 0])).entries,
    [],
  );
  assert.equal(
    formatHostLogEntry({
      seq: 1,
      repeats: 0,
      transport: 9,
      profile: 8,
      result: 7,
      len: 1,
      bytes: new Uint8Array([0xab]),
    }),
    "#1 repeats=0 transport=9 profile=8 result=7 len=1 AB",
  );
  // malformed pages
  assert.equal(
    parseHostLogPage(new Uint8Array([2, 0, 0, 0, 0, 0, 0, 0])),
    null,
    "bad version",
  );
  assert.equal(
    parseHostLogPage(new Uint8Array([1, 1, 0])),
    null,
    "short header",
  );
  assert.equal(parseHostLogPage(payload.slice(0, 20)), null, "truncated entry");
  assert.equal(
    parseHostLogPage(new Uint8Array([1, 1, 0, 3, 0, 0, 0, 0])),
    null,
    "count over page max",
  );
  assert.equal(
    parseHostLogPage(new Uint8Array([1, 1, 2, 0, 0, 0, 0, 0])),
    null,
    "start past total",
  );
  assert.equal(
    parseHostLogPage(
      new Uint8Array([
        1,
        1,
        0,
        2,
        0,
        0,
        0,
        0,
        ...entry(1, 0, 0, 0, 1, []),
        ...entry(2, 0, 0, 0, 1, []),
      ]),
    ),
    null,
    "count past total",
  );
  // tagged request, untagged reply still matches
  const { request, tag } = requestFrame(OP.HOST_LOG, new Uint8Array([0]));
  assert.ok(tag !== 0);
  assert.equal(request[1], 0x2c);
  assert.equal(request[3], 0);
  assert.ok(responseMatches(parseResponse(request), OP.HOST_LOG, tag));
  assert.ok(
    responseMatches(
      { op: OP.HOST_LOG | 0x80, status: 0, tag: 0 },
      OP.HOST_LOG,
      tag,
    ),
  );
  assert.ok(
    !responseMatches(
      { op: OP.HOST_LOG | 0x80, status: 0, tag: tag ^ 1 },
      OP.HOST_LOG,
      tag,
    ),
  );
}
// image validation
{
  const img = new Uint8Array(IMAGE_SIZE);
  const view = new DataView(img.buffer);
  view.setUint32(4, 0x60040501, true);
  view.setUint32(0x400, 0x747315a2, true);
  view.setUint32(0x408, 0x100, true);
  view.setUint32(0x4fc, 0x4786cd88, true);
  const info = await validateImage(img, "test.bin");
  assert.equal(info.partition, "Application A");
  assert.equal(info.official, false);
  await assert.rejects(
    () => validateImage(new Uint8Array(10), "x.bin"),
    /1050984/,
  );
}
// sdpUnlocked
assert.equal(sdpUnlocked("SE Blank RT Family"), false);
assert.equal(sdpUnlocked("FR Blank RT Family"), true);
assert.equal(sdpUnlocked(null), false);
assert.equal(sdpUnlockState("FR Blank RT Family"), "unlocked");
assert.equal(sdpUnlockState("SP Blank RT Family"), "locked");
assert.equal(sdpUnlockState("SE Blank RT Family"), "locked");
assert.equal(sdpUnlockState("Stadia Controller"), "unknown");
assert.equal(sdpUnlockState(null), "unknown");

// SDP load, mirroring sdp_load_sends_the_flashloader_then_jumps
{
  const writes = [];
  const replies = [
    new Uint8Array([3, 0x56, 0x78, 0x78, 0x56]),
    new Uint8Array([4, 0x88, 0x88, 0x88, 0x88]),
  ];
  const transport = {
    write: async (r) => {
      writes.push(new Uint8Array(r));
    },
    read: async () => replies.shift() ?? null,
  };
  await loadFlashloader(transport, new Uint8Array(2500).fill(7));
  assert.equal(writes.length, 1 + 3 + 1);
  assert.deepEqual([...writes[0].slice(1, 3)], [0x04, 0x04]);
  assert.equal(writes[1].length, 1025);
  assert.deepEqual([...writes[4].slice(1, 3)], [0x0b, 0x0b]);
}

// Flashloader against a fake, mirroring the Rust test
function response(tag, flags, params) {
  const payload = new Uint8Array(4 + params.length * 4);
  payload[0] = tag;
  payload[1] = flags;
  payload[3] = params.length;
  const view = new DataView(payload.buffer);
  params.forEach((p, i) => view.setUint32(4 + i * 4, p >>> 0, true));
  const report = new Uint8Array(4 + payload.length);
  report[0] = 3;
  report[2] = payload.length & 0xff;
  report[3] = payload.length >> 8;
  report.set(payload, 4);
  return report;
}
class Fake {
  constructor(flashId) {
    this.queue = [];
    this.writes = [];
    this.pending = null;
    this.resets = 0;
    this.flashId = flashId;
  }
  async write(report) {
    const size = report[2] | (report[3] << 8);
    const body = report.slice(4, 4 + size);
    if (report[0] === 2) {
      this.pending.data.push(...body);
      if (this.pending.data.length >= this.pending.size) {
        this.writes.push([
          this.pending.address,
          new Uint8Array(this.pending.data),
        ]);
        this.pending = null;
        this.queue.push(response(0xa0, 0, [0, 0x04]));
      }
      return;
    }
    const tag = body[0];
    const param = (i) =>
      new DataView(body.buffer, body.byteOffset + 4 + i * 4).getUint32(0, true);
    if (tag === 0x03) {
      const value =
        param(0) === 0x400d8260
          ? 0x6c0001
          : param(0) === 0x402a8100
            ? this.flashId
            : 0;
      this.queue.push(response(0xa3, 1, [0, 4]));
      const data = new Uint8Array(8);
      data[0] = 4;
      data[2] = 4;
      new DataView(data.buffer).setUint32(4, value, true);
      this.queue.push(data);
      this.queue.push(response(0xa0, 0, [0, 0x03]));
    } else if (tag === 0x04) {
      this.pending = { address: param(0), size: param(1), data: [] };
      this.queue.push(response(0xa0, 0, [0, 0x04]));
    } else if (tag === 0x0b) {
      this.resets++;
      this.queue.push(response(0xa0, 0, [0, 0x0b]));
    } else {
      this.queue.push(response(0xa0, 0, [0, tag]));
    }
  }
  async read() {
    return this.queue.shift() ?? null;
  }
}
function sampleImage() {
  const image = new Uint8Array(0x2000);
  const view = new DataView(image.buffer);
  view.setUint32(4, 0x60040501, true);
  view.setUint32(0x400, 0x747315a2, true);
  view.setUint32(0x408, 0x100, true);
  view.setUint32(0x4fc, 0x4786cd88, true);
  return image;
}
for (const flashId of [0x17ef, 0x17c8]) {
  const fake = new Fake(flashId);
  const steps = [];
  const flasher = new Flashloader(
    fake,
    new Uint8Array(512).fill(1),
    new Uint8Array(512).fill(2),
  );
  await flasher.flash(sampleImage(), (p) => steps.push(p));
  const written = fake.writes.find(([addr]) => addr === 0x60040000);
  assert.ok(written, "application image written");
  assert.deepEqual(written[1], sampleImage());
  assert.equal(fake.resets, 1);
  assert.ok(
    steps.some((p) => p.stage === "target" && p.partition === "Application A"),
  );
  assert.ok(steps.some((p) => p.stage === "restarting"));
}
{
  const fake = new Fake(0x1234);
  const flasher = new Flashloader(
    fake,
    new Uint8Array(512),
    new Uint8Array(512),
  );
  await assert.rejects(
    () => flasher.flash(sampleImage(), () => {}),
    /unknown flash type/,
  );
  const bad = sampleImage();
  bad[0x400] ^= 1;
  await assert.rejects(
    () =>
      new Flashloader(
        new Fake(0x17c8),
        new Uint8Array(512),
        new Uint8Array(512),
      ).flash(bad, () => {}),
    /build info/,
  );
}

// WebHidTransport: pad to declared report size, reject oversize, pick
// the collection that actually declares the output reports
{
  const sent = [];
  const device = new EventTarget();
  device.collections = [
    {
      usagePage: 0xff00,
      usage: 1,
      outputReports: [
        { reportId: 1, items: [{ reportSize: 8, reportCount: 16 }] },
        { reportId: 2, items: [{ reportSize: 8, reportCount: 1024 }] },
      ],
      children: [],
    },
  ];
  device.sendReport = async (id, data) => {
    sent.push([id, new Uint8Array(data)]);
  };
  assert.deepEqual(
    [...outputReportSizes(device)],
    [
      [1, 16],
      [2, 1024],
    ],
  );
  const transport = new WebHidTransport(device);
  await transport.write(new Uint8Array([1, 0x04, 0x04]));
  assert.equal(sent[0][0], 1);
  assert.equal(
    sent[0][1].length,
    16,
    "short command report padded to declared size",
  );
  assert.deepEqual([...sent[0][1].slice(0, 2)], [0x04, 0x04]);
  await assert.rejects(
    () => transport.write(new Uint8Array(18).fill(1)),
    /declares 16/,
  );
  transport.close();

  const wrong = {
    collections: [{ usagePage: 1, usage: 6, outputReports: [], children: [] }],
  };
  assert.equal(pickHidDevice([wrong, device], [1, 2]), device);
  assert.equal(pickHidDevice([], [1]), null);
}
// reset: no response frame (device reset first) is not a failed flash
{
  const transport = { write: async () => {}, read: async () => null };
  await new Flashloader(
    transport,
    new Uint8Array(512),
    new Uint8Array(512),
  ).reset();
  await assert.rejects(
    () => loadFlashloader(transport, new Uint8Array(0)),
    /empty/,
  );
  const badFcb = new Flashloader(
    new Fake(0x17c8),
    new Uint8Array(3),
    new Uint8Array(512),
  );
  await assert.rejects(() => badFcb.flash(sampleImage(), () => {}), /512/);
}

// i18n: every language carries the same keys. app.js needs a DOM, so the
// STRINGS literal is read from source and evaluated on its own.
{
  const src = readFileSync(new URL("../app.js", import.meta.url), "utf8");
  const start = src.indexOf("const STRINGS =");
  const end = src.indexOf("\n};", start);
  assert.ok(start >= 0 && end > start, "STRINGS literal found");
  const strings = eval(
    `(${src.slice(start + "const STRINGS =".length, end + 2)})`,
  );
  assert.deepEqual(Object.keys(strings).sort(), ["en", "ru", "zh"]);
  const keys = Object.keys(strings.en).sort();
  const placeholders = (v) =>
    [...String(v).matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort();
  for (const [name, table] of Object.entries(strings)) {
    assert.deepEqual(Object.keys(table).sort(), keys, `${name} key parity`);
    for (const [key, value] of Object.entries(table)) {
      if (Array.isArray(value)) {
        assert.equal(
          value.length,
          strings.en[key].length,
          `${name}.${key} length`,
        );
        assert.ok(
          value.every((v) => typeof v === "string" && v),
          `${name}.${key} entries`,
        );
      } else {
        assert.ok(
          typeof value === "string" && value,
          `${name}.${key} non-empty`,
        );
      }
      assert.deepEqual(
        placeholders(value),
        placeholders(strings.en[key]),
        `${name}.${key} placeholders`,
      );
    }
  }
}

// macro slot codec + chunked write payloads
{
  const slot = {
    enabled: true,
    trigger: 1 << 15,
    steps: [
      {
        buttons: 1,
        lx: 100,
        ly: 0,
        rx: 0,
        ry: -50,
        lt: 100,
        rt: 0,
        durationMs: 100,
      },
      {
        buttons: 2,
        lx: 0,
        ly: 0,
        rx: 0,
        ry: 0,
        lt: 0,
        rt: 0,
        durationMs: 2550,
      },
    ],
  };
  assert.ok(macroSlotValid(slot));
  const image = encodeMacroSlot(slot);
  assert.equal(image.length, MACRO_SLOT_BYTES);
  assert.deepEqual(decodeMacroSlot(image), slot);
  const damaged = new Uint8Array(image);
  damaged[10] ^= 1;
  assert.equal(decodeMacroSlot(damaged), null);
  assert.equal(macroSlotValid({ ...slot, trigger: 1 << 16 }), false); // Assistant
  assert.equal(macroSlotValid({ ...slot, trigger: 0 }), false);
  const payloads = macroWritePayloads(2, image);
  let offset = 0;
  payloads.forEach((payload, i) => {
    assert.equal(payload[0], 2);
    assert.equal(payload[1] | (payload[2] << 8), offset);
    assert.equal(payload[3], i + 1 === payloads.length ? 1 : 0);
    offset += payload.length - 4;
  });
  assert.equal(offset, MACRO_SLOT_BYTES);
}

console.log("all tests passed");
