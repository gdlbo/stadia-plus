# Stadia+ Web (WebHID)

Static site, no build step. Flash firmware, switch profiles, tune the
controller and edit macros from Chromium over USB. Interface in
English, Russian and Simplified Chinese. Installing firmware is at
your own risk — see [Installing firmware](../docs/install-firmware.md)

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
  remembered. Language cycles EN/RU/ZH and is remembered too. Wake Lock
  runs silently during flashing and is not shown in the UI.
- `app.js` — UI logic: support check, connect, overview + bootloader-status check,
  flash dropzones and 4-step process, tuning with live preview and
  floating save bar (per-stick deadzones and curves, triggers, remap,
  turbo, LED, rumble, idle, calibration, settings code export/import),
  macro editor, audio-vibration toggle, segmented profile list, input
  test with the controller SVG, log drawer. Macros and audio vibration
  are new and not yet verified on hardware. The D-pad SOCD card and the
  tournament-lock toggle are capability-gated: current firmware does
  not report those capabilities, so they stay hidden and do nothing
  today
- `protocol.js` — port of `shared/core/src/protocol.rs` plus the image
  checks from `desktop/src/tools_data.rs` (size, BuildInfo, partition,
  SHA-256, official/catalog hashes, build stamp). It also defines the
  tuning schema v2 record (exponent curves, SOCD, LED pattern) ahead of
  the firmware: current firmware reports the 36-key record and does
  not set the v2 capability bit, so v2-only controls stay hidden
- `flasher.js` — port of `desktop/src/flasher.rs`: SDP boot ROM →
  flashloader → NOR erase/write over WebHID reports.
- `assets/logo.svg` — logo v4 without the outline
- `assets/controller-clean.svg` — Clearly White controller without the
  LT/RT indicator strips (landing, overview, unsupported screen); the
  input test keeps the strips inline.
- `tests/run.mjs` — Node tests mirroring `desktop/tests/unit/flasher.rs`
  (fake flashloader, both flash chips, SDP load) plus protocol vectors.
- Deployment: GitHub Pages via `.github/workflows/pages.yml`
  (path-filtered to `web/**`, Pages source "GitHub Actions")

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

- Chromium on a PC only; Firefox, Safari and Android have no WebHID
  The page detects this (`navigator.hid`, secure context) and shows a
  capability checklist instead of the app.
- HTTPS required (GitHub Pages or localhost)
- Bootloader unlock is impossible in a browser; the site detects
  locked/unlocked in flashing mode and sends locked controllers to a
  Windows or Linux computer for the unlock — unlocking is a
  desktop-only step done by a third-party tool, no Stadia+ app burns
  the fuse itself yet, and Android and web only check the status.
  Locked controllers only take the official Google-signed stock image
  here.
- USB only: no Bluetooth settings, no Android-app features
- Linux needs the udev rule for hidraw (`70-stadia-controller.rules`
  from desktop packaging).
- Input test uses the Gamepad API, not raw HID reports

## Not verified on hardware

Everything protocol-side is unit-tested against fakes mirroring the Rust
tests, but the page as a whole, the macro editor and the audio
vibration toggle have not been verified on hardware yet. First
hardware checks, in order: INFO/profile read, tuning load/apply, macro
save and playback, SDP entry, flashloader upload, full flash on an
unlocked controller — on Windows and Linux Chrome. Watch especially:
feature-report reply shape (report id included or not), SDP output
report sizes (17/1025 bytes), and whether Chrome exposes the
SDP/flashloader collections.
