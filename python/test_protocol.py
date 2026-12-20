#!/usr/bin/env python3
"""Offline self-test for the HID config codec (no hardware needed)."""
import sys
import os

sys.path.insert(0, os.path.dirname(__file__))
from stadia_hid import frame, parse, MAGIC, OP_INFO, OP_SET_PROFILE, REPORT_SIZE


def test_frame_layout():
    b = frame(OP_SET_PROFILE, bytes([3]))
    assert len(b) == REPORT_SIZE
    assert b[0] == MAGIC and b[1] == OP_SET_PROFILE and b[2] == 1 and b[3] == 3
    x = 0
    for i in range(63):
        x ^= b[i]
    assert b[63] == x


def test_parse_ok():
    # device -> host: op | 0x80, 18-byte info payload
    payload = bytes([1, 2, 0, 3, 5, 3]) + bytes(12)
    b = bytearray(frame(OP_INFO | 0x80, payload))
    op, p, st = parse(bytes(b))
    assert op == (OP_INFO | 0x80) and st == 0
    assert p[0] == 1 and p[3] == 3 and p[4] == 5


def test_parse_error_frame():
    b = bytearray(frame(0, b""))
    b[1] = 0xFF
    b[2] = 2
    b[3] = 3          # UNKNOWN_OP
    b[4] = OP_INFO
    x = 0
    for i in range(63):
        x ^= b[i]
    b[63] = x
    op, p, st = parse(bytes(b))
    assert op == OP_INFO and st == 3


def test_bad_checksum():
    b = bytearray(frame(OP_INFO))
    b[63] ^= 0xFF
    try:
        parse(bytes(b))
        raise AssertionError("checksum not detected")
    except ValueError as e:
        assert "checksum" in str(e)


if __name__ == "__main__":
    test_frame_layout()
    test_parse_ok()
    test_parse_error_frame()
    test_bad_checksum()
    print("hid-config protocol self-test: OK")
