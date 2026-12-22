#!/usr/bin/env python3
"""Flash a packaged NOR image on Windows through the HID flashloader (15a2:0073).

This module implements the hidapi flashloader stage.  The complete Windows
entry point is `flash_win.py <image>`, which also handles SDP (pyusb/WinUSB or
HID) and lock-state checks.  Run this file directly only when the controller
already has the flashloader running at 15a2:0073:

    python flash_windows.py <stadia-plus-firmware-<version>-<commit>.bin>

Requires Windows Python 3 with `hidapi`.  The protocol is a direct port of
flashloader.py and the flashFirmware function in stadiatool.py.
"""
from __future__ import annotations

import argparse
import struct
import sys
import time
from pathlib import Path

import hid

TOOLS = Path(__file__).resolve().parent / "stadiatool"
DATA = TOOLS / "data"
FL_ID = (0x15A2, 0x0073)


def log(message: str) -> None:
    print(message, flush=True)


def open_hid(vid: int, pid: int, wait: int = 0) -> hid.device:
    find_deadline = time.monotonic() + wait
    open_deadline = None
    while True:
        devices = hid.enumerate(vid, pid)
        if not devices:
            if time.monotonic() >= find_deadline:
                raise RuntimeError(f"device {vid:04x}:{pid:04x} not found")
            time.sleep(0.25)
            continue
        entry = devices[0]
        for candidate in devices:
            if candidate.get("usage_page") == 0xFF00:
                entry = candidate
                break
        dev = hid.device()
        try:
            dev.open_path(entry["path"])
        except OSError as exc:
            try:
                dev.close()
            except Exception:
                pass
            # Immediately after a USB re-enumeration Windows can briefly reject
            # the HID path even though SetupAPI already lists it.
            if open_deadline is None:
                open_deadline = time.monotonic() + 5.0
            if time.monotonic() >= open_deadline:
                raise RuntimeError(
                    f"could not open {vid:04x}:{pid:04x} after re-enumeration: {exc}"
                ) from exc
            time.sleep(0.25)
            continue
        log(f"Opened {vid:04x}:{pid:04x} iface={entry.get('interface_number')} "
            f"usage={entry.get('usage_page'):#x}/{entry.get('usage'):#x}")
        return dev


class HidTransport:
    """Small synchronous transport over hidapi, matching stadiatool's HID API."""

    def __init__(self, dev: hid.device):
        self.dev = dev

    def write_report(self, report: bytes) -> None:
        last_error = None
        for attempt in range(3):
            try:
                written = self.dev.write(bytes(report))
                if written is None or written < 0:
                    raise OSError(f"hid write failed: {written}")
                return
            except OSError as exc:
                last_error = exc
                if attempt < 2:
                    time.sleep(0.2)
        raise OSError(f"hid write failed after retries: {last_error}")

    def read_report(self, timeout: float = 1.0) -> bytes | None:
        attempts = 3 if timeout >= 1.0 else 1
        data = []
        for attempt in range(attempts):
            try:
                data = self.dev.read(4096, max(1, int(timeout * 1000)))
                break
            except OSError:
                # Windows hidapi can surface a transient transfer failure as
                # OSError("read error"); give the controller a moment before
                # declaring the response lost.  A real disconnect fails all
                # attempts and is reported as a timeout by the caller.
                if attempt + 1 >= attempts:
                    return None
                time.sleep(0.25)
        if not data:
            return None
        return bytes(data)


class CommandFailedError(RuntimeError):
    def __init__(self, message: str, status: int, command: int):
        super().__init__(message)
        self.status = status
        self.command = command


class Flashloader:
    def __init__(self, transport: HidTransport):
        self.hid = transport

    def send_frame(self, report_id: int, data: bytes) -> None:
        self.hid.write_report(struct.pack("<BBH", report_id, 0, len(data)) + data)

    def receive_frame(self, wait: float = 15.0):
        report = self.hid.read_report(wait)
        if report is None:
            raise TimeoutError("flashloader: timed out waiting for a report")
        _unk0, size = struct.unpack("<BH", report[1:4])
        return report[0], report[4:4 + size]

    def handle_response(self, resp: bytes) -> bool:
        tag, flags, _reserved, num_parameters = struct.unpack("<BBBB", resp[0:4])
        parameters = []
        for i in range(num_parameters):
            parameters.append(struct.unpack("<I", resp[4 + i * 4:8 + i * 4])[0])
        if tag == 0xA0 and parameters[0] != 0:
            raise CommandFailedError(
                f"Command 0x{parameters[1]:02x} failed with status 0x{parameters[0]:x}",
                parameters[0], parameters[1])
        if tag == 0xA3 and parameters[0] != 0:
            raise CommandFailedError(
                f"ReadMemory failed with status 0x{parameters[0]:x}",
                parameters[0], 0x03)
        return bool(flags & 1)

    def receive_response(self) -> bytes:
        data = bytearray()
        while True:
            report_id, payload = self.receive_frame()
            if report_id == 0x03:
                if not self.handle_response(payload):
                    return bytes(data)
            elif report_id == 0x04:
                data += payload
            else:
                raise RuntimeError(f"flashloader: unexpected report id {report_id:#x}")

    def send_command(self, tag: int, flags: int, parameters: list[int]) -> None:
        cmd = struct.pack("<BBBB", tag, flags, 0, len(parameters))
        for p in parameters:
            cmd += struct.pack("<I", p)
        self.send_frame(1, cmd)

    def flash_erase_region(self, address: int, size: int) -> None:
        total = size
        done = 0
        while size > 0:
            to_erase = min(0x4000, size)
            self.send_command(0x02, 0, [address, to_erase, 0])
            self.receive_response()
            address += to_erase
            size -= to_erase
            done += to_erase
            if done == to_erase or done >= total or done % (256 * 1024) == 0:
                log(f"  erased {done}/{total} bytes")

    def read_memory(self, address: int, size: int) -> bytes:
        self.send_command(0x03, 0, [address, size, 0])
        return self.receive_response()

    def write_memory(self, address: int, data: bytes) -> None:
        self.send_command(0x04, 1, [address, len(data), 0])
        self.receive_response()
        sent = 0
        total = len(data)
        while sent < total:
            chunk = data[sent:sent + 512]
            self.send_frame(2, chunk)
            sent += len(chunk)
            if sent % (64 * 1024) < 512 or sent >= total:
                log(f"  wrote {sent}/{total} bytes")
        self.receive_response()

    def fill_memory(self, address: int, size: int, pattern: int) -> None:
        self.send_command(0x05, 0, [address, size, pattern])
        self.receive_response()

    def reset(self) -> None:
        self.send_command(0x0B, 0, [])
        self.receive_response()

    def configure_memory(self, type_: int, address: int) -> None:
        self.send_command(0x11, 0, [type_, address])
        self.receive_response()

    def read32(self, address: int) -> int | None:
        data = self.read_memory(address, 4)
        if len(data) != 4:
            return None
        return struct.unpack("<I", data)[0]

    def set32(self, address: int, value: int) -> None:
        self.fill_memory(address, 4, value)


