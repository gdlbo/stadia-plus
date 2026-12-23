# Stadia+ Android

Android companion app for the Stadia+ firmware: connect over USB or
Bluetooth, switch profiles, adjust tuning and test input.

## Features

- Connect over USB or Bluetooth
- Switch between Switch Pro, Xbox, Stadia Classic, Stadia BLE and
  DualSense profiles
- Firmware, battery, calibration, tuning and pairing diagnostics
- Tuning: LED brightness, stick deadzone and response curve, trigger
  range, rumble strength, idle timers, remap of 16 physical buttons
  per profile (Assistant excluded), stick center and range
  calibration, rumble test
- Live input tester with raw vs tuned stick and trigger values
- Factory reset and reboot into update mode, each behind a confirmation
- English, Russian and Simplified Chinese; on Android 12 and newer the
  theme follows your wallpaper colors by default

The extended tuning set — per-stick settings, turbo, macros, audio
vibration, settings export/import — is in the desktop and web apps
for now; see the [desktop app](../desktop/README.md). Firmware
installation is also not in this app:
[Installing firmware](../docs/install-firmware.md). Bootloader status
can be checked here, but unlocking itself is a desktop-only step
(Windows or Linux) and is not built into any Stadia+ app yet — this
app only checks and points to a computer.

## Good to know

- Bluetooth asks for the Nearby Devices permission on Android 12+
  (fine location on Android 8–11); allow it and the same connection
  attempt continues
- USB asks for access to the attached controller when needed
- If Android already holds the controller as a system Bluetooth
  gamepad and configuration will not connect, disconnect or forget it
  in Bluetooth settings, then retry
- The input tester works while the app is open

## Building from source

See [Building from source](../docs/building.md#android-app).
