# Shared code

Used by both the desktop (`desktop/`) and Android (`android/rust/`) apps,
so the two behave the same where it matters.

- `core/` (`stadia-core`, Rust) — the controller configuration protocol
  (frames, opcodes, profiles, tuning validation, settings export/import,
  firmware build stamp), the tuning math used for live previews
  (`shaping.rs`: deadzones, curves, trigger windows — the same algorithm
  the firmware applies), and the runtime localization layer. Each app
  registers its own English/Russian gettext catalog.
- `ui/` (Slint) — pieces that look and behave the same everywhere:
  - `stadia_pad.slint`, `pad_glyph.slint`, `pad_guide.slint`, `assets/` —
    the controller drawing and button guide used by both input testers
  - `motion.slint` — motion tokens and helpers that glide sticks,
    triggers and bars between input samples
  - `m3_icon.slint` — theme-colored
    [Material Symbols Rounded](ui/assets/material-symbols/README.md)

The remaining Material components stay per app: touch layouts use larger
targets and Material You colors, the desktop layout is denser.
