#!/usr/bin/env python3
"""Complete Windows-native Stadia Controller flash without WSL or usbipd.

For this project's custom firmware the GUI can enter SDP by itself.  On stock
or other firmware the controller must be put into NXP SDP mode (1fc9:0135)
manually: hold Options (three dots) while plugging USB-C, release it, then hold
Options + Assistant + A + Y for about one second.  This script waits for SDP
(or an already running flashloader 15a2:0073) and reports the controller state.

Only known Google-signed stock images may be written to a locked (SP/SE Blank)
controller.  Unsigned/custom firmware requires the one-time, irreversible
FIELD_RETURN eFuse unlock; this script detects that state and explains it but
does not burn fuses itself.

The SDP stage uses pyusb/WinUSB in-process and falls back to HID via hidapi;
the flashloader stage uses hidapi.  Direct USB/HID access
is the approach used by Windows-native Stadia projects such as
https://github.com/KetsuMonda/Stadia-CFW-Studio and
https://github.com/4c304af/StadiaToolBox — no Linux VM or usbipd required.
"""
from __future__ import annotations

import argparse
import hashlib
import struct
import sys
import threading
import time
from pathlib import Path

TOOLS = Path(__file__).resolve().parent
STADIATOOL = TOOLS / "stadiatool"
sys.path.insert(0, str(TOOLS))

import flash_windows as fw  # noqa: E402

SDP_ID = (0x1FC9, 0x0135)
FL_ID = (0x15A2, 0x0073)
OFFICIAL_IMAGE_SHA256 = frozenset({
    "466ddd2dbcd8d1a66e2826f25849a6e5e45d9bb7e696e3fe0d500af56a5507a3",  # PVT Bruce
    "e0bbada02813b3bae8657261502bf36c6f93d1f46da3005b2bfae27a794bcaf0",  # DVT stage
    "2ba45219a35403c43a1a65130b278823b04f05635efe1c4a5a6989a0c78b7245",  # DVT dev
})


def log(message: str) -> None:
    print(message, flush=True)


def _usb_find(vid: int, pid: int):
    try:
        import usb.core

        return usb.core.find(idVendor=vid, idProduct=pid)
    except Exception:
        return None


def _usb_dispose(device) -> None:
    try:
        import usb.util

        usb.util.dispose_resources(device)
    except Exception:
        pass


def find_usb(vid: int, pid: int) -> bool:
    """Probe a WinUSB device and release the handle before a child opens it."""
    device = _usb_find(vid, pid)
    if device is None:
        return False
    _usb_dispose(device)
    return True


def sdp_probe() -> tuple[bool, str | None]:
    """Return (present, product string) for SDP, trying WinUSB first."""
    device = _usb_find(*SDP_ID)
    if device is not None:
        try:
            product = str(device.product or "").strip()
        except Exception:
            product = ""
        finally:
            _usb_dispose(device)
        return True, product
    try:
        entries = fw.hid.enumerate(*SDP_ID)
    except Exception:
        entries = []
    if entries:
        return True, str(entries[0].get("product_string") or "").strip()
    return False, None


def _sdp_locked(product: str | None) -> bool:
    """Only the FR (FIELD_RETURN) product string confirms a permanent unlock."""
    text = (product or "").lower()
    return not ("fr blank" in text or "field return" in text)


def probe_mode() -> str:
    if fw.hid.enumerate(*FL_ID):
        return "flashloader"
    present, product = sdp_probe()
    if present:
        return "sdp_locked" if _sdp_locked(product) else "sdp_unlocked"
    if find_usb(0x18D1, 0x9400) or fw.hid.enumerate(0x18D1, 0x9400):
        return "stock"
    if find_usb(0x18D1, 0x946B) or fw.hid.enumerate(0x18D1, 0x946B):
        return "bootloader"
    return "none"


