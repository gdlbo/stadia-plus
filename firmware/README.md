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

## Flashing

Connect the controller over USB in a supported HID mode, then run:

```powershell
powershell -ExecutionPolicy Bypass -File firmware/tools/flash_prod.ps1
```

The flashing script uses the controller's vendor HID interface to enter NXP SDP mode, then runs the SDP flashloader through WSL and `stadiatool`. See `tools/flash_prod.ps1` for options such as the firmware image, WSL distribution, and tool directory.

## Source and third-party code

`source/README.md` describes the firmware implementation and the vendored components. Third-party license and attribution files are kept with their corresponding sources.
