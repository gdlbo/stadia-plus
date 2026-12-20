#!/usr/bin/env python3
"""Combine our linked Slot-A payload with the Bruce image tail.

The field-return workaround permits an invalid RSA signature, but the Google
bootloader still expects the normal Bruce image shape: IVT entry at the vector
base, a CSF pointer at IVT+0x30, and the complete CSF/certificate tail.  The
tail is copied from a known Bruce-compatible image; its RSA signature is not
used as a source of trust in FIELD_RETURN mode.
"""
from __future__ import annotations

import struct
import sys
from pathlib import Path

SLOT_BASE = 0x60040000
IVT_OFF = 0xFF000
CSF_OFF = IVT_OFF + 0x30
MIN_PAYLOAD = 0x100000


def main() -> int:
    flags = {arg for arg in sys.argv[1:] if arg.startswith("--")}
    args = [arg for arg in sys.argv[1:] if not arg.startswith("--")]
    if len(args) != 3:
        print(f"usage: {sys.argv[0]} LINKED.bin BRUCE_TEMPLATE.bin OUTPUT.bin [--bruce-vectors]")
        return 2
    linked = bytearray(Path(args[0]).read_bytes())
    template = Path(args[1]).read_bytes()
    if len(linked) != MIN_PAYLOAD:
        raise SystemExit(f"linked image must be exactly 0x100000 bytes, got {len(linked):#x}")
    if len(template) <= CSF_OFF:
        raise SystemExit("Bruce template has no CSF tail")

    # The payload owns vectors/code/BuildInfo/IVT. Copy only the standard
    # Bruce CSF tail, then normalize the four IVT fields that matter here.
    out = linked[:CSF_OFF] + template[CSF_OFF:]
    struct.pack_into("<I", out, IVT_OFF + 0x04, SLOT_BASE)       # entry
    struct.pack_into("<I", out, IVT_OFF + 0x10, SLOT_BASE + IVT_OFF + 0x20)
    struct.pack_into("<I", out, IVT_OFF + 0x14, SLOT_BASE + IVT_OFF)
    struct.pack_into("<I", out, IVT_OFF + 0x18, SLOT_BASE + CSF_OFF)
    if "--bruce-vectors" in flags:
        # The Google bootloader may treat the 0x400-byte vector block as the
        # slot identity header. Keeping it byte-identical to a known-booting
        # image isolates code/startup changes from header changes.
        out[0:0x400] = template[0:0x400]
    Path(args[2]).write_bytes(out)
    print(f"wrote {len(out)} bytes to {args[2]}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
