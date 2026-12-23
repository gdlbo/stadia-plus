# Firmware

Custom freestanding C firmware for the Google Stadia Controller, targeting the NXP i.MX RT1061 (Cortex-M7) paired with a BCM43458F wireless chip.

The firmware compiles with `arm-none-eabi-gcc` into a 1 MiB raw payload, which `firmware/tools/build.ps1` merges onto `firmware/base/bruce_pvt_a_prod_signed.bin` to produce a bootable NOR image. Each build tracks its version in `firmware/VERSION` and embeds an `@STADIA-BUILD@<version>+<commit>.<UTC>` marker so companion apps can identify both live firmware and `.bin` files before flashing.

> **Use at your own risk.** Custom firmware requires a permanent, one-time `FIELD_RETURN` eFuse unlock on the controller. Flashing a bad or interrupted image can brick the pad, though SDP update mode remains available for recovery. See [docs/install-firmware.md](../docs/install-firmware.md).

## Profiles & host compatibility

Each profile owns a separate tuning record and Bluetooth bond store in NOR flash. Switch profiles from any companion app or via the Assistant hotkeys in [docs/hotkeys.md](../docs/hotkeys.md). Fixed polling rates are listed in [docs/features.md](../docs/features.md#polling-rates).

- **Switch Pro**: ships the retail 203-byte Pro Controller USB report descriptor and emulated SPI flash (`0x10` subcommand reads) so hosts validate it properly; runs over BT Classic and USB, tested on Switch OLED and recognized as a genuine Pro Controller; no USB headset audio
- **Xbox**: enumerates over USB as composite `045E:5D10` with MS OS 1.0 Extended Compat ID `XUSB10`, binding `xusb22` only to the gamepad interface so Windows keeps USB headset audio and the vendor HID config interface accessible alongside XInput; runs over BLE wirelessly with full wireless configuration
- **Stadia Classic & Stadia BLE**: identical over USB (including headset audio); Classic uses classic Bluetooth HID for older hosts/TVs, while BLE uses HOGP with Secure Connections for lower power and wireless configuration
- **DualSense**: handles both Bluetooth Classic (`0x31`) and USB (`0x02`) output reports (lightbar RGB, player indicator LEDs, rumble, battery status byte) plus USB headset audio; basic DualSense only — no gyro, touchpad, or adaptive triggers since the hardware lacks them

## Tuning, options & storage

- **50-key tuning schema (base + v1 + v2)**: stores per-profile stick, trigger, 16-button remap (Assistant excluded), turbo, SOCD, shared LED brightness/pattern, rumble scaling, idle timer, and calibration settings (full user list in [docs/features.md](../docs/features.md#customization-and-tuning))
- **Global NVM options**: low-battery alert, tournament lock (`Capture + Options + Menu` for 2 s), and a debug flag that re-enables the USB CDC serial console on a production image without reflashing
- **XIP-safe NOR persistence**: `nvm_flash.h` writes to the unused tail sector of Application slot A (`0x60027000`) using raw FlexSPI IP commands that reuse the boot LUTs, avoiding any reconfiguration of FlexSPI while executing in place
- **Separate tail records**: macros and multi-host slots live in their own versioned NVM records so a corrupted slot never wipes main settings or bonds
- **Macros** (`macro.h`): 4 slots of up to 32 steps (up to 30 s per slot), Stadia and Assistant excluded, per-slot CRC32
- **Multi-host slots** (`host_slots.h`): up to 4 BT pairings per radio identity (`HST1` record); slot 1 keeps the legacy address, slots 2–4 each get a dedicated BD_ADDR and bond entry
- **Audio vibration** (`audio_rumble.h`): read-only ~120 Hz low-pass tap of USB headphone audio driving the two ERM motors when the host sends no rumble (disabled in DualSense mode)

## Building & flashing

Build commands, variants (`-DiagnosticCdc`, `-StartReconnect`, `-NoPackage`), and host tests: [docs/building.md#firmware](../docs/building.md#firmware). Flashing and unlock: [docs/install-firmware.md](../docs/install-firmware.md). Source module guide: [source/README.md](source/README.md).
