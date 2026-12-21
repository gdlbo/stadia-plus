#!/usr/bin/env python3
"""Static checks for the experimental unsigned NOR application image.

This does not prove that the Google bootloader will launch the image. It only
checks the fixed slot descriptors and addresses that can be validated without
hardware.
"""
from __future__ import annotations

import struct
import sys
from pathlib import Path

SLOT_BASE = 0x60040000
SLOT_SIZE = 0x7C0000
BUILDINFO = 0x400
IVT_WORDS = 8


def u32(data: bytes, off: int) -> int:
    return struct.unpack_from("<I", data, off)[0]


def main() -> int:
    if len(sys.argv) != 2:
        print(f"usage: {sys.argv[0]} IMAGE.bin", file=sys.stderr)
        return 2
    path = Path(sys.argv[1])
    data = path.read_bytes()
    errors: list[str] = []
    if len(data) > SLOT_SIZE:
        errors.append(f"image exceeds slot: {len(data):#x} > {SLOT_SIZE:#x}")
    if len(data) < BUILDINFO + 0x100:
        errors.append("image is shorter than BuildInfo")
    else:
        fields = struct.unpack_from("<6I", data, BUILDINFO)
        if fields[:5] != (0x747315A2, 1, 0x100, 2, 0x01000000):
            errors.append(f"invalid BuildInfo header: {fields[:5]!r}")
        if u32(data, BUILDINFO + 0xFC) != 0x4786CD88:
            errors.append("invalid BuildInfo footer")

    reset = u32(data, 4)
    ivt_addr = u32(data, 0x1C)
    if not (SLOT_BASE <= (reset & ~1) < SLOT_BASE + SLOT_SIZE and reset & 1):
        errors.append(f"reset vector is not Thumb XIP address: {reset:#x}")
    elif (reset & ~1) != SLOT_BASE + 0x500:
        errors.append(
            f"reset vector must be slot+0x500 for the Bruce contract: {reset:#x}"
        )
    if not (SLOT_BASE <= ivt_addr < SLOT_BASE + len(data)):
        errors.append(f"IVT pointer is outside image: {ivt_addr:#x}")
    else:
        ivt_off = ivt_addr - SLOT_BASE
        if ivt_off + IVT_WORDS * 4 > len(data):
            errors.append("truncated IVT")
        else:
            ivt = struct.unpack_from("<8I", data, ivt_off)
            if ivt[0] != 0x412000D1:
                errors.append(f"invalid IVT header: {ivt[0]:#x}")
            if ivt[4] < SLOT_BASE or ivt[4] >= SLOT_BASE + len(data):
                errors.append(f"boot_data pointer is outside image: {ivt[4]:#x}")
            if ivt[5] != ivt_addr:
                errors.append(f"IVT self mismatch: {ivt[5]:#x} != {ivt_addr:#x}")
            if ivt[6] != ivt_addr + 0x30:
                errors.append(
                    f"CSF pointer must be IVT+0x30: {ivt[6]:#x} != {ivt_addr + 0x30:#x}"
                )

    if errors:
        print("NOR IMAGE INVALID")
        for error in errors:
            print(f"- {error}")
        return 1
    print("NOR IMAGE STATIC CHECKS OK")
    print(f"size={len(data)} bytes slot_base={SLOT_BASE:#x} ivt={ivt_addr:#x}")
    marker = b"@STADIA-BUILD@"
    at = data.find(marker)
    if at < 0:
        print("build=unstamped (no @STADIA-BUILD@ marker)")
    else:
        end = at + len(marker)
        while end < len(data) and 0x21 <= data[end] <= 0x7E:
            end += 1
        print(f"build={data[at + len(marker):end].decode('ascii')}")
    print(f"sha256={__import__('hashlib').sha256(data).hexdigest()}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
