// Node tests: protocol vectors + the flasher against a fake transport,
// mirroring desktop/tests/unit/flasher.rs. Run: node tests/run.mjs
import assert from 'node:assert';
import {
  OP, frame, requestFrame, parseResponse, responseMatches, parseInfo,
  parseRecord, recordWrite, exportRecord, importRecord, DEFAULT_RECORD,
  validateImage, IMAGE_SIZE,
} from '../protocol.js';
import { Flashloader, loadFlashloader, sdpUnlocked, sdpUnlockState, WebHidTransport, outputReportSizes, pickHidDevice } from '../flasher.js';

// frame/parse round-trip + checksum
{
  const f = frame(OP.INFO);
  assert.equal(f[0], 0x5A); assert.equal(f[1], OP.INFO); assert.equal(f[2], 0);
  const r = parseResponse(f);
  assert.equal(r.op, OP.INFO); assert.equal(r.status, 0);
  const bad = new Uint8Array(f); bad[10] ^= 1;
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
  const f = frame(0xFF, new Uint8Array([6, OP.BUILD]));
  const r = parseResponse(f);
  assert.equal(r.op, OP.BUILD); assert.equal(r.status, 6);
}
// INFO
{
  const info = parseInfo(new Uint8Array([1, 2, 3, 4, 5, 3]));
  assert.deepEqual(info, { proto: 1, fw: [2, 3], profile: 4, profileCount: 5, nvmLoaded: true, usbXbox: true });
}
// record write/parse + export/import
{
  const payload = recordWrite(2, 0, DEFAULT_RECORD);
  assert.deepEqual([...payload.slice(0, 3)], [2, 0, 36]);
  const reply = new Uint8Array([2, 36, ...DEFAULT_RECORD]);
  assert.deepEqual(parseRecord(reply).record, DEFAULT_RECORD);
  const text = exportRecord(DEFAULT_RECORD);
  assert.ok(text.startsWith('STADIA1-'));
  assert.deepEqual(importRecord(text), DEFAULT_RECORD);
  assert.equal(importRecord(text.slice(0, -2) + '00'), null);
}
// image validation
{
  const img = new Uint8Array(IMAGE_SIZE);
  const view = new DataView(img.buffer);
  view.setUint32(4, 0x60040501, true);
  view.setUint32(0x400, 0x747315A2, true);
  view.setUint32(0x408, 0x100, true);
  view.setUint32(0x4FC, 0x4786CD88, true);
  const info = await validateImage(img, 'test.bin');
  assert.equal(info.partition, 'Application A');
  assert.equal(info.official, false);
  await assert.rejects(() => validateImage(new Uint8Array(10), 'x.bin'), /1050984/);
}
// sdpUnlocked
assert.equal(sdpUnlocked('SE Blank RT Family'), false);
assert.equal(sdpUnlocked('FR Blank RT Family'), true);
assert.equal(sdpUnlocked(null), false);
assert.equal(sdpUnlockState('FR Blank RT Family'), 'unlocked');
assert.equal(sdpUnlockState('SP Blank RT Family'), 'locked');
assert.equal(sdpUnlockState('SE Blank RT Family'), 'locked');
assert.equal(sdpUnlockState('Stadia Controller'), 'unknown');
assert.equal(sdpUnlockState(null), 'unknown');

// SDP load, mirroring sdp_load_sends_the_flashloader_then_jumps
{
  const writes = [];
  const replies = [new Uint8Array([3, 0x56, 0x78, 0x78, 0x56]),
                   new Uint8Array([4, 0x88, 0x88, 0x88, 0x88])];
  const transport = {
    write: async r => { writes.push(new Uint8Array(r)); },
    read: async () => replies.shift() ?? null,
  };
  await loadFlashloader(transport, new Uint8Array(2500).fill(7));
  assert.equal(writes.length, 1 + 3 + 1);
  assert.deepEqual([...writes[0].slice(1, 3)], [0x04, 0x04]);
  assert.equal(writes[1].length, 1025);
  assert.deepEqual([...writes[4].slice(1, 3)], [0x0B, 0x0B]);
}