class UsbSdpHid:
    """pyusb HID transport for SDP (control SET_REPORT + interrupt IN).

    This is the same protocol as stadiatool's hid.py, kept in-process so the
    helper does not need to spawn another Python interpreter while its stdout
    is a pipe owned by the GUI.
    """

    def __init__(self, device):
        import usb.core
        import usb.util

        self.device = device
        self.device.set_configuration()
        interface = usb.util.find_descriptor(
            device.get_active_configuration(), bInterfaceClass=3
        )
        if interface is None:
            raise RuntimeError("SDP device has no HID interface")
        self.in_endpoint = None
        self.out_endpoint = None
        for endpoint in interface:
            if usb.util.endpoint_type(endpoint.bmAttributes) != usb.util.ENDPOINT_TYPE_INTR:
                continue
            if usb.util.endpoint_direction(endpoint.bEndpointAddress) == usb.util.ENDPOINT_IN:
                self.in_endpoint = endpoint
            else:
                self.out_endpoint = endpoint
        if self.in_endpoint is None:
            raise RuntimeError("SDP HID interface has no interrupt IN endpoint")
        self.report_event = threading.Event()
        self.report_queue = []
        threading.Thread(target=self._reader, daemon=True).start()

    def _reader(self) -> None:
        import usb.core

        while True:
            try:
                report = self.device.read(
                    self.in_endpoint.bEndpointAddress,
                    self.in_endpoint.wMaxPacketSize,
                    5000,
                )
            except usb.core.USBTimeoutError:
                continue
            except usb.core.USBError:
                return
            if len(self.report_queue) >= 30:
                self.report_queue.pop(0)
            self.report_queue.append(bytes(report))
            self.report_event.set()

    def write_report(self, report: bytes) -> None:
        import usb.util

        if self.out_endpoint is not None:
            self.device.write(self.out_endpoint.bEndpointAddress, bytes(report), 5000)
        else:
            self.device.ctrl_transfer(
                usb.util.CTRL_TYPE_CLASS | usb.util.CTRL_RECIPIENT_INTERFACE | usb.util.CTRL_OUT,
                0x09,
                0x200 | report[0],
                0,
                bytes(report),
                5000,
            )

    def read_report(self, wait: float | None = None) -> bytes | None:
        self.report_event.clear()
        if not self.report_queue:
            if not wait:
                return None
            if not self.report_event.wait(wait):
                raise TimeoutError("SDP read timed out")
        return self.report_queue.pop(0)


class UsbSdp:
    def __init__(self, hid_transport: UsbSdpHid):
        self.hid = hid_transport

    def _command(self, type_: int, address: int, data_count: int) -> None:
        self.hid.write_report(
            struct.pack(">BHIBIIB", 1, type_, address, 0, data_count, data_count, 0)
        )

    def write_file(self, address: int, data: bytes) -> int:
        self._command(0x0404, address, len(data))
        sent = 0
        while sent < len(data):
            chunk = data[sent:sent + 1024]
            chunk += b"\0" * (1024 - len(chunk))
            self.hid.write_report(b"\x02" + chunk)
            sent += len(chunk)
        while True:
            report = self.hid.read_report(1.0)
            if report is None:
                raise TimeoutError("SDP write_file: no response")
            if report[0] == 0x03:
                continue
            if report[0] == 0x04:
                return struct.unpack(">I", report[1:5])[0]
            raise RuntimeError(f"SDP unexpected report id {report[0]:#x}")

    def jump_address(self, address: int) -> None:
        self._command(0x0B0B, address, 0)


def load_flashloader_usb() -> None:
    device = _usb_find(*SDP_ID)
    if device is None:
        raise RuntimeError("SDP device disappeared before flashloader upload")
    try:
        transport = UsbSdpHid(device)
        sdp = UsbSdp(transport)
        data = (STADIATOOL / "data" / "restricted_ivt_flashloader.bin").read_bytes()
        log(f"flashloader image is {len(data)} bytes")
        result = sdp.write_file(0x20000000, data)
        log(f"SDP load result: 0x{result:08x}")
        if result != 0x88888888:
            raise RuntimeError(f"SDP write failed with result 0x{result:08x}")
        sdp.jump_address(0x20000400)
    finally:
        try:
            _usb_dispose(device)
        except Exception:
            pass


def sdp_command(transport: fw.HidTransport, type_: int, address: int,
                data_count: int) -> None:
    transport.write_report(
        struct.pack(">BHIBIIB", 1, type_, address, 0, data_count, data_count, 0)
    )


def load_flashloader_hid() -> None:
    """Fallback for SDP bound to the standard Windows HID driver."""
    dev = fw.open_hid(*SDP_ID, wait=0)
    try:
        transport = fw.HidTransport(dev)
        data = (STADIATOOL / "data" / "restricted_ivt_flashloader.bin").read_bytes()
        log(f"flashloader image is {len(data)} bytes")
        sdp_command(transport, 0x0404, 0x20000000, len(data))
        sent = 0
        while sent < len(data):
            chunk = data[sent:sent + 1024]
            chunk += b"\0" * (1024 - len(chunk))
            transport.write_report(b"\x02" + chunk)
            sent += len(chunk)
        while True:
            report = transport.read_report(1.0)
            if report is None:
                raise TimeoutError("SDP write_file: no response")
            if report[0] == 0x03:
                continue
            if report[0] == 0x04:
                result = struct.unpack(">I", report[1:5])[0]
                break
            raise RuntimeError(f"SDP unexpected report id {report[0]:#x}")
        log(f"SDP load result: 0x{result:08x}")
        if result != 0x88888888:
            raise RuntimeError(f"SDP write failed with result 0x{result:08x}")
        sdp_command(transport, 0x0B0B, 0x20000400, 0)
    finally:
        dev.close()


