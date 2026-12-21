# Firmware

Custom firmware for the Google Stadia Controller, based on the NXP MIMXRT1061 and Broadcom BCM43458. This directory contains the firmware source, build scripts, image-validation tools, and utilities for programming the controller.

## Contents

- `source/` — firmware implementation, linker scripts, build configuration, tests, and vendored codec and cryptography sources.
- `base/` — signed Bruce image used as the template for the expected NOR image layout.
- `tools/` — production build and validation scripts, image assembly, and controller flashing utilities.
- `out/` — generated NOR images. Created by the build process.

## Build

Requirements are Python 3 and the ARM GNU toolchain, including `arm-none-eabi-gcc` and `arm-none-eabi-objcopy`.

Run from the repository root:

```powershell
powershell -ExecutionPolicy Bypass -File firmware/tools/build.ps1
```

The default build creates a production NOR image under `firmware/out/`. Use the script's `-DiagnosticCdc` option for a diagnostic build with CDC enabled. Use `-StartReconnect` to enable the legacy Start-button reconnect behavior.

## Build identifier

Every build is stamped with `<version>+<commit>.<UTC time>`, for example `0.1.0+1a2b3c4.20261221T1430Z`. The version comes from `firmware/VERSION`; `-dirty` is appended to the commit when tracked sources are modified, and `SOURCE_DATE_EPOCH` makes the time reproducible. The identifier is

- compiled into the image behind an `@STADIA-BUILD@` marker, so tools can read it from a `.bin` before flashing (`validate_image.py` prints it, and the desktop app shows it in the file report);
- returned by the vendor HID `BUILD` request (op `0x20`), which the desktop app shows as *Firmware build* and *Built* in the controller details;
- written next to the image as `*.nor.bin.sha256` and `*.build.json`.

## Flashing

Use the desktop app (Tools → Install firmware). It enters the NXP boot ROM, loads the flashloader and writes the image natively over USB HID, so on Windows and Linux there is no Python, WSL, usbipd or driver replacement (Zadig/WinUSB) involved: both update-mode devices (`1fc9:0135`, `15a2:0073`) are plain HID devices. On Linux install the udev rule from `desktop/packaging/linux` first.

Unsigned/custom firmware needs the controller's one-time FIELD_RETURN unlock; official signed images can be written to a locked controller. Hardware recovery when the HID path is unavailable: hold OPTIONS while plugging USB (`18d1:946b`), then press OPTIONS + ASSISTANT + A + Y to enter SDP (`1fc9:0135`) and retry.

The scripts in `tools/` (`flash_win.py`, `flash_prod.ps1`, `stadiatool`) remain as reference and recovery tools.

## Source and third-party code

`source/README.md` describes the firmware implementation and the vendored components. Third-party license and attribution files are kept with their corresponding sources.
