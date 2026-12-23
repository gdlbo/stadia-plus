# Firmware source

Freestanding Cortex-M7 Thumb C firmware (`-Os -ffreestanding -nostdlib`), structured as modular header files included directly by `main.c` and linked with `link_nor.ld` against `vendor/sbc_decoder` and `vendor/tiny_aes`.

## Build targets

- **`Makefile`**: produces raw 1 MiB payloads (`make` -> `build/stadia-plus.bin`, `make diag` -> `build/stadia-plus-diag.bin`) using a stub `build/build_id.h`, and runs all host-side unit tests (`make test`)
- **`../tools/build.ps1`**: writes the real `STADIA_BUILD_ID` (`<version>+<commit>.<UTC>`), compiles with the same feature defines as `Makefile`, merges the Bruce IVT/CSF tail from `../base/bruce_pvt_a_prod_signed.bin`, and validates the final bootable NOR image in `../out/`

Key compile-time flags in `Makefile` and `build.ps1` include `STADIA_PRODUCTION_NO_CDC`, `STADIA_XBOX_BLE`, `STADIA_DS_PC`, `STADIA_BLE_PROFILE`, `STADIA_BLE_SC`, `STADIA_BLE_RECONNECT_FIX`, `STADIA_JACK_AUDIO`, `STADIA_XBOX_A2DP`, `STADIA_ASSISTANT_BRIGHTNESS`, and `STADIA_START_RECONNECT`.

## Architecture notes

- **Vendor HID config channel (`hid_config.h`)**: exposes usage page `0xFF00` / usage `0x01` with a 64-byte feature report (ID `0x10`, `0x5A` magic, optional transaction byte at offset 62, XOR checksum at offset 63) plus an 8-byte interrupt IN report (`0x11`). EP0 handlers only copy into mailboxes; parsing and flash writes happen in the main loop
- **XIP-safe NVM (`nvm_flash.h`)**: performs sector erase and page program at `0x60027000` (tail of Application slot A) using raw FlexSPI IP commands reusing the boot LUTs, installing fallback LUT slots only if empty. D-cache is invalidated after writes so BEE decryption returns fresh bytes
- **Compatibility schema (`a20_tuning.h`)**: keeps 25-byte base, 36-byte v1, and 50-byte v2 tuning records aligned with ops `0x21`/`0x22`/`0x26`/`0x27`, `0x28`/`0x29`, and `0x2D`/`0x2E` so older companion apps continue to work

## Module map

### Core & profiles

| File | Role |
|---|---|
| `main.c` | Entry point, hardware init, USB/BT pump, and main loop |
| `controller_profile.h` | Profile definitions, global option bits (battery alert, debug CDC, tournament lock, audio rumble), and input mapping |
| `switch_pro.h`, `switch_rumble.h` | Retail 203-byte Switch Pro USB descriptor, emulated SPI flash (`0x10` subcommand reads), and rumble decoding |
| `ds_feedback.h` | DualSense BT (`0x31`) and USB (`0x02`) CRC/output handling for lightbar RGB, player LEDs, rumble, and battery byte |
| `stadia_hid_descriptor.h`, `xbox_hid_descriptor.h` | HID report descriptors for Stadia and Xbox modes |
| `rumble_adapt.h` | Motor adaptation and scaling for the two ERM motors |

### Tuning, gestures & extra features

| File | Role |
|---|---|
| `a20_tuning.h` | 50-key per-profile tuning record, shaping, validation, and embedded `@STADIA-BUILD@` stamp |
| `assistant_ux.h`, `assistant_brightness.h` | Assistant gestures (profile selector, LED profile blink, pairing reset, brightness chord) |
| `led_control.h` | 5-level brightness PWM scaling (`0%`–`100%`) and status LED patterns (key 47) |
| `battery_alert.h` | Low-battery LED warning logic |
| `start_reconnect.h` | Optional Menu-to-reconnect wireless gesture (disabled in production builds) |
| `macro.h` | 4-slot × 32-step macros (30 s max, Stadia/Assistant excluded, per-slot CRC32) |
| `host_slots.h` | Up to 4 BT host slots per radio identity in `HST1` record (slot 1 legacy, 2–4 dedicated BD_ADDR) |
| `audio_rumble.h` | ~120 Hz low-pass tap of USB headphone audio driving ERM rumble when host rumble is idle |

### USB & Bluetooth

| File | Role |
|---|---|
| `usb_wired.h`, `usb_profile_desc.h` | USB descriptors, composite Xbox `045E:5D10` + MS OS `XUSB10`, and fixed polling intervals (1 ms / 4 ms) |
| `usb_cdc.h`, `usb_cdc_off_desc.h` | Diagnostic CDC-ACM serial console and production descriptor variant without CDC |
| `ble_hogp.h`, `ble_sc.h`, `ble_sc_crypto.h`, `ble_crypto.h` | BLE HOGP service, vendor settings GATT service, and Secure Connections crypto |
| `ble_reconnect_policy.h`, `ble_stock_report.h` | BLE reconnect policy and stock-compatible report formatting |
| `bt_hid.h`, `bcm43458f_hcd.h`, `report_pacer.h` | Bluetooth Classic HID, BCM43458F firmware patch, and report pacing |

### Audio

| File | Role |
|---|---|
| `audio_jack.h`, `audio_pcm.h`, `audio_route.h` | 3.5 mm jack handling, PCM streaming, and audio routing |
| `audio_probe.h`, `audio_probe_i2c.h`, `audio_tone.h`, `audio_tone_hw.h`, `audio_tone_i2c.h` | Codec probing and I2C tone/bring-up helpers |
| `a2dp_sink.h`, `a2dp_output.h` | A2DP audio sink and output path |
| `AUDIO-NXP-NOTICE.txt` | License/attribution notice for NXP-derived audio code |

### Protocol, storage & build

| File | Role |
|---|---|
| `hid_config.h` | Vendor HID config descriptor and EP0 mailbox definitions |
| `nvm_flash.h` | FlexSPI IP flash driver for persistent records and bonds |
| `host_log.h` | Ring buffer of host output reports served to apps via `OP_HOST_LOG` |
| `link_nor.ld` | NOR flash linker script |
| `Makefile` | Raw payload build and host-side test runner |
| `vendor/sbc_decoder/`, `vendor/tiny_aes/` | Vendored SBC decoder and AES implementation with licenses |

## Host tests

```sh
make -C firmware/source test
```

Runs every `test_*.c` (compiled with `$HOSTCC -std=c11 -Wall -Wextra`) and every `test_*.py` with `$PYTHON`, covering profiles, tuning validation, macros, host slots, audio-to-rumble, safe-subset helpers, A20 BLE/USB session access, replies, persistence, and reset behavior.

Flashing and user guide: [../README.md](../README.md) and [docs/install-firmware.md](../../docs/install-firmware.md).