// Flashloader against a fake, mirroring the Rust test
function response(tag, flags, params) {
  const payload = new Uint8Array(4 + params.length * 4);
  payload[0] = tag; payload[1] = flags; payload[3] = params.length;
  const view = new DataView(payload.buffer);
  params.forEach((p, i) => view.setUint32(4 + i * 4, p >>> 0, true));
  const report = new Uint8Array(4 + payload.length);
  report[0] = 3;
  report[2] = payload.length & 0xFF; report[3] = payload.length >> 8;
  report.set(payload, 4);
  return report;
}
class Fake {
  constructor(flashId) {
    this.queue = []; this.writes = []; this.pending = null;
    this.resets = 0; this.flashId = flashId;
  }
  async write(report) {
    const size = report[2] | (report[3] << 8);
    const body = report.slice(4, 4 + size);
    if (report[0] === 2) {
      this.pending.data.push(...body);
      if (this.pending.data.length >= this.pending.size) {
        this.writes.push([this.pending.address, new Uint8Array(this.pending.data)]);
        this.pending = null;
        this.queue.push(response(0xA0, 0, [0, 0x04]));
      }
      return;
    }
    const tag = body[0];
    const param = i => new DataView(body.buffer, body.byteOffset + 4 + i * 4).getUint32(0, true);
    if (tag === 0x03) {
      const value = param(0) === 0x400D8260 ? 0x6C0001
        : param(0) === 0x402A8100 ? this.flashId : 0;
      this.queue.push(response(0xA3, 1, [0, 4]));
      const data = new Uint8Array(8);
      data[0] = 4; data[2] = 4;
      new DataView(data.buffer).setUint32(4, value, true);
      this.queue.push(data);
      this.queue.push(response(0xA0, 0, [0, 0x03]));
    } else if (tag === 0x04) {
      this.pending = { address: param(0), size: param(1), data: [] };
      this.queue.push(response(0xA0, 0, [0, 0x04]));
    } else if (tag === 0x0B) {
      this.resets++;
      this.queue.push(response(0xA0, 0, [0, 0x0B]));
    } else {
      this.queue.push(response(0xA0, 0, [0, tag]));
    }
  }
  async read() { return this.queue.shift() ?? null; }
}
function sampleImage() {
  const image = new Uint8Array(0x2000);
  const view = new DataView(image.buffer);
  view.setUint32(4, 0x60040501, true);
  view.setUint32(0x400, 0x747315A2, true);
  view.setUint32(0x408, 0x100, true);
  view.setUint32(0x4FC, 0x4786CD88, true);
  return image;
}
for (const flashId of [0x17EF, 0x17C8]) {
  const fake = new Fake(flashId);
  const steps = [];
  const flasher = new Flashloader(fake, new Uint8Array(512).fill(1), new Uint8Array(512).fill(2));
  await flasher.flash(sampleImage(), p => steps.push(p));
  const written = fake.writes.find(([addr]) => addr === 0x60040000);
  assert.ok(written, 'application image written');
  assert.deepEqual(written[1], sampleImage());
  assert.equal(fake.resets, 1);
  assert.ok(steps.some(p => p.stage === 'target' && p.partition === 'Application A'));
  assert.ok(steps.some(p => p.stage === 'restarting'));
}
{
  const fake = new Fake(0x1234);
  const flasher = new Flashloader(fake, new Uint8Array(512), new Uint8Array(512));
  await assert.rejects(() => flasher.flash(sampleImage(), () => {}), /unknown flash type/);
  const bad = sampleImage(); bad[0x400] ^= 1;
  await assert.rejects(
    () => new Flashloader(new Fake(0x17C8), new Uint8Array(512), new Uint8Array(512))
      .flash(bad, () => {}), /build info/);
}


// WebHidTransport: pad to declared report size, reject oversize, pick
// the collection that actually declares the output reports
{
  const sent = [];
  const device = new EventTarget();
  device.collections = [{
    usagePage: 0xFF00, usage: 1,
    outputReports: [
      { reportId: 1, items: [{ reportSize: 8, reportCount: 16 }] },
      { reportId: 2, items: [{ reportSize: 8, reportCount: 1024 }] },
    ],
    children: [],
  }];
  device.sendReport = async (id, data) => { sent.push([id, new Uint8Array(data)]); };
  assert.deepEqual([...outputReportSizes(device)], [[1, 16], [2, 1024]]);
  const transport = new WebHidTransport(device);
  await transport.write(new Uint8Array([1, 0x04, 0x04]));
  assert.equal(sent[0][0], 1);
  assert.equal(sent[0][1].length, 16, 'short command report padded to declared size');
  assert.deepEqual([...sent[0][1].slice(0, 2)], [0x04, 0x04]);
  await assert.rejects(
    () => transport.write(new Uint8Array(18).fill(1)), /declares 16/);
  transport.close();

  const wrong = { collections: [{ usagePage: 1, usage: 6, outputReports: [], children: [] }] };
  assert.equal(pickHidDevice([wrong, device], [1, 2]), device);
  assert.equal(pickHidDevice([], [1]), null);
}
// reset: no response frame (device reset first) is not a failed flash
{
  const transport = { write: async () => {}, read: async () => null };
  await new Flashloader(transport, new Uint8Array(512), new Uint8Array(512)).reset();
  await assert.rejects(() => loadFlashloader(transport, new Uint8Array(0)), /empty/);
  const badFcb = new Flashloader(new Fake(0x17C8), new Uint8Array(3), new Uint8Array(512));
  await assert.rejects(() => badFcb.flash(sampleImage(), () => {}), /512/);
}

console.log('all tests passed');
