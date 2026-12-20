#!/usr/bin/env python3
"""Stadia HID configuration protocol (v1) - desktop library + CLI.

Works over the vendor HID feature report (Report ID 0x10, 64 bytes).
Uses hidapi; the interface is found by usage page 0xFF00, usage 0x01, so the
same code works for every controller profile (Stadia/Switch/Xbox/DualSense).

Protocol: see stadia-dualmode/docs/hid-config-protocol.md
"""
from __future__ import annotations

import sys

try:
    import hid  # pip install hidapi
except Exception:  # pragma: no cover - imported for tests without hidapi
    hid = None

MAGIC = 0x5A
REPORT_ID = 0x10
REPORT_SIZE = 64
USAGE_PAGE = 0xFF00
USAGE = 0x01
VENDORS = {0x18D1, 0x045E, 0x054C, 0x057E}

OP_INFO = 0x01
OP_GET = 0x02
OP_SET_PROFILE = 0x03
OP_SET_OPTION = 0x04
OP_SAVE = 0x05
OP_RESET = 0x06
OP_SDP = 0x0A

PROFILES = ["Switch Pro", "Xbox", "Stadia Classic", "Stadia BLE", "DualSense"]

STATUS = {
    0: "OK", 1: "BAD_MAGIC", 2: "BAD_CRC", 3: "UNKNOWN_OP",
    4: "BAD_ARG", 5: "BUSY", 6: "NOT_SUPPORTED",
}


def frame(op: int, payload: bytes = b"") -> bytes:
    if len(payload) > 59:
        raise ValueError("payload too long")
    b = bytearray(REPORT_SIZE)
    b[0] = MAGIC
    b[1] = op
    b[2] = len(payload)
    b[3:3 + len(payload)] = payload
    x = 0
    for i in range(REPORT_SIZE - 1):
        x ^= b[i]
    b[REPORT_SIZE - 1] = x
    return bytes(b)


def parse(buf: bytes):
    """Return (op, payload, status). Raises ValueError on malformed frames."""
    if len(buf) < REPORT_SIZE:
        raise ValueError("short report")
    b = buf[:REPORT_SIZE]
    if b[0] != MAGIC:
        raise ValueError("bad magic")
    x = 0
    for i in range(REPORT_SIZE - 1):
        x ^= b[i]
    if b[REPORT_SIZE - 1] != x:
        raise ValueError("bad checksum")
    op = b[1]
    n = b[2]
    if op == 0xFF:
        status = b[3]
        return (b[4], b"", status)
    return (op, bytes(b[3:3 + n]), 0)


class Controller:
    def __init__(self, path=None):
        self.dev = None
        self.path = path

    def open(self):
        if hid is None:
            raise RuntimeError("hidapi not installed: pip install hidapi")
        if self.path is not None:
            self.dev = hid.device()
            self.dev.open_path(self.path)
            return self
        for info in hid.enumerate():
            if (info.get("usage_page") == USAGE_PAGE
                    and info.get("usage") == USAGE
                    and info.get("vendor_id") in VENDORS):
                self.dev = hid.device()
                self.dev.open_path(info["path"])
                return self
        raise RuntimeError("controller HID config interface not found")

    def close(self):
        if self.dev is not None:
            try:
                self.dev.close()
            finally:
                self.dev = None

    def __enter__(self):
        return self.open()

    def __exit__(self, *exc):
        self.close()

    def command(self, op: int, payload: bytes = b""):
        if self.dev is None:
            raise RuntimeError("device not open")
        self.dev.send_feature_report(bytes([REPORT_ID]) + frame(op, payload))
        rsp = bytes(self.dev.get_feature_report(REPORT_ID, REPORT_SIZE + 1))
        if len(rsp) >= REPORT_SIZE + 1 and rsp[0] == REPORT_ID:
            rsp = rsp[1:]
        return parse(rsp)

    # ---- high level -------------------------------------------------
    def info(self):
        op, p, st = self.command(OP_INFO)
        if st:
            raise RuntimeError(STATUS.get(st, st))
        return {
            "proto": p[0], "fw": (p[1], p[2]),
            "profile": p[3], "profile_count": p[4], "flags": p[5],
            "nvm_loaded": bool(p[5] & 1), "usb_xbox": bool(p[5] & 2),
        }

    def settings(self):
        op, p, st = self.command(OP_GET)
        if st:
            raise RuntimeError(STATUS.get(st, st))
        return {
            "profile": p[0], "xbox_ble": p[1],
            "load_rc": p[9] - 256 if p[9] > 127 else p[9],
        }

    def set_profile(self, profile: int):
        try:
            return self.command(OP_SET_PROFILE, bytes([profile]))
        except OSError:
            # The controller re-enumerates as soon as the new mode is applied;
            # the reply may be lost mid-reset.  The command was sent.
            return (OP_SET_PROFILE | 0x80, b"", -1)

    def save(self):
        return self.command(OP_SAVE)

    def reset(self):
        return self.command(OP_RESET)

    def enter_sdp(self):
        """Reboot into ROM serial-download mode for a firmware update."""
        try:
            return self.command(OP_SDP)
        except OSError:
            # the device resets before the reply can be read
            return (OP_SDP | 0x80, b"", -1)


def _main(argv):
    if len(argv) < 2:
        print("usage: stadia_hid.py info|get|set-profile N|save|reset")
        return 2
    with Controller() as c:
        cmd = argv[1]
        if cmd == "info":
            print(c.info())
        elif cmd == "get":
            print(c.settings())
        elif cmd == "set-profile" and len(argv) >= 3:
            op, p, st = c.set_profile(int(argv[2], 0))
            print("sent (device re-enumerates)" if st == -1 else ("status: " + STATUS.get(st, st)))
        elif cmd == "save":
            op, p, st = c.save()
            print("status:", STATUS.get(st, st))
        elif cmd == "reset":
            op, p, st = c.reset()
            print("status:", STATUS.get(st, st))
        elif cmd == "sdp":
            op, p, st = c.enter_sdp()
            print("sent (device enters SDP)" if st == -1 else ("status: " + STATUS.get(st, st)))
        else:
            print("unknown command")
            return 2
    return 0


if __name__ == "__main__":
    raise SystemExit(_main(sys.argv))
