// Port of desktop/src/flasher.rs: NXP SDP boot ROM -> flashloader -> NOR
// write, over WebHID. The transport carries whole HID reports with the
// report id as the first byte, exactly like the Rust Transport trait;
// WebHidTransport adapts that to sendReport/inputreport.
//
// The flashloader and FCB binaries are not bundled with the site (they
// are third-party blobs from firmware/tools/stadiatool/data/); the user
// picks them as files, same as the firmware image.

const sleep = ms => new Promise(r => setTimeout(r, ms));

export class WebHidTransport {
  constructor(device) {
    this.device = device;
    this.queue = [];
    this.waiters = [];
    this.onReport = (e) => {
      const bytes = new Uint8Array(e.data.buffer, e.data.byteOffset, e.data.byteLength);
      const report = new Uint8Array(bytes.length + 1);
      report[0] = e.reportId;
      report.set(bytes, 1);
      const waiter = this.waiters.shift();
      if (waiter) waiter(report); else this.queue.push(report);
    };
    device.addEventListener('inputreport', this.onReport);
  }

  async write(report) {
    let last;
    for (let attempt = 0; attempt < 3; attempt++) {
      try {
        await this.device.sendReport(report[0], report.slice(1));
        return;
      } catch (err) {
        last = err;
        if (attempt < 2) await sleep(200);
      }
    }
    throw new Error(`HID write failed: ${last?.message || last}`);
  }

  async read(timeoutMs) {
    if (this.queue.length) return this.queue.shift();
    return new Promise(resolve => {
      const waiter = (report) => { clearTimeout(timer); resolve(report); };
      const timer = setTimeout(() => {
        this.waiters = this.waiters.filter(w => w !== waiter);
        resolve(null);
      }, timeoutMs);
      this.waiters.push(waiter);
    });
  }

  close() { this.device.removeEventListener('inputreport', this.onReport); }
}

export function sdpUnlockState(productName) {
  const text = (productName || '').toLowerCase();
  if (text.includes('fr blank') || text.includes('field return')) return 'unlocked';
  if (text.includes('sp blank') || text.includes('se blank')) return 'locked';
  return 'unknown';
}

export function sdpUnlocked(productName) {
  return sdpUnlockState(productName) === 'unlocked';
}

// ---- SDP (boot ROM) ----

async function sdpCommand(transport, kind, address, count) {
  const report = new Uint8Array(17);
  const view = new DataView(report.buffer);
  report[0] = 1;
  view.setUint16(1, kind, false);
  view.setUint32(3, address, false);
  report[7] = 0;
  view.setUint32(8, count, false);
  view.setUint32(12, count, false);
  report[16] = 0;
  await transport.write(report);
}

export async function loadFlashloader(transport, image) {
  await sdpCommand(transport, 0x0404, 0x20000000, image.length);
  for (let off = 0; off < image.length; off += 1024) {
    const report = new Uint8Array(1025);
    report[0] = 2;
    report.set(image.subarray(off, off + 1024), 1);
    await transport.write(report);
  }
  let result;
  for (;;) {
    const report = await transport.read(1000);
    if (!report) throw new Error('SDP write_file: no response');
    if (report[0] === 3) continue;
    if (report[0] === 4 && report.length >= 5) {
      result = new DataView(report.buffer, report.byteOffset).getUint32(1, false);
      break;
    }
    throw new Error(`SDP unexpected report id ${report[0]}`);
  }
  if (result !== 0x88888888) throw new Error(`SDP write failed with result 0x${result.toString(16)}`);
  await sdpCommand(transport, 0x0B0B, 0x20000400, 0);
}

// ---- Flashloader ----

export class Flashloader {
  constructor(transport, fcbVendorId, fcbW25q128jw) {
    this.transport = transport;
    this.fcbVendorId = fcbVendorId;
    this.fcbW25q128jw = fcbW25q128jw;
  }

  async sendFrame(reportId, data) {
    const report = new Uint8Array(4 + data.length);
    report[0] = reportId;
    report[1] = 0;
    report[2] = data.length & 0xFF;
    report[3] = (data.length >> 8) & 0xFF;
    report.set(data, 4);
    await this.transport.write(report);
  }

  async receiveFrame() {
    const report = await this.transport.read(15000);
    if (!report) throw new Error('flashloader: timed out waiting for a report');
    if (report.length < 4) throw new Error('flashloader: short report');
    const size = report[2] | (report[3] << 8);
    return { id: report[0], payload: report.slice(4, Math.min(4 + size, report.length)) };
  }

  static handleResponse(response) {
    if (response.length < 4) throw new Error('flashloader: short response');
    const tag = response[0], flags = response[1], count = response[3];
    const params = [];
    for (let i = 0; i < count && 8 + i * 4 <= response.length; i++) {
      params.push(new DataView(response.buffer, response.byteOffset + 4 + i * 4).getUint32(0, true));
    }
    const status = params[0] || 0;
    if (tag === 0xA0 && status !== 0) {
      throw new Error(`command 0x${(params[1] || 0).toString(16)} failed with status 0x${status.toString(16)}`);
    }
    if (tag === 0xA3 && status !== 0) throw new Error(`ReadMemory failed with status 0x${status.toString(16)}`);
    return (flags & 1) !== 0;
  }

  async receiveResponse() {
    const chunks = [];
    let total = 0;
    for (;;) {
      const { id, payload } = await this.receiveFrame();
      if (id === 3) {
        if (!Flashloader.handleResponse(payload)) break;
      } else if (id === 4) {
        chunks.push(payload); total += payload.length;
      } else {
        throw new Error(`flashloader: unexpected report id 0x${id.toString(16)}`);
      }
    }
    const data = new Uint8Array(total);
    let off = 0;
    for (const c of chunks) { data.set(c, off); off += c.length; }
    return data;
  }

