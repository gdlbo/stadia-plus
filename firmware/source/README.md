# Firmware source

Stadia Controller firmware for the NXP MIMXRT1061 and Broadcom
BCM43458: five controller profiles, USB and Bluetooth transports,
per-profile tuning, audio, rumble and persistent settings in NOR flash.

## Key files

- `main.c` — entry point and main controller implementation
- `controller_profile.h` — profile definitions and input mapping
- `a20_tuning.h` — per-profile tuning record: sticks, triggers, remap,
  turbo, validation
- `assistant_ux.h` — Assistant-button gestures: profile selection,
  pairing reset, LED indication (see [hotkeys](../../docs/hotkeys.md))
- `usb_wired.h`, `usb_profile_desc.h` — USB identities and polling
  intervals per profile
- `ble_hogp.h`, `bt_hid.h`, `report_pacer.h` — Bluetooth LE and Classic
  HID, report pacing
- `hid_config.h` — vendor HID configuration protocol used by the apps
- `nvm_flash.h` — persistent settings, tuning records and bond storage
- `audio_*.h`, `a2dp_*.h` — USB audio, A2DP and headset routing
- `ds_feedback.h` — DualSense-mode feedback handling
- `link*.ld` — linker layouts for the image targets
- `Makefile` — source-level build configuration; the production NOR
  image is built by `../tools/build.ps1` from the repository root
- `test_*.c`, `test_*.py` — host-side protocol and firmware tests,
  run in CI
- `vendor/` — third-party SBC decoder and AES implementation, with
  provenance and license files

Build and flashing instructions: [../README.md](../README.md) and
[Installing firmware](../../docs/install-firmware.md).