def load_flashloader(wait_seconds: float, image_official: bool) -> None:
    if fw.hid.enumerate(*FL_ID):
        log("Flashloader already running (15a2:0073).")
        return

    log("Waiting for controller in SDP mode (1fc9:0135)...")
    deadline = time.monotonic() + wait_seconds
    found_via_usb = False
    while time.monotonic() < deadline:
        if fw.hid.enumerate(*FL_ID):
            log("Flashloader already running (15a2:0073).")
            return
        if find_usb(*SDP_ID):
            found_via_usb = True
            break
        if fw.hid.enumerate(*SDP_ID):
            break
        time.sleep(0.5)
    else:
        raise RuntimeError(
            "Controller was not found in SDP mode. Keep it connected over USB "
            "and retry, or reconnect it and use Install firmware again."
        )

    _, product = sdp_probe()
    locked = _sdp_locked(product)
    if locked and not image_official:
        raise RuntimeError(
            "Controller is locked (SP/SE Blank or unknown SDP state). "
            "Unsigned/custom firmware requires a one-time permanent FIELD_RETURN eFuse unlock. "
            "Use a trusted FIELD_RETURN fuse tool first, then return here. "
            "Controllers reporting FR Blank need no unlock; official Google-signed stock images can be flashed without unlocking."
        )
    if locked:
        log("SDP state: locked (SP/SE Blank); image is official Google-signed stock — no fuse unlock needed.")
    else:
        log("SDP state: FR Blank — permanently unlocked (FIELD_RETURN); no fuse change needed.")

    if found_via_usb:
        log("SDP device found via WinUSB. Loading NXP flashloader...")
        load_flashloader_usb()
    else:
        log("SDP device found via HID. Loading NXP flashloader...")
        load_flashloader_hid()

    log("Waiting for flashloader (15a2:0073)...")
    deadline = time.monotonic() + max(wait_seconds, 30)
    while time.monotonic() < deadline:
        if fw.hid.enumerate(*FL_ID):
            break
        time.sleep(0.5)
    else:
        raise RuntimeError("Flashloader did not appear after loading SDP image.")
    time.sleep(0.6)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("image", type=Path, nargs="?", help="packaged NOR image (.bin)")
    parser.add_argument("--wait", type=float, default=30, help="SDP wait seconds")
    parser.add_argument("--self-test", action="store_true",
                        help="check Python/HID/USB dependencies without opening a device")
    parser.add_argument("--probe", action="store_true",
                        help="print controller mode (flashloader/sdp_unlocked/sdp_locked/stock/bootloader/none)")
    args = parser.parse_args()
    if args.self_test:
        import hid  # noqa: F401
        import usb.core  # noqa: F401

        log(f"Python {sys.version.split()[0]}; hidapi and pyusb available.")
        return 0
    if args.probe:
        print(probe_mode(), flush=True)
        return 0
    if args.image is None:
        parser.error("image is required unless --self-test is used")
    image = args.image.resolve()
    if not image.is_file():
        raise RuntimeError(f"image not found: {image}")
    log(f"Image: {image} ({image.stat().st_size} bytes)")
    image_bytes = image.read_bytes()
    image_official = hashlib.sha256(image_bytes).hexdigest() in OFFICIAL_IMAGE_SHA256
    log("Image signature: official Google-signed stock" if image_official else "Image signature: unsigned/custom firmware")

    load_flashloader(args.wait, image_official)
    log("Opening HID flashloader...")
    dev = fw.open_hid(*FL_ID, wait=30)
    try:
        fw.flash(fw.Flashloader(fw.HidTransport(dev)), image_bytes)
    finally:
        try:
            dev.close()
        except Exception:
            pass
    return 0


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except Exception as exc:
        import tempfile
        import traceback

        detail = traceback.format_exc()
        try:
            (Path(tempfile.gettempdir()) / "stadia-flash-error.log").write_text(
                detail, encoding="utf-8"
            )
        except Exception:
            pass
        print(detail, file=sys.stderr, flush=True)
        print(f"ERROR: {type(exc).__name__}: {exc}", file=sys.stderr, flush=True)
        raise SystemExit(1)
