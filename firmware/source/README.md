# Firmware source

This directory contains the Stadia Controller firmware for the NXP MIMXRT1061 and Broadcom BCM43458. The implementation provides wired and wireless controller profiles, USB and BLE configuration interfaces, audio and rumble support, and persistent settings where enabled by the build configuration.

## Key files

- `main.c` — firmware entry point and main controller implementation.
- `controller_profile.h` — shared controller profile and input definitions.
- `hid_config.h` — vendor HID settings protocol.
- `usb_wired.h`, `ble_hogp.h`, and `bt_hid.h` — wired USB, BLE HID, and Bluetooth Classic HID support.
- `nvm_flash.h` — persistent settings and bond storage.
- `link*.ld` — linker layouts for the supported image targets.
- `Makefile` — source-level build configuration. For the production NOR image, use `../tools/build.ps1` from the repository root.
- `test_*.py` and `test_*.c` — focused protocol and firmware tests.
- `vendor/` — third-party SBC decoder and AES implementation with provenance and license files.

The production build options and image assembly are managed by `firmware/tools/build.ps1`. See [the firmware guide](../README.md) for build and flashing instructions.
