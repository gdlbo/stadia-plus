# Stadia+ Android

Android companion app for Stadia+ firmware (Android 8+), combining a Kotlin platform shell with a Rust + Slint (`backend-android-activity-06`) UI and protocol core. Localized in English, Russian, and Simplified Chinese, with Material You wallpaper theming on Android 12+.

## What's supported

- **Connections**: USB OTG HID and Bluetooth LE (`0xFF10` GATT service)
- **Profiles**: switch between all five profiles
- **Diagnostics**: firmware version/build ID, battery level, calibration status, pairing/NVM info, host output-report log, and activity log
- **Tuning**: full per-profile tuning (independent stick deadzones/curves, deadzone shape, edge zone, anti-deadzone, invert/swap, trigger range and click point, shared LED brightness, rumble strength with left/right/both motor tests, idle timers, 16-button remap excluding Assistant with quick A/B and X/Y swaps, D-pad SOCD, turbo, stick center and range calibration, and clipboard share-code export/import)
- **Options**: low-battery warning, audio vibration, tournament lock, and debug mode toggles
- **Macros**: 4-slot × 32-step macro editor (triggers excluding Stadia/Assistant, step builder, save per slot)
- **Firmware update (USB)**: pick and validate a `.bin` image and flash over USB OTG using the shared `stadia_core::flasher` protocol (bundled flashloader blobs; refuses custom images on locked or unknown controllers)
- **Input tester**: live Stadia pad view (`shared/ui`), raw vs tuned stick/trigger values, and report interval/latency measurement while the app is in the foreground
- **Bootloader status check**: detects SDP lock state (`SP`/`SE`/`FR Blank`), enforces the `91`–`94` engineering-sample serial guard, and checks battery readiness (`FuseChecks.kt` + `stadia_core::fuse_checks`)
- **Maintenance**: factory reset and reboot into update mode, each behind a confirmation dialog

## Desktop only

- **Unlocking the controller (`FIELD_RETURN` eFuse)** — desktop-only on Windows or Linux; Android only checks lock state and points you to a computer. See [docs/install-firmware.md](../docs/install-firmware.md)

The extended tuning, D-pad SOCD, global options, macro editor, and USB firmware flashing additions have not yet been verified on real hardware.

## Android usage notes

- Bluetooth requests the Nearby Devices permission on Android 12+ (fine location on Android 8–11); once granted, the connection continues automatically
- USB requests permission for the attached controller when needed
- If Android already holds the controller as a system Bluetooth gamepad and BLE configuration fails to connect, disconnect or forget it in system Bluetooth settings and retry

## Architecture & layout

- `app/src/main/kotlin/dev/stadia/hidconfig/` — Kotlin shell: `MainActivity.kt`, `UsbHid.kt`, `BluetoothController.kt`, `GamepadInput.kt`, `FuseChecks.kt`, `appearance/WindowAppearance.kt`, `platform/NativeBridge.kt`
- `rust/src/` — Rust/Slint native library (`lib.rs`, `callbacks.rs`, `jni_bridge.rs`, `transport.rs`, `tuning.rs`, `flasher.rs`, `worker.rs`, `activity_log.rs`, `host_log.rs`, `i18n.rs`), linked against `shared/core` (`stadia-core`) and a vendored patched `btleplug` in `rust/vendor/btleplug`
- `rust/ui/`, `rust/locales/` — mobile Slint views (`views/`) and `en`/`ru`/`zh` translations

## Building & testing

See [docs/building.md#android-app](../docs/building.md#android-app).
