# Stadia Plus

Open-source tools and firmware for configuring and using the Google Stadia Controller. The repository includes controller firmware, Android and desktop apps, and Python utilities for the HID configuration interface.

## Repository contents

- `firmware/` — firmware source, vendor components, build and image-validation scripts, and flashing tools. See [firmware/README.md](firmware/README.md).
- `android/` — Android app with a Slint interface and Rust Bluetooth Low Energy support. See [android/README.md](android/README.md).
- `desktop/` — Rust desktop app and command-line tool, with Slint UI components and controller input testing.
- `python/` — Python HID protocol module, command-line interface, GUI, and protocol tests.

## Requirements

Requirements vary by component. Firmware builds require the ARM GNU toolchain and Python. Android builds require the Android SDK/NDK and Rust with `cargo-ndk`. Desktop builds use Rust and Cargo. The Python tools use Python 3, and controller access requires `hidapi`.

## Getting started

Read the component README files for firmware and Android setup and build instructions. For the desktop Rust app, build from the `desktop` directory with Cargo. The Python GUI can be started from `python` with `python stadia_gui.py` after installing `hidapi`.

## License

This repository includes third-party components with their own licenses. Check the license files in the relevant component directories before redistribution.
