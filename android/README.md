# Stadia+ Android

Android companion app for the Stadia+ firmware: connect over USB or
Bluetooth, switch profiles, adjust tuning and test input.

## Features

- Connect over USB or Bluetooth
- Switch between Switch Pro, Xbox, Stadia Classic, Stadia BLE and
  DualSense profiles
- Firmware, battery, calibration, tuning and pairing diagnostics
- Tuning: LED brightness, stick deadzone and response curve, trigger
  range, rumble strength, idle timers, remap of all 17 physical buttons
  per profile, stick center and range calibration, rumble test
- Live input tester with raw vs tuned stick and trigger values
- Factory reset and reboot into update mode, each behind a confirmation
- English, Russian and Simplified Chinese; on Android 12 and newer the
  theme follows the wallpaper colors (Monet) by default, and the
  Stadia theme is used below that

The extended tuning set — per-stick settings, turbo, macros, audio
vibration, settings export/import — is in the desktop and web apps
for now; see the [desktop app](../desktop/README.md). Firmware
installation is also not in this app:
[Installing firmware](../docs/install-firmware.md). Bootloader status
can be checked here, but unlocking itself is a desktop-only step
(Windows or Linux) and is not built into any Stadia+ app yet — this
app only checks and points to a computer.

## Layout

```text
android/
├── app/src/main/kotlin/   NativeActivity, Bluetooth, USB, input, appearance
└── rust/
    ├── src/               BLE, protocol and UI event handling
    └── ui/                Slint views, theme, components
```

Shared protocol and UI pieces live in [`../shared/`](../shared/README.md).

## Build

JDK 21, Android SDK platform 36, build-tools 36.0.0,
NDK 29.0.14206865, `cargo-ndk`, Rust targets
`aarch64-linux-android` and `armv7-linux-androideabi`. From this
directory (Windows: `gradlew.bat`):

```sh
./gradlew --no-daemon assembleDebug   -PrustProfile=debug
./gradlew --no-daemon assembleRelease -PrustProfile=release
./gradlew --no-daemon testDebugUnitTest
./gradlew --no-daemon lintDebug
# x86_64 emulator:
./gradlew assembleDebug -PrustProfile=debug -PandroidAbis=x86_64
```

Release APKs are unsigned by default; `-PsignReleaseWithDebugKey=true`
signs with the debug key for local/CI installs only. More detail:
[Building from source](../docs/building.md#android-app).

## Behavior notes

- Bluetooth asks for Nearby Devices permission on Android 12+ (fine
  location on Android 8–11); the same connection attempt continues
  after permission is granted
- USB asks for access to the attached controller when needed
- A bonded controller is tried before BLE scanning. If Android already
  holds the controller as a system HID gamepad, disconnect or forget it
  in Bluetooth settings before retrying configuration
- The input tester reads Android gamepad events while the app is
  active
- Dialogs are bottom sheets; drag a sheet down by its body or header
  to dismiss it. Back closes one layer at a time — there is no
  predictive-back preview
