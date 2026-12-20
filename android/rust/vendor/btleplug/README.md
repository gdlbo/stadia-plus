# Vendored btleplug

This directory contains the `btleplug` Rust crate used by the Android application for Bluetooth Low Energy communication. The Android build selects this local copy through the `[patch.crates-io]` entry in `android/rust/Cargo.toml`.

The vendored crate includes the Rust BLE implementation and Android Java integration helpers. Upstream license and copyright details are in `LICENSE.md`. Local edits and upstream version information should be verified against the crate manifest and source before updating this copy.
