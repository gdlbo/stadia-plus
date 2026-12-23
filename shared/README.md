# Shared code

Used by both the desktop (`desktop/`) and Android (`android/rust/`) apps,
so the two behave the same where it matters.

- `core/` (`stadia-core`) — talking to the controller (profiles,
  tuning, macros, settings export/import), the tuning math used for
  live previews, the same algorithm the firmware applies, interface
  translations (English, Russian, Simplified Chinese), and the
  FIELD_RETURN unlock checks (`fuse_checks`: lock-state parsing,
  `91`–`94` serial guard, preflight/post-check verdicts — checks only;
  checking works on desktop, Android and web, while burning the fuse
  is a desktop-only step that no Stadia+ app performs itself yet)
- `ui/` (Slint) — pieces that look and behave the same everywhere:
  - `stadia_pad.slint`, `pad_glyph.slint`, `pad_guide.slint`, `assets/` —
    the controller drawing and button guide used by both input testers
  - `motion.slint` — smooth animation of sticks, triggers and bars
  - `m3_icon.slint` — icons
