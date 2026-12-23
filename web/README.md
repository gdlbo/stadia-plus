# Stadia+ Web (WebHID)

Static site, pure JS, no build step. Flash firmware, switch profiles and
tune the controller from Chromium over USB

Run locally: `python3 -m http.server` in this folder, open
`http://127.0.0.1:8000` in Chrome/Edge (localhost counts as a secure
context). Tests: `node tests/run.mjs`.

## Files

- `index.html`, `styles.css` — Material 3 Expressive app shell (same
  tokens as desktop/Android): light landing header (Features / Apps /
  Input test) that switches to a working header with status pill, primary
  tabs (Overview / Firmware / Tuning / Profiles / Test) and a log drawer
  once a tab is open. Phones/tablets get a hard block screen pointing at
  the Stadia+ app (checked via `userAgentData.mobile` + UA, before the
  unsupported-browser screen; a narrow desktop window is not blocked).
  Dark/light theme follows the system on first visit, the toggle is
  remembered. One-click EN/RU toggle, remembered too. Wake Lock runs
  silently during flashing and is not shown in the UI.
- `app.js` — UI logic: support check, connect, overview + bootloader-status check,
  flash dropzones and 4-step process, tuning with live preview and
  floating save bar, segmented profile list, input test with the
  controller SVG, log drawer. Protocol/flashing logic is unchanged.
- `protocol.js` — port of `shared/core/src/protocol.rs` plus the image
  checks from `desktop/src/tools_data.rs` (size, BuildInfo, partition,
  SHA-256, official/catalog hashes, build stamp).
- `flasher.js` — port of `desktop/src/flasher.rs`: SDP boot ROM →
  flashloader → NOR erase/write over WebHID reports.
- `assets/logo.svg` — Stadia+ S+ logo, also the favicon and header mark.
- `assets/controller-clean.svg` — Clearly White controller without the
  LT/RT indicator strips (landing, overview, unsupported screen); the
  input test keeps the strips inline.
- `tests/run.mjs` — Node tests mirroring `desktop/tests/unit/flasher.rs`
  (fake flashloader, both flash chips, SDP load) plus protocol vectors.
- Deployment: GitHub Pages via `.github/workflows/pages.yml`
  (path-filtered to `web/**`, Pages source "GitHub Actions"). The
  workflow file is added separately from this folder

## How flashing works here

Each mode change is a new USB device, and `requestDevice` needs a user
click, so the wizard has one button per stage:

1. Reboot to update mode (`OP_SDP` over the vendor HID interface), or
   start already in update mode.
2. Pick the SDP device `1fc9:0135`. The product name decides
   locked/unlocked (`FR Blank` = unlocked, `SP/SE Blank` =
   locked, anything else = undetermined); the result is shown in the
   controller card and in the flash panel. Locked/undetermined + custom
   image is refused before anything is written, with links to the
   Stadia+ desktop app (Windows/Linux, where the bootloader unlock
   is done) and the unlock guide. The same check is available standalone on the connect
   step, without picking firmware files. Then the flashloader is uploaded.
3. Pick the flashloader `15a2:0073`; erase/write/reset run automatically
   with progress, Wake Lock and a close-tab warning.

The flashloader and FCB binaries are **not bundled** (third-party blobs
from `firmware/tools/stadiatool/data/`); the user picks all three files
in the advanced section

## Limits

- Chromium on a PC only; Firefox, Safari and Android have no WebHID.
  The page detects this (`navigator.hid`, secure context) and shows a
  capability checklist instead of the app.
- HTTPS required (GitHub Pages or localhost).
- Bootloader unlock is impossible in a browser; the site detects
  locked/unlocked in flashing mode and sends locked controllers to the
  Stadia+ desktop app (Windows/Linux) for the unlock — unlocking is
  desktop-only, Android and web only check the status. Locked controllers only take
  the official Google-signed stock image here.
- USB only: no Bluetooth settings, no Android-app features.
- Linux needs the udev rule for hidraw (`70-stadia-controller.rules`
  from desktop packaging).
- Input test uses the Gamepad API, not raw HID reports.

## Not verified on hardware

Everything protocol-side is unit-tested against fakes mirroring the Rust
tests, but no real controller has been through this page yet. First
hardware checks, in order: INFO/profile read, tuning load/apply, SDP
entry, flashloader upload, full flash on an unlocked controller —
on Windows and Linux Chrome. Watch especially: feature-report reply
shape (report id included or not), SDP output report sizes (17/1025
bytes), and whether Chrome exposes the SDP/flashloader collections.
