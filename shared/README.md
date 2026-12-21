# Shared code

Used by both the desktop (`desktop/`) and Android (`android/rust/`) apps,
so the two behave the same where it matters.

- `core/` (`stadia-core`, Rust) — talking to the controller (profiles,
  tuning, settings export/import) and the tuning math used for live
  previews, the same algorithm the firmware applies
- `ui/` (Slint) — pieces that look and behave the same everywhere:
  - `stadia_pad.slint`, `pad_glyph.slint`, `pad_guide.slint`, `assets/` —
    the controller drawing and button guide used by both input testers
  - `motion.slint` — smooth animation of sticks, triggers and bars
  - `m3_icon.slint` — theme-colored
    [Material Symbols Rounded](ui/assets/material-symbols/README.md) icons

The remaining Material components stay per app: touch layouts use larger
targets and Material You colors, the desktop layout is denser.