def flash(fl: Flashloader, image: bytes) -> None:
    if len(image) < 0x500:
        raise RuntimeError("firmware image is too short")
    bootable = struct.unpack(">I", image[0:4])[0] == 0xD1002041
    build_info_offset = 0x400 + (0x1000 if bootable else 0)
    build_info = image[build_info_offset:build_info_offset + 0x100]
    header, _unk0, size = struct.unpack("<III", build_info[0:12])
    footer = struct.unpack("<I", build_info[0xFC:0x100])[0]
    if header != 0x747315A2 or footer != 0x4786CD88 or size != 0x100:
        raise RuntimeError(
            f"invalid build info hdr={header:#x} footer={footer:#x} size={size:#x}")
    reset_offset = 4 + (0x1000 if bootable else 0)
    reset_handler = struct.unpack("<I", image[reset_offset:reset_offset + 4])[0]
    if 0x60040000 <= reset_handler <= 0x60800000:
        partition, offset, slot = "Application A", 0x60040000, 1
    elif 0x60840000 <= reset_handler <= 0x61000000:
        partition, offset, slot = "Application B", 0x60840000, 2
    else:
        raise RuntimeError(f"cannot determine partition for reset handler {reset_handler:#x}")
    log(f"Bootable={bootable} reset_handler={reset_handler:#010x} "
        f"target={partition} offset={offset:#010x} bytes={len(image)}")

    log("Detecting MCU type...")
    mcu_type = fl.read32(0x400D8260)
    if mcu_type not in (0x6C0000, 0x6C0001):
        raise RuntimeError(f"unknown MCU type {mcu_type:#x}")
    log(f"  MCU: {mcu_type:x}")

    log("Detecting flash type...")
    fl.write_memory(0x2000, (DATA / "flashloader_fcb_get_vendor_id.bin").read_bytes())
    fl.configure_memory(9, 0x2000)
    # Read Device ID using the get-vendor-id configuration block.
    fl.set32(0x402A8080, 0x80000000 | fl.read32(0x402A8080))
    fl.set32(0x402A8014, 0x1E | fl.read32(0x402A8014))
    fl.set32(0x402A80A0, 0)
    fl.set32(0x402A80B8, 1)
    fl.set32(0x402A80BC, 1)
    fl.set32(0x402A80A4, 2)
    fl.set32(0x402A80B0, 1)
    flash_type = fl.read32(0x402A8100)
    flash_types = {0x17C8: "Giga-16m", 0x17EF: "Winbond-16m"}
    if flash_type not in flash_types:
        raise RuntimeError(f"unknown flash type {flash_type:#x}")
    log(f"  Flash: {flash_type:x} ({flash_types[flash_type]})")
    if flash_types[flash_type] == "Giga-16m":
        fl.set32(0x2000, 0xC0000206)
    else:
        fl.write_memory(0x2000, (DATA / "flashloader_fcb_w25q128jw.bin").read_bytes())
    fl.configure_memory(9, 0x2000)

    log("Clearing GPR flags")
    fl.set32(0x400F8030, 0)
    fl.set32(0x400F8034, 0)
    fl.set32(0x400F8038, 0)

    if bootable:
        log("Extracting IVT and flashing bootloader region")
        fl.flash_erase_region(0x60001000, 0x1000)
        fl.write_memory(0x60001000, image[0:0x1000])

    log(f"Flashing {partition} at {offset:#010x} ({len(image)} bytes) ...")
    fl.flash_erase_region(offset, len(image))
    fl.write_memory(offset, image)
    if slot in (1, 2):
        fl.set32(0x400F8038, slot)
    log("Resetting device")
    fl.reset()
    log("Done!")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("image", type=Path, help="packaged NOR image")
    args = parser.parse_args()
    image = args.image.resolve().read_bytes()
    log(f"Image: {args.image} ({len(image)} bytes)")

    log("Waiting for flashloader (15a2:0073)...")
    fl_dev = open_hid(*FL_ID, wait=30)
    try:
        flash(Flashloader(HidTransport(fl_dev)), image)
    finally:
        try:
            fl_dev.close()
        except Exception:
            pass
    return 0


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except Exception as exc:
        print(f"ERROR: {type(exc).__name__}: {exc}", file=sys.stderr, flush=True)
        raise SystemExit(1)
