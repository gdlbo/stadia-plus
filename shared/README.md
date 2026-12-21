# Shared code

Used by both the desktop (`desktop/`) and the Android (`android/rust/`) apps.

- `core/` (`stadia-core`, Rust) — the controller configuration protocol (frames,
  opcodes, tuning validation, firmware build stamp) and the runtime
  localization layer. Each app registers its own Russian `.po` catalog.
- `ui/` (Slint) — pieces that look and behave the same everywhere:
  - `motion.slint`: motion tokens (`M3Motion`) and the `SmoothAxis` / `SmoothLevel`
    helpers that glide sticks, triggers and bars between input samples;
  - `m3_icon.slint`: theme-colored [Material Symbols Rounded](ui/assets/material-symbols/README.md)
    for app navigation and actions;
  - `stadia_pad.slint`, `pad_glyph.slint`, `assets/`: the controller drawing used by
    both input testers (theme-free, platform differences are properties).

The remaining Material components stay per app. The touch layout uses larger
targets and Material You colours, while the desktop layout is denser. They share
the motion tokens through each app's `theme.slint`.