  async sendCommand(tag, flags, parameters) {
    const command = new Uint8Array(4 + parameters.length * 4);
    command[0] = tag; command[1] = flags; command[2] = 0; command[3] = parameters.length;
    const view = new DataView(command.buffer);
    parameters.forEach((p, i) => view.setUint32(4 + i * 4, p >>> 0, true));
    await this.sendFrame(1, command);
  }

  async eraseRegion(address, size, progress) {
    let remaining = size, done = 0;
    while (remaining > 0) {
      const step = Math.min(remaining, 0x4000);
      await this.sendCommand(0x02, 0, [address, step, 0]);
      await this.receiveResponse();
      address += step; remaining -= step; done += step;
      if (done === step || done >= size || done % (256 * 1024) === 0) {
        progress({ stage: 'erasing', done, total: size });
      }
    }
  }

  async readMemory(address, size) {
    await this.sendCommand(0x03, 0, [address, size, 0]);
    return this.receiveResponse();
  }

  async writeMemory(address, data, progress) {
    await this.sendCommand(0x04, 1, [address, data.length, 0]);
    await this.receiveResponse();
    let sent = 0;
    for (let off = 0; off < data.length; off += 512) {
      await this.sendFrame(2, data.subarray(off, off + 512));
      sent += Math.min(512, data.length - off);
      if (data.length > 4096 && (sent % (64 * 1024) < 512 || sent >= data.length)) {
        progress({ stage: 'writing', done: sent, total: data.length });
      }
    }
    await this.receiveResponse();
  }

  async fillMemory(address, size, pattern) {
    await this.sendCommand(0x05, 0, [address, size, pattern]);
    await this.receiveResponse();
  }

  async reset() {
    await this.sendCommand(0x0B, 0, []);
    await this.receiveResponse();
  }

  async configureMemory(kind, address) {
    await this.sendCommand(0x11, 0, [kind, address]);
    await this.receiveResponse();
  }

  async read32(address) {
    const data = await this.readMemory(address, 4);
    if (data.length < 4) throw new Error('flashloader: short memory read');
    return new DataView(data.buffer, data.byteOffset).getUint32(0, true);
  }

  async set32(address, value) { await this.fillMemory(address, 4, value >>> 0); }

  async flash(image, progress) {
    if (image.length < 0x500) throw new Error('firmware image is too short');
    const word = o => new DataView(image.buffer, image.byteOffset + o).getUint32(0, true);
    const bootable = new DataView(image.buffer, image.byteOffset).getUint32(0, false) === 0xD1002041;
    const info = 0x400 + (bootable ? 0x1000 : 0);
    if (image.length < info + 0x100) throw new Error('firmware image is too short');
    if (word(info) !== 0x747315A2 || word(info + 0xFC) !== 0x4786CD88 || word(info + 8) !== 0x100) {
      throw new Error('invalid build info block');
    }
    const resetHandler = word(4 + (bootable ? 0x1000 : 0));
    let partition, offset, slot;
    if (resetHandler >= 0x60040000 && resetHandler <= 0x60800000) { partition = 'Application A'; offset = 0x60040000; slot = 1; }
    else if (resetHandler >= 0x60840000 && resetHandler <= 0x61000000) { partition = 'Application B'; offset = 0x60840000; slot = 2; }
    else throw new Error(`cannot determine partition for reset handler 0x${resetHandler.toString(16)}`);
    progress({ stage: 'target', partition, offset, bytes: image.length });

    progress({ stage: 'detecting-mcu' });
    const mcu = await this.read32(0x400D8260);
    if (mcu !== 0x6C0000 && mcu !== 0x6C0001) throw new Error(`unknown MCU type 0x${mcu.toString(16)}`);

    progress({ stage: 'detecting-flash' });
    if (!this.fcbVendorId?.length) throw new Error('FCB vendor-id file is missing');
    await this.writeMemory(0x2000, this.fcbVendorId, () => {});
    await this.configureMemory(9, 0x2000);
    await this.set32(0x402A8080, 0x80000000 | await this.read32(0x402A8080));
    await this.set32(0x402A8014, 0x1E | await this.read32(0x402A8014));
    await this.set32(0x402A80A0, 0);
    await this.set32(0x402A80B8, 1);
    await this.set32(0x402A80BC, 1);
    await this.set32(0x402A80A4, 2);
    await this.set32(0x402A80B0, 1);
    const flashType = await this.read32(0x402A8100);
    if (flashType === 0x17C8) await this.set32(0x2000, 0xC0000206);
    else if (flashType === 0x17EF) {
      if (!this.fcbW25q128jw?.length) throw new Error('FCB W25Q128JW file is missing for this flash chip');
      await this.writeMemory(0x2000, this.fcbW25q128jw, () => {});
    } else throw new Error(`unknown flash type 0x${flashType.toString(16)}`);
    await this.configureMemory(9, 0x2000);

    await this.set32(0x400F8030, 0);
    await this.set32(0x400F8034, 0);
    await this.set32(0x400F8038, 0);

    if (bootable) {
      progress({ stage: 'writing-bootloader' });
      await this.eraseRegion(0x60001000, 0x1000, progress);
      await this.writeMemory(0x60001000, image.subarray(0, 0x1000), progress);
    }

    await this.eraseRegion(offset, image.length, progress);
    await this.writeMemory(offset, image, progress);
    await this.set32(0x400F8038, slot);
    progress({ stage: 'restarting' });
    await this.reset();
  }
}
