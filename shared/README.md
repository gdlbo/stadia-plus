# Shared code

Used by both the desktop (`desktop/`) and the Android (`android/rust/`) apps.

- `core/` (`stadia-core`, Rust) — the controller configuration protocol (frames,
  opcodes, tuning validation, firmware build stamp) and the runtime
  localization layer. Each app registers its own Russian `.po` catalog.
- `ui/` (Slint) — pieces that look and behave the same everywhere:
  - `motion.slint`: motion tokens (`M3Motion`) and the `SmoothAxis` / `SmoothLevel`
    helpers that glide sticks, triggers and bars between input samples;
  - `stadia_pad.slint`, `pad_glyph.slint`, `assets/`: the controller drawing used by
    both input testers (theme-free, platform differences are properties).

The Material components themselves (`m3_*.slint`) stay per app on purpose: the
touch layout uses larger targets and Material You colours, the desktop layout is
denser. They share the motion tokens through each app's `theme.slint`.
