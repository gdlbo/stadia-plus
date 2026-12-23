import {
  OP,
  CAP,
  KEY,
  OPTION,
  DEFAULT_RECORD,
  PROFILES,
  CONFIG_FILTERS,
  SDP_ID,
  FLASHLOADER_ID,
  REPORT_ID,
  requestFrame,
  parseResponse,
  responseMatches,
  parseInfo,
  parseBuild,
  parseBuildStamp,
  parseTelemetry,
  parseRecord,
  recordWrite,
  recordValid,
  exportRecord,
  importRecord,
  parseOptions,
  statusName,
  validateImage,
  HOST_LOG_CLEAR,
  HOST_LOG_TRANSPORTS,
  HOST_LOG_PROFILES,
  HOST_LOG_RESULTS,
  parseHostLogPage,
  formatHostLog,
  formatHostLogBytes,
  MIN_FLASH_BATTERY_PERCENT,
  flashBatteryCheck,
  MACRO_SLOTS,
  MACRO_MAX_STEPS,
  MACRO_SLOT_BYTES,
  MACRO_FORBIDDEN_BITS,
  macroSlotValid,
  encodeMacroSlot,
  decodeMacroSlot,
  macroWritePayloads,
} from "./protocol.js?v=20261223e";
import {
  WebHidTransport,
  loadFlashloader,
  Flashloader,
  sdpUnlockState,
  pickHidDevice,
  outputReportSizes,
} from "./flasher.js?v=20261223e";

const $ = (id) => document.getElementById(id);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const APP_URL = "https://github.com/gdlbo/stadia-plus/releases";
const UNLOCK_GUIDE_URL =
  "https://github.com/gdlbo/stadia-plus/blob/main/docs/install-firmware.md";

// ------------------------------------------------------------------ icons
// Material Symbols Outlined 24px (Google, Apache-2.0), official paths from
// google/material-design-icons: symbols/web/<name>/materialsymbolsoutlined/<name>_24px.svg
const ICONS = {
  flash:
    '<path d="m422-232 207-248H469l29-227-185 267h139l-30 208ZM320-80l40-280H160l360-520h80l-40 320h240L400-80h-80Zm151-390Z"/>', // bolt
  tune: '<path d="M440-120v-240h80v80h320v80H520v80h-80Zm-320-80v-80h240v80H120Zm160-160v-80H120v-80h160v-80h80v240h-80Zm160-80v-80h400v80H440Zm160-160v-240h80v80h160v80H680v80h-80Zm-480-80v-80h400v80H120Z"/>',
  layers:
    '<path d="M480-118 120-398l66-50 294 228 294-228 66 50-360 280Zm0-202L120-600l360-280 360 280-360 280Zm0-280Zm0 178 230-178-230-178-230 178 230 178Z"/>',
  gamepad:
    '<path d="M182-200q-51 0-79-35.5T82-322l42-300q9-60 53.5-99T282-760h396q60 0 104.5 39t53.5 99l42 300q7 51-21 86.5T778-200q-21 0-39-7.5T706-230l-90-90H344l-90 90q-15 15-33 22.5t-39 7.5Zm16-86 114-114h336l114 114q2 2 16 6 11 0 17.5-6.5T800-304l-44-308q-4-29-26-48.5T678-680H282q-30 0-52 19.5T204-612l-44 308q-2 11 4.5 17.5T182-280q2 0 16-6Zm482-154q17 0 28.5-11.5T720-480q0-17-11.5-28.5T680-520q-17 0-28.5 11.5T640-480q0 17 11.5 28.5T680-440Zm-80-120q17 0 28.5-11.5T640-600q0-17-11.5-28.5T600-640q-17 0-28.5 11.5T560-600q0 17 11.5 28.5T600-560ZM310-440h60v-70h70v-60h-70v-70h-60v70h-70v60h70v70Zm170-40Z"/>', // sports_esports
  info: '<path d="M440-280h80v-240h-80v240Zm40-320q17 0 28.5-11.5T520-640q0-17-11.5-28.5T480-680q-17 0-28.5 11.5T440-640q0 17 11.5 28.5T480-600Zm0 520q-83 0-156-31.5T197-197q-54-54-85.5-127T80-480q0-83 31.5-156T197-763q54-54 127-85.5T480-880q83 0 156 31.5T763-763q54 54 85.5 127T880-480q0 83-31.5 156T763-197q-54 54-127 85.5T480-80Zm0-80q134 0 227-93t93-227q0-134-93-227t-227-93q-134 0-227 93t-93 227q0 134 93 227t227 93Zm0-320Z"/>',
  warning:
    '<path d="m40-120 440-760 440 760H40Zm138-80h604L480-720 178-200Zm302-40q17 0 28.5-11.5T520-280q0-17-11.5-28.5T480-320q-17 0-28.5 11.5T440-280q0 17 11.5 28.5T480-240Zm-40-120h80v-200h-80v200Zm40-100Z"/>',
  upload:
    '<path d="M440-320v-326L336-542l-56-58 200-200 200 200-56 58-104-104v326h-80ZM240-160q-33 0-56.5-23.5T160-240v-120h80v120h480v-120h80v120q0 33-23.5 56.5T720-160H240Z"/>',
  chevron: '<path d="M504-480 320-664l56-56 240 240-240 240-56-56 184-184Z"/>', // chevron_right
  "chevron-down":
    '<path d="M480-344 240-584l56-56 184 184 184-184 56 56-240 240Z"/>', // keyboard_arrow_down
  check: '<path d="M382-240 154-468l57-57 171 171 367-367 57 57-424 424Z"/>',
  x: '<path d="m256-200-56-56 224-224-224-224 56-56 224 224 224-224 56 56-224 224 224 224-56 56-224-224-224 224Z"/>', // close
  sun: '<path d="M480-360q50 0 85-35t35-85q0-50-35-85t-85-35q-50 0-85 35t-35 85q0 50 35 85t85 35Zm0 80q-83 0-141.5-58.5T280-480q0-83 58.5-141.5T480-680q83 0 141.5 58.5T680-480q0 83-58.5 141.5T480-280ZM200-440H40v-80h160v80Zm720 0H760v-80h160v80ZM440-760v-160h80v160h-80Zm0 720v-160h80v160h-80ZM256-650l-101-97 57-59 96 100-52 56Zm492 496-97-101 53-55 101 97-57 59Zm-98-550 97-101 59 57-100 96-56-52ZM154-212l101-97 55 53-97 101-59-57Zm326-268Z"/>', // light_mode
  moon: '<path d="M480-120q-150 0-255-105T120-480q0-150 105-255t255-105q14 0 27.5 1t26.5 3q-41 29-65.5 75.5T444-660q0 90 63 153t153 63q55 0 101-24.5t75-65.5q2 13 3 26.5t1 27.5q0 150-105 255T480-120Zm0-80q88 0 158-48.5T740-375q-20 5-40 8t-40 3q-123 0-209.5-86.5T364-660q0-20 3-40t8-40q-78 32-126.5 102T200-480q0 116 82 198t198 82Zm-10-270Z"/>', // dark_mode
  file: '<path d="M320-240h320v-80H320v80Zm0-160h320v-80H320v80ZM240-80q-33 0-56.5-23.5T160-160v-640q0-33 23.5-56.5T240-880h320l240 240v480q0 33-23.5 56.5T720-80H240Zm280-520v-200H240v640h480v-440H520ZM240-800v200-200 640-640Z"/>', // description
  copy: '<path d="M360-240q-33 0-56.5-23.5T280-320v-480q0-33 23.5-56.5T360-880h360q33 0 56.5 23.5T800-800v480q0 33-23.5 56.5T720-240H360Zm0-80h360v-480H360v480ZM200-80q-33 0-56.5-23.5T120-160v-560h80v560h440v80H200Zm160-240v-480 480Z"/>', // content_copy
  terminal:
    '<path d="M160-160q-33 0-56.5-23.5T80-240v-480q0-33 23.5-56.5T160-800h640q33 0 56.5 23.5T880-720v480q0 33-23.5 56.5T800-160H160Zm0-80h640v-400H160v400Zm140-40-56-56 103-104-104-104 57-56 160 160-160 160Zm180 0v-80h240v80H480Z"/>',
  bluetooth:
    '<path d="M440-80v-304L256-200l-56-56 224-224-224-224 56-56 184 184v-304h40l228 228-172 172 172 172L480-80h-40Zm80-496 76-76-76-74v150Zm0 342 76-74-76-76v150Z"/>',
  offline:
    '<path d="M790-56 414-434q-47 11-87.5 33T254-346l-84-86q32-32 69-56t79-42l-90-90q-41 21-76.5 46.5T84-516L0-602q32-32 66.5-57.5T140-708l-84-84 56-56 736 736-58 56Zm-310-64q-42 0-71-29.5T380-220q0-42 29-71t71-29q42 0 71 29t29 71q0 41-29 70.5T480-120Zm236-238-29-29-29-29-144-144q81 8 151.5 41T790-432l-74 74Zm160-158q-77-77-178.5-120.5T480-680q-21 0-40.5 1.5T400-674L298-776q44-12 89.5-18t92.5-6q142 0 265 53t215 145l-84 86Z"/>', // wifi_off
  unlock:
    '<path d="M240-640h360v-80q0-50-35-85t-85-35q-50 0-85 35t-35 85h-80q0-83 58.5-141.5T480-920q83 0 141.5 58.5T680-720v80h40q33 0 56.5 23.5T800-560v400q0 33-23.5 56.5T720-80H240q-33 0-56.5-23.5T160-160v-400q0-33 23.5-56.5T240-640Zm0 480h480v-400H240v400Zm240-120q33 0 56.5-23.5T560-360q0-33-23.5-56.5T480-440q-33 0-56.5 23.5T400-360q0 33 23.5 56.5T480-280ZM240-160v-400 400Z"/>', // lock_open
  devices:
    '<path d="M80-160v-120h80v-440q0-33 23.5-56.5T240-800h600v80H240v440h240v120H80Zm520 0q-17 0-28.5-11.5T560-200v-400q0-17 11.5-28.5T600-640h240q17 0 28.5 11.5T880-600v400q0 17-11.5 28.5T840-160H600Zm40-120h160v-280H640v280Zm0 0h160-160Z"/>',
  "arrow-outward":
    '<path d="m256-240-56-56 384-384H240v-80h480v480h-80v-344L256-240Z"/>', // arrow_outward
};
const icon = (name) =>
  `<svg viewBox="0 -960 960 960" aria-hidden="true">${ICONS[name] || ""}</svg>`;
document.querySelectorAll("[data-icon]").forEach((el) => {
  el.innerHTML = icon(el.dataset.icon);
});

// ------------------------------------------------------------------ i18n
const STRINGS = {
  en: {
    tabOverview: "Overview",
    tabFlash: "Firmware",
    tabTuning: "Tuning",
    tabProfiles: "Profiles",
    tabTest: "Test",
    navFeatures: "Features",
    navApps: "Apps",
    navTest: "Input test",
    logLabel: "Event log",
    mobileTitle: "Use the Stadia+ app",
    mobileBody:
      "The web version works only in browsers on a PC. To manage the controller from your phone, install the Stadia+ app — it works over Bluetooth and USB",
    mobileBodyIos:
      "The web version works only in browsers on a PC. The Stadia+ app is available for Android, Windows and Linux",
    mobileCta: "Download the app",
    logTitle: "Event log",
    logCopy: "Copy",
    logClear: "Clear",
    logCopied: "Log copied",
    notConnected: "Not connected",
    inputOnly: "Input only",
    sdpMode: "Flashing mode (SDP)",
    connectedUsb: "Connected · USB HID",
    unsupportedTitle: "Open this page in Chrome, Edge, Opera or Brave",
    unsupportedBody:
      "This browser cannot talk to the controller over USB. Open the page in a desktop Chromium browser — Chrome, Edge, Opera or Brave — and connect the controller with a cable",
    openInputTest: "Open input test",
    unsupportedApps:
      "Bluetooth settings are available in the Stadia+ apps; bootloader unlocking is done only from the desktop app (Windows and Linux)",
    heroTitle: "Stadia+ for Google Stadia Controller",
    heroBody:
      "Switch emulation modes, tune the sticks and triggers, and update the firmware right in the browser over USB",
    connectBtn: "Connect controller",
    connectSdpBtn: "Already in flashing mode",
    featuresTitle: "Features",
    featureModesTitle: "Emulation modes",
    featureModesBody:
      "Xbox, DualSense and Stadia profiles for Windows, Linux, Steam and Android, plus Switch Pro mode for Nintendo Switch (including OLED)",
    featureTuningTitle: "Controller tuning",
    featureTuningBody:
      "Dead zones, stick response curves, trigger range, rumble strength, auto-repeat and LED brightness",
    featureFlashTitle: "Firmware updates",
    featureFlashBody:
      "Install and update Stadia+ firmware right from this page, without third-party tools",
    featureTestTitle: "Input test",
    featureTestBody:
      "Check the sticks, triggers and every button in real time — works without a WebHID connection",
    appsTitle: "Apps for Android, Windows and Linux",
    appsSubtitle:
      "For standalone use without a browser and for Bluetooth setup",
    appReason1Title: "Bluetooth control",
    appReason1Body:
      "Change profiles, dead zones and rumble without a cable, from your phone or PC",
    appReason2Title: "Works without a browser",
    appReason2Body:
      "Does not depend on Chromium or the internet — runs locally like a regular app",
    appReason3Title: "Controller unlocking",
    appReason3Body:
      "If the gamepad still runs stock Google firmware, the desktop app (Windows and Linux) unlocks it for Stadia+; Android and web only check the status",
    appReason4Title: "One controller for every device",
    appReason4Body:
      "Set it up for your PC, Steam Deck, Nintendo Switch and phone",
    downloadGithub: "Download on GitHub",
    ccProfile: "Profile",
    ccFirmware: "Firmware",
    ccBattery: "Battery",
    ccConnection: "Connection",
    ccPower: "Power",
    ccSettings: "Settings",
    ccCalibration: "Calibration",
    ccSettingsSaved: "Saved on controller",
    ccSettingsDefault: "Defaults",
    ccCalibDone: "Calibrated",
    ccCalibRange: "Range calibrated",
    ccCalibNone: "Not calibrated",
    ccPowerUsb: "USB power",
    ccPowerBattery: "On battery",
    reconnect: "Reconnect",
    disconnect: "Disconnect",
    charging: "charging",
    unlockCheckTitle: "Bootloader status",
    unlockCheckBody:
      "This tells you whether Stadia+ can be installed on the controller, or whether it first needs unlocking from the desktop app (Windows or Linux). The check takes a moment and reboots the controller",
    moreDetails: "Details",
    unlockCheckDetails:
      "The status is read in flashing mode: an unlocked controller reports as FR Blank and accepts Stadia+; a locked one reports as SP/SE Blank and only accepts the official Google firmware",
    unlockCheckNote:
      "The check reboots the controller into flashing mode; leaving it requires removing power completely — replugging USB alone does not exit it",
    unlockCheckReboot: "Reboot to flashing mode and check",
    unlockCheckPick: "Pick flashing-mode device and check",
    unlockCheckingPick:
      "The controller rebooted. Now pick the flashing-mode device (1fc9:0135) to read its status",
    unlockResultUnlocked: "Unlocked — Stadia+ can be installed here",
    unlockResultLocked:
      "Locked — unlock the controller first from the Stadia+ desktop app (Windows or Linux), then come back here",
    unlockResultUnknown:
      "Could not determine the bootloader status from the device name. Check it in the Stadia+ desktop app (Windows or Linux)",
    unlockApp: "Stadia+ app",
    unlockGuide: "Unlock guide",
    unlockDetected: "Detected in flashing mode as",
    flashWarn:
      "Charge the controller to at least 10% before flashing. Do not unplug the cable or close this tab until writing finishes. A locked controller only accepts the official Google firmware — for Stadia+, unlock it first from the desktop app (Windows or Linux)",
    flashPrep: "1. Prepare files",
    flashProcess: "2. Flashing process",
    flashImage: "Firmware image (.bin)",
    dropImageTitle: "Drop a .bin file here",
    dropImageBody:
      "or click to choose — the image is validated before anything is written",
    flashAdvanced: "Flashloader files (required, 3)",
    dropFlashloaderTitle: "Drop all 3 flashloader files here",
    dropFlashloaderBody: "or click to choose — files are recognised by name",
    flashloaderHintTitle: "Where do I get these files?",
    flashAdvancedBody:
      "They live in firmware/tools/stadiatool/data/ in the stadia-plus repository. The browser does not keep them between reloads, so keep them nearby",
    fileMissing: "Not chosen",
    replace: "Replace file",
    flashloaderReady: "Flashloader files ready (3/3)",
    editFiles: "Change",
    bytesUnit: "B",
    copySha: "Copy SHA-256",
    shaCopied: "SHA-256 copied",
    customImage: "Custom image, not in the catalog",
    slot: "Slot",
    imageFile: "File",
    imageSize: "Size",
    imageBuild: "Build",
    imageBuilt: "Built",
    flashRisk: "I understand this is experimental and I flash at my own risk",
    missingImage: "firmware image",
    missingFlashloader: "flashloader files",
    missingRisk: "risk confirmation",
    missingBattery:
      "battery at least {min}% (now {now}%) — charge the controller first",
    flashMissingPrefix: "Still needed:",
    flashReady: "Everything is ready — start with step 1 or 2",
    stageUpdate: "Enter flashing mode",
    stageUpdateBody: "The controller reboots and reappears as a new USB device",
    stageUpdateBtn: "Reboot",
    stageSdp: "Load the flashloader",
    stageSdpBody:
      "Pick the flashing-mode device (1fc9:0135) in the browser chooser",
    stageSdpBtn: "Pick device",
    stageFlashloader: "Write the firmware",
    stageFlashloaderBody:
      "Pick the flashloader (15a2:0073), then erase and write run automatically",
    stageFlashloaderBtn: "Pick and flash",
    stageWrite: "Erase, write and restart",
    phaseErasing: "Erasing",
    phaseWriting: "Writing",
    phaseDetecting: "Detecting hardware",
    phaseBootloader: "Writing bootloader region",
    phaseRestarting: "Restarting",
    flashDone:
      "Done. The controller restarted — reconnect it from the overview",
    flashLoadingLoader: "Loading the flashloader…",
    flashLoaderRunning: "Flashloader is running. Now pick it in the chooser",
    tuningProfile: "Profile",
    tuningLoad: "Load settings from the controller",
    tuningLoadShort: "Load",
    tuningDefaults: "Defaults",
    tuningCode: "Profile code",
    tuningDirty: "Edited",
    tuningCodeHint:
      "The code carries every setting of this profile — paste it here or in the app to copy the setup",
    tuningCodeExport: "Code for the current settings",
    tuningCodeImport: "Apply a code from elsewhere",
    tuningCopy: "Copy",
    close: "Close",
    subSticks: "Sticks",
    subTriggers: "Triggers",
    subButtons: "Buttons and auto-repeat",
    subPower: "Power and system",
    subMacros: "Macros",
    cardSticks: "Dead zones and curves",
    cardStickOptions: "Stick options",
    cardTriggers: "Travel and actuation (LT / RT)",
    cardResponse: "Rumble and LED",
    cardPowerOptions: "Power and options",
    cardTurbo: "Auto-repeat",
    cardRemap: "Button remap",
    remapChanged: "Changed",
    remapReset: "Reset remap",
    groupFace: "Face buttons",
    groupDpad: "D-pad",
    groupBumpers: "Bumpers and sticks",
    groupSystem: "System",
    turboHint:
      "Hold a button and it presses itself over and over — handy for games that ask for rapid tapping. Pick the buttons below and how many presses per second",
    trigRangeHint:
      "The active part of the trigger travel: below the start nothing happens, past the end the trigger is fully pressed",
    trigDigitalHint:
      "Threshold for modes with digital triggers, such as Switch Pro",
    triggerLiveNote: "Press LT or RT to see the live travel marker",
    calibrationTitle: "Stick calibration",
    calibCenterTitle: "1 · Center — fix drift",
    calibCenterHint:
      "If a stick pulls on its own: let go of both sticks, press the button and do not touch them",
    calibRangeTitle: "2 · Range — reach the edges",
    calibRangeHint:
      "If a stick does not reach 100%: press Start, roll both sticks around their edges, then press Done",
    rangeHint:
      "Roll both sticks around their edges a few times, then press Done",
    calibResetHint: "Back to the factory center and range",
    calibReset: "Reset calibration",
    calibAutoHint: "Calibration saves itself — no extra save needed",
    calibManualHint:
      "Press Save to flash below to keep the result",
    calibResetDone: "Calibration reset and saved",
    calibResetManual: "Calibration reset — press Save to flash below",
    calibResetRangeOnly:
      "Range reset only. Update the firmware for a full reset",
    calibCenterRunning: "Calibrating center — do not touch the sticks",
    calibCenterDone: "Center calibrated and saved",
    calibCenterManual: "Center calibrated — press Save to flash below",
    calibRangeDone: "Range calibrated and saved",
    calibRangeManual: "Range calibrated — press Save to flash below",
    calibSaved: "Saved — calibration will survive a restart",
    calibFailed: "Calibration failed — see the log",
    saveFailed: "Save failed — see the log",
    ledOff: "Off",
    rumbleCheck: "Check",
    optBatteryHint: "Signal when the battery runs low",
    optDebugHint: "Detailed technical messages in the log",
    dzLeft: "Left deadzone",
    dzRight: "Right deadzone",
    dzOuter: "Outer deadzone",
    dzAnti: "Anti-deadzone",
    dzShape: "Deadzone shape",
    shapeRadial: "Radial",
    shapeAxial: "Axial",
    curveLeft: "Left curve",
    curveRight: "Right curve",
    curveLinear: "Linear",
    curveSoft: "Soft",
    curveAggressive: "Aggressive",
    trigLow: "Travel start (low)",
    trigHigh: "Travel end (high)",
    trigDigital: "Digital actuation point",
    led: "LED brightness",
    rumble: "Rumble strength",
    idle: "Sleep when not connected",
    idleLinked: "Sleep while connected",
    idleUnit: "min",
    turboRate: "Auto-repeat speed",
    turboButtons: "Buttons with auto-repeat",
    invertLX: "Invert X",
    invertLY: "Invert Y",
    invertRX: "Invert X",
    invertRY: "Invert Y",
    swapSticks: "Swap sticks",
    leftStickShort: "Left stick",
    rightStickShort: "Right stick",
    previewSticks: "Stick preview",
    previewCurve: "Response curve",
    previewTrigger: "Trigger preview",
    trigLegendRange: "Active travel",
    trigLegendDigital: "Digital point",
    tuningImport: "Apply code",
    calibrate: "Calibrate center",
    rangeStart: "Start",
    rangeFinish: "Done",
    rangeCancel: "Cancel",
    optBattery: "Low-battery alert",
    optDebug: "Debug console",
    optAudio: "Audio vibration",
    optAudioHint:
      "USB headphone audio drives the motors while the game sends no vibration of its own. Not in DualSense mode",
    cardSocd: "D-pad SOCD",
    socdHint:
      "What happens when opposite D-pad directions are held together, as fighting games expect",
    socdOff: "Off",
    socdNeutral: "Neutral",
    socdLast: "Last input",
    socdUp: "Up priority",
    socdMode0: "Both directions are sent as pressed",
    socdMode1: "Opposite directions cancel each other",
    socdMode2:
      "The direction pressed last wins; releasing it brings back the other",
    socdMode3: "Up wins over Down; Left and Right cancel each other",
    optLock: "Tournament lock",
    optLockHint:
      "Locks profile switching, tuning and auto-repeat. Unlock with Capture + Options + Menu held 2 s on the controller",
    optLockOnHint:
      "Profile, tuning and auto-repeat are locked. Hold Capture + Options + Menu on the controller for 2 s to unlock",
    macroHint:
      "A macro plays its steps when the trigger buttons are pressed together. Any other button, stick or trigger cancels it. Press Save macro to write it to the controller",
    macroEnabled: "Macro enabled",
    macroTrigger: "Trigger buttons",
    macroForbidden:
      "Stadia and Assistant cannot be part of a macro: their chords belong to controller gestures",
    macroSteps: "Steps",
    macroNoSteps: "No steps yet. Pick buttons below and add the first step",
    macroNewStep: "New step buttons",
    macroAddStep: "Add step",
    macroClearSteps: "Clear steps",
    macroSave: "Save macro",
    macroRemove: "Remove",
    macroWait: "Wait",
    macroDuration: "Step duration",
    macroSaved: "Macro saved",
    macroInvalid: "This macro cannot be saved: check the trigger and steps",
    macroNeedFirmware:
      "Macros are not available on this controller yet. Update the firmware from the Firmware tab",
    macroLoadFailed: "Could not read macros from the controller",
    unsavedChanges: "Unsaved changes",
    revert: "Revert",
    tuningApply: "Apply",
    tuningSave: "Save to flash",
    savedToast: "Saved to flash",
    appliedToast: "Tuning applied",
    connectedToast: "Controller connected",
    profilesBody:
      "Switching a profile re-enumerates the controller over USB — reconnect it in the browser afterwards. Each profile has its own Bluetooth pairing and tuning",
    profileActive: "Active",
    profilePick: "Select",
    profileDetails: [
      "Switch Pro layout · Classic Bluetooth · No USB audio",
      "Xbox BLE identity · XUSB input · Settings over BLE",
      "Stadia Classic HID · Settings over USB · USB audio",
      "Stadia BLE HID · Settings over BLE · USB audio",
      "DualSense-compatible input · Classic Bluetooth · USB audio",
    ],
    resetTitle: "Reset controller settings",
    resetBody:
      "Profiles, tuning and calibration return to defaults. Firmware and pairing are not touched",
    factoryReset: "Reset settings",
    resetConfirmTitle: "Reset all settings?",
    resetConfirmBody:
      "Profiles, tuning and calibration will return to defaults",
    cancel: "Cancel",
    resetConfirm: "Reset",
    testHint: "Press any button on the controller so the browser can see it",
    digitalButtons: "Digital buttons",
    leftStick: "Left stick",
    rightStick: "Right stick",
    testStateTitle: "State",
    testNoPresses: "No buttons pressed",
    diagRumbleTitle: "Rumble test",
    diagRumbleHint: "Rumble motors via the browser or WebHID",
    diagWeak: "Weak",
    diagStrong: "Strong",
    diagStop: "Stop",
    diagRumbleUnavailable: "Rumble is not exposed by this browser or profile",
    diagRumbleViaGamepad: "Sent through the Gamepad API",
    diagRumbleViaWebHid: "Sent through WebHID",
    diagRumbleStopped: "Stopped",
    diagDriftTitle: "Stick drift",
    diagDriftHint: "Do not touch the sticks for 3 seconds",
    diagDriftRepeat: "Measure again",
    diagDriftStart: "Measure drift",
    diagDriftMeasuring: "Measuring… do not touch the sticks",
    diagDriftNeedPad: "Connect a controller first",
    diagDriftOk: "OK",
    diagDriftWarn: "noticeable offset",
    diagDriftBad: "likely drift",
    diagResetShort: "Reset",
    diagHostLogTitle: "Host packets",
    diagHostLogRead: "Host packet log",
    diagHostLogHint:
      "Packets sent by the host to the controller, oldest first — read them after trying rumble in Steam",
    diagHostLogNeedUsb: "Connect the controller over USB first",
    diagHostLogNeedFirmware:
      "Host packet logging is not available on this controller yet",
    diagHostLogReading: "Reading…",
    diagHostLogEmpty: "Host packet log is empty",
    diagHostLogCleared: "Host packet log cleared",
    diagInfoTitle: "Diagnostics",
    diagCopy: "Copy report",
    diagDownload: "Download JSON",
    diagCopied: "Report copied",
    diagBattery: "Battery",
    diagProfile: "Profile",
    diagFirmware: "Firmware",
    diagMapping: "Mapping",
    diagAxesButtons: "Inputs",
    diagActuator: "Rumble",
    diagUpdateRate: "Browser update rate",
    diagReportInterval: "Report interval",
    diagDataAge: "Data age",
    diagLatencyEstimate: "Latency estimate",
    diagMs: "ms",
    diagMedian: "median",
    diagMeasuring: "Measuring… move a stick",
    diagLatencyHint:
      "Move a stick while measuring. The browser only sees updates at display refresh, so USB 1000 Hz will not show as 1000 Hz here; the estimate is half the interval plus data age, and the physical button press itself is not visible to the browser",
    diagMaxTravel: "Max travel",
    diagUnavailable: "—",
    diagHz: "Hz",
    diagAxesWord: "axes",
    diagButtonsWord: "buttons",
    diagMappingStandard: "Standard",
    diagMotors: "2 motors (dual-rumble)",
    diagNoMotors: "None",
    diagUsbNote:
      "Battery, profile and firmware are available after connecting over USB",
    footerDisclaimer:
      "Open experimental project, not affiliated with Google, Nintendo, Microsoft or Sony",
    themeLight: "Light theme",
    themeDark: "Dark theme",
    btnNames: [
      "A",
      "B",
      "X",
      "Y",
      "LB",
      "RB",
      "L3",
      "R3",
      "Menu",
      "Options",
      "Stadia",
      "↑",
      "↓",
      "←",
      "→",
      "Capture",
    ],
  },
  ru: {
    tabOverview: "Обзор",
    tabFlash: "Прошивка",
    tabTuning: "Тюнинг",
    tabProfiles: "Профили",
    tabTest: "Тест",
    navFeatures: "Возможности",
    navApps: "Приложения",
    navTest: "Тест ввода",
    logLabel: "Журнал событий",
    mobileTitle: "Используйте приложение Stadia+",
    mobileBody:
      "Веб-версия работает только в браузерах на ПК. Для управления контроллером с телефона установите приложение Stadia+ — оно работает по Bluetooth и USB",
    mobileBodyIos:
      "Веб-версия работает только в браузерах на ПК. Приложение Stadia+ доступно для Android, Windows и Linux",
    mobileCta: "Установить приложение",
    logTitle: "Журнал событий",
    logCopy: "Копировать",
    logClear: "Очистить",
    logCopied: "Лог скопирован",
    notConnected: "Не подключён",
    inputOnly: "Только ввод",
    sdpMode: "Режим прошивки (SDP)",
    connectedUsb: "Подключён · USB HID",
    unsupportedTitle: "Откройте страницу в Chrome, Edge, Opera или Brave",
    unsupportedBody:
      "Этот браузер не умеет общаться с контроллером по USB. Откройте страницу в десктопном Chromium-браузере — Chrome, Edge, Opera или Brave — и подключите контроллер кабелем",
    openInputTest: "Открыть тест ввода",
    unsupportedApps:
      "Настройки по Bluetooth доступны в приложениях Stadia+, а разблокировка загрузчика делается только из десктопного приложения (Windows и Linux)",
    heroTitle: "Stadia+ для Google Stadia Controller",
    heroBody:
      "Переключайте режимы эмуляции, настраивайте стики с триггерами и обновляйте прошивку прямо в браузере по USB",
    connectBtn: "Подключить контроллер",
    connectSdpBtn: "Уже в режиме прошивки",
    featuresTitle: "Возможности",
    featureModesTitle: "Режимы эмуляции",
    featureModesBody:
      "Профили Xbox, DualSense и Stadia для Windows, Linux, Steam и Android, а также режим Switch Pro для Nintendo Switch (включая OLED)",
    featureTuningTitle: "Тюнинг контроллера",
    featureTuningBody:
      "Мёртвые зоны, кривые отклика стиков, рабочий диапазон триггеров, сила вибрации, автоповтор и яркость LED",
    featureFlashTitle: "Обновление прошивки",
    featureFlashBody:
      "Установка и обновление прошивки Stadia+ прямо со страницы без сторонних утилит",
    featureTestTitle: "Тест ввода",
    featureTestBody:
      "Проверка стиков, триггеров и всех кнопок в реальном времени — работает без подключения по WebHID",
    appsTitle: "Приложения для Android, Windows и Linux",
    appsSubtitle: "Для автономной работы без браузера и настройки по Bluetooth",
    appReason1Title: "Управление по Bluetooth",
    appReason1Body:
      "Меняйте профили, мёртвые зоны и вибрацию без кабеля с телефона или ПК",
    appReason2Title: "Работа без браузера",
    appReason2Body:
      "Не зависит от Chromium и интернета — запускается локально как обычное приложение",
    appReason3Title: "Разблокировка контроллера",
    appReason3Body:
      "Если на геймпаде стоит заводская прошивка Google, десктопное приложение (Windows и Linux) разблокирует его для Stadia+; Android и веб только проверяют статус",
    appReason4Title: "Один контроллер для всех устройств",
    appReason4Body:
      "Удобно настраивать под ПК, Steam Deck, Nintendo Switch и телефон",
    downloadGithub: "Скачать на GitHub",
    ccProfile: "Профиль",
    ccFirmware: "Прошивка",
    ccBattery: "Батарея",
    ccConnection: "Подключение",
    ccPower: "Питание",
    ccSettings: "Настройки",
    ccCalibration: "Калибровка",
    ccSettingsSaved: "Сохранены на контроллере",
    ccSettingsDefault: "По умолчанию",
    ccCalibDone: "Откалиброван",
    ccCalibRange: "Диапазон откалиброван",
    ccCalibNone: "Не откалиброван",
    ccPowerUsb: "Питание по USB",
    ccPowerBattery: "От батареи",
    reconnect: "Переподключить",
    disconnect: "Отключить",
    charging: "заряжается",
    unlockCheckTitle: "Статус загрузчика",
    unlockCheckBody:
      "Проверка покажет, можно ли ставить Stadia+ на контроллер, или его сначала нужно разблокировать из десктопного приложения (Windows или Linux). Займёт минуту, контроллер перезагрузится",
    moreDetails: "Подробнее",
    unlockCheckDetails:
      "Статус читается в режиме прошивки: разблокированный контроллер определяется как FR Blank и принимает Stadia+; заблокированный — как SP/SE Blank и принимает только официальную прошивку Google",
    unlockCheckNote:
      "Проверка переводит контроллер в режим прошивки; выход из него возможен только полным отключением питания — простое переподключение USB не выводит",
    unlockCheckReboot: "Перезагрузить в режим прошивки и проверить",
    unlockCheckPick: "Выбрать устройство прошивки и проверить",
    unlockCheckingPick:
      "Контроллер перезагрузился. Теперь выберите устройство режима прошивки (1fc9:0135), чтобы прочитать статус",
    unlockResultUnlocked: "Разблокирован — можно ставить Stadia+ прямо здесь",
    unlockResultLocked:
      "Заблокирован — сначала разблокируйте контроллер из десктопного приложения Stadia+ (Windows или Linux), затем возвращайтесь сюда",
    unlockResultUnknown:
      "Не удалось определить статус загрузчика по имени устройства. Проверьте его в десктопном приложении Stadia+ (Windows или Linux)",
    unlockApp: "Приложение Stadia+",
    unlockGuide: "Гайд по разблокировке",
    unlockDetected: "Определено в режиме прошивки как",
    flashWarn:
      "Перед прошивкой зарядите контроллер минимум до 10%. Не отключайте кабель и не закрывайте вкладку до конца записи. Заблокированный контроллер примет только официальную прошивку Google — для Stadia+ сначала разблокируйте его из десктопного приложения (Windows или Linux)",
    flashPrep: "1. Подготовка файлов",
    flashProcess: "2. Процесс прошивки",
    flashImage: "Образ прошивки (.bin)",
    dropImageTitle: "Перетащите файл .bin сюда",
    dropImageBody: "или нажмите, чтобы выбрать — образ проверяется до записи",
    flashAdvanced: "Файлы flashloader (обязательно, 3 шт.)",
    dropFlashloaderTitle: "Перетащите все 3 файла flashloader сюда",
    dropFlashloaderBody:
      "или нажмите, чтобы выбрать — файлы распознаются по имени",
    flashloaderHintTitle: "Где взять эти файлы?",
    flashAdvancedBody:
      "Они лежат в firmware/tools/stadiatool/data/ в репозитории stadia-plus. Браузер не сохраняет их между перезагрузками, держите их под рукой",
    fileMissing: "Не выбран",
    replace: "Заменить файл",
    flashloaderReady: "Файлы flashloader готовы (3/3)",
    editFiles: "Изменить",
    bytesUnit: "Б",
    copySha: "Копировать SHA-256",
    shaCopied: "SHA-256 скопирован",
    customImage: "Свой образ, не из каталога",
    slot: "Слот",
    imageFile: "Файл",
    imageSize: "Размер",
    imageBuild: "Сборка",
    imageBuilt: "Дата сборки",
    flashRisk:
      "Понимаю, что это экспериментально, прошиваю на свой страх и риск",
    missingImage: "образ прошивки",
    missingFlashloader: "файлы flashloader",
    missingRisk: "подтверждение риска",
    missingBattery:
      "заряд не ниже {min}% (сейчас {now}%) — сначала зарядите контроллер",
    flashMissingPrefix: "Ещё нужно:",
    flashReady: "Всё готово — начните с шага 1 или 2",
    stageUpdate: "Вход в режим прошивки",
    stageUpdateBody:
      "Контроллер перезагрузится и появится как новое USB-устройство",
    stageUpdateBtn: "Перезагрузить",
    stageSdp: "Загрузка flashloader",
    stageSdpBody:
      "Выберите устройство режима прошивки (1fc9:0135) в окне браузера",
    stageSdpBtn: "Выбрать устройство",
    stageFlashloader: "Запись прошивки",
    stageFlashloaderBody:
      "Выберите flashloader (15a2:0073), далее стирание и запись пойдут автоматически",
    stageFlashloaderBtn: "Выбрать и прошить",
    stageWrite: "Стирание, запись и перезапуск",
    phaseErasing: "Стирание",
    phaseWriting: "Запись",
    phaseDetecting: "Определение железа",
    phaseBootloader: "Запись области загрузчика",
    phaseRestarting: "Перезапуск",
    flashDone:
      "Готово. Контроллер перезапустился — подключите его заново в обзоре",
    flashLoadingLoader: "Загружаю flashloader…",
    flashLoaderRunning:
      "Flashloader запущен. Теперь выберите его в окне браузера",
    tuningProfile: "Профиль",
    tuningLoad: "Загрузить настройки с контроллера",
    tuningLoadShort: "Загрузить",
    tuningDefaults: "По умолчанию",
    tuningCode: "Код профиля",
    tuningDirty: "Изменено",
    tuningCodeHint:
      "Код содержит все настройки этого профиля — вставьте его здесь или в приложении, чтобы перенести настройку",
    tuningCodeExport: "Код текущих настроек",
    tuningCodeImport: "Применить код из другого места",
    tuningCopy: "Копировать",
    close: "Закрыть",
    subSticks: "Стики",
    subTriggers: "Триггеры",
    subButtons: "Кнопки и автоповтор",
    subPower: "Питание и система",
    subMacros: "Макросы",
    cardSticks: "Мёртвые зоны и кривые",
    cardStickOptions: "Опции стиков",
    cardTriggers: "Ход и срабатывание (LT / RT)",
    cardResponse: "Вибрация и подсветка",
    cardPowerOptions: "Питание и опции",
    cardTurbo: "Автоповтор",
    cardRemap: "Переназначение кнопок",
    remapChanged: "Изменено",
    remapReset: "Сбросить ремап",
    groupFace: "Лицевые",
    groupDpad: "Крестовина",
    groupBumpers: "Бамперы и стики",
    groupSystem: "Системные",
    turboHint:
      "Удерживайте кнопку — она будет нажиматься сама снова и снова, удобно в играх с быстрыми нажатиями. Выберите кнопки ниже и число нажатий в секунду",
    trigRangeHint:
      "Активная часть хода триггера: ниже начала ничего не происходит, после конца триггер нажат полностью",
    trigDigitalHint:
      "Порог для режимов с цифровыми триггерами, например Switch Pro",
    triggerLiveNote: "Нажмите LT или RT, чтобы увидеть живой маркер хода",
    calibrationTitle: "Калибровка стиков",
    calibCenterTitle: "1 · Центр — от дрифта",
    calibCenterHint:
      "Если стик сам тянет в сторону: отпустите оба стика, нажмите кнопку и не трогайте их",
    calibRangeTitle: "2 · Диапазон — до краёв",
    calibRangeHint:
      "Если стик не достаёт до 100%: нажмите «Старт», покрутите оба стика по краям и нажмите «Готово»",
    rangeHint:
      "Покрутите оба стика по краям несколько раз, затем нажмите «Готово»",
    calibResetHint: "Вернуть заводские центр и диапазон",
    calibReset: "Сбросить калибровку",
    calibAutoHint: "Калибровка сохраняется сама — отдельно сохранять не нужно",
    calibManualHint:
      "Нажмите «Сохранить во флеш» внизу, чтобы результат остался",
    calibResetDone: "Калибровка сброшена и сохранена",
    calibResetManual: "Калибровка сброшена — нажмите «Сохранить во флеш» внизу",
    calibResetRangeOnly:
      "Сброшен только диапазон. Для полного сброса обновите прошивку",
    calibCenterRunning: "Калибруем центр — не трогайте стики",
    calibCenterDone: "Центр откалиброван и сохранён",
    calibCenterManual: "Центр откалиброван — нажмите «Сохранить во флеш» внизу",
    calibRangeDone: "Диапазон откалиброван и сохранён",
    calibRangeManual:
      "Диапазон откалиброван — нажмите «Сохранить во флеш» внизу",
    calibSaved: "Сохранено — калибровка переживёт перезапуск",
    calibFailed: "Калибровка не удалась — посмотрите журнал",
    saveFailed: "Не удалось сохранить — посмотрите журнал",
    ledOff: "Выкл",
    rumbleCheck: "Проверить",
    optBatteryHint: "Сигнал при низком заряде батареи",
    optDebugHint: "Подробные технические сообщения в журнале",
    dzLeft: "Мёртвая зона слева",
    dzRight: "Мёртвая зона справа",
    dzOuter: "Внешняя мёртвая зона",
    dzAnti: "Анти-мёртвая зона",
    dzShape: "Форма мёртвой зоны",
    shapeRadial: "Радиальная",
    shapeAxial: "Осевая",
    curveLeft: "Кривая слева",
    curveRight: "Кривая справа",
    curveLinear: "Линейная",
    curveSoft: "Мягкая",
    curveAggressive: "Агрессивная",
    trigLow: "Начало хода (низ)",
    trigHigh: "Конец хода (верх)",
    trigDigital: "Цифровая точка срабатывания",
    led: "Яркость подсветки (LED)",
    rumble: "Сила вибрации",
    idle: "Сон без подключения",
    idleLinked: "Сон при подключении",
    idleUnit: "мин",
    turboRate: "Скорость автоповтора",
    turboButtons: "Кнопки с автоповтором",
    invertLX: "Инверсия X",
    invertLY: "Инверсия Y",
    invertRX: "Инверсия X",
    invertRY: "Инверсия Y",
    swapSticks: "Поменять стики местами",
    leftStickShort: "Левый стик",
    rightStickShort: "Правый стик",
    previewSticks: "Предпросмотр стиков",
    previewCurve: "Кривая отклика",
    previewTrigger: "Предпросмотр триггера",
    trigLegendRange: "Активный ход",
    trigLegendDigital: "Цифровая точка",
    tuningImport: "Применить код",
    calibrate: "Калибровать центр",
    rangeStart: "Старт",
    rangeFinish: "Готово",
    rangeCancel: "Отмена",
    optBattery: "Оповещение о разряде",
    optDebug: "Отладочная консоль",
    optAudio: "Вибрация от звука",
    optAudioHint:
      "Звук USB-наушников крутит моторы, пока игра не шлёт свою вибрацию. Не в режиме DualSense",
    cardSocd: "SOCD крестовины",
    socdHint:
      "Что происходит, когда противоположные направления крестовины нажаты вместе, как ждут файтинги",
    socdOff: "Выкл",
    socdNeutral: "Нейтраль",
    socdLast: "Последний ввод",
    socdUp: "Приоритет вверх",
    socdMode0: "Оба направления отправляются как нажатые",
    socdMode1: "Противоположные направления отменяют друг друга",
    socdMode2:
      "Побеждает направление, нажатое последним; при его отпускании возвращается другое",
    socdMode3: "Вверх побеждает вниз; влево и вправо отменяют друг друга",
    optLock: "Турнирный лок",
    optLockHint:
      "Блокирует смену профиля, тюнинг и автоповтор. Снятие: Capture + Options + Menu, удерживать 2 с на контроллере",
    optLockOnHint:
      "Профиль, тюнинг и автоповтор заблокированы. Удерживайте Capture + Options + Menu на контроллере 2 с, чтобы снять лок",
    macroHint:
      "Макрос играет шаги, когда кнопки-триггеры нажаты вместе. Любая другая кнопка, стик или триггер отменяет его. Нажмите «Сохранить макрос», чтобы записать его на контроллер",
    macroEnabled: "Макрос включён",
    macroTrigger: "Кнопки-триггеры",
    macroForbidden:
      "Stadia и Assistant не могут входить в макрос: их аккорды заняты жестами контроллера",
    macroSteps: "Шаги",
    macroNoSteps: "Шагов пока нет. Выберите кнопки ниже и добавьте первый шаг",
    macroNewStep: "Кнопки нового шага",
    macroAddStep: "Добавить шаг",
    macroClearSteps: "Очистить шаги",
    macroSave: "Сохранить макрос",
    macroRemove: "Убрать",
    macroWait: "Пауза",
    macroDuration: "Длительность шага",
    macroSaved: "Макрос сохранён",
    macroInvalid: "Этот макрос нельзя сохранить: проверьте триггер и шаги",
    macroNeedFirmware:
      "Макросы пока недоступны на этом контроллере. Обновите прошивку на вкладке прошивки",
    macroLoadFailed: "Не удалось прочитать макросы с контроллера",
    unsavedChanges: "Есть несохранённые изменения",
    revert: "Отменить",
    tuningApply: "Применить",
    tuningSave: "Сохранить во флеш",
    savedToast: "Сохранено во флеш",
    appliedToast: "Тюнинг применён",
    connectedToast: "Контроллер подключён",
    profilesBody:
      "При смене профиля контроллер переподключается по USB — после перезапуска подключите его снова в окне браузера. У каждого профиля свой Bluetooth-пейринг и тюнинг",
    profileActive: "Активен",
    profilePick: "Выбрать",
    profileDetails: [
      "Раскладка Switch Pro · Классический Bluetooth · Без USB-аудио",
      "Идентификация Xbox BLE · Ввод XUSB · Настройки по BLE",
      "HID Stadia Classic · Настройки по USB · USB-аудио",
      "HID Stadia BLE · Настройки по BLE · USB-аудио",
      "Совместимый ввод DualSense · Классический Bluetooth · USB-аудио",
    ],
    resetTitle: "Сброс настроек контроллера",
    resetBody:
      "Профили, тюнинг и калибровка вернутся к значениям по умолчанию. Прошивка и пейринг не трогаются",
    factoryReset: "Сбросить настройки",
    resetConfirmTitle: "Сбросить все настройки?",
    resetConfirmBody:
      "Профили, тюнинг и калибровка вернутся к значениям по умолчанию",
    cancel: "Отмена",
    resetConfirm: "Сбросить",
    testHint: "Нажмите любую кнопку на контроллере, чтобы браузер его увидел",
    digitalButtons: "Цифровые кнопки",
    leftStick: "Левый стик",
    rightStick: "Правый стик",
    testStateTitle: "Состояние",
    testNoPresses: "Нажатий нет",
    diagRumbleTitle: "Проверка вибрации",
    diagRumbleHint: "Проверка вибромоторов через браузер или WebHID",
    diagWeak: "Слабая",
    diagStrong: "Сильная",
    diagStop: "Стоп",
    diagRumbleUnavailable: "Вибрация не отдаётся этим браузером или профилем",
    diagRumbleViaGamepad: "Отправлено через Gamepad API",
    diagRumbleViaWebHid: "Отправлено через WebHID",
    diagRumbleStopped: "Остановлено",
    diagDriftTitle: "Дрифт стиков",
    diagDriftHint: "Не трогайте стики в течение 3 секунд",
    diagDriftRepeat: "Повторить",
    diagDriftStart: "Замерить дрифт",
    diagDriftMeasuring: "Замер… не трогайте стики",
    diagDriftNeedPad: "Сначала подключите контроллер",
    diagDriftOk: "норма",
    diagDriftWarn: "заметное смещение",
    diagDriftBad: "похоже на дрифт",
    diagResetShort: "Сбросить",
    diagHostLogTitle: "Хост-пакеты",
    diagHostLogRead: "Лог хост-пакетов",
    diagHostLogHint:
      "Пакеты от хоста к контроллеру, от старых к новым — читайте после проверки вибрации в Steam",
    diagHostLogNeedUsb: "Сначала подключите контроллер по USB",
    diagHostLogNeedFirmware: "Лог хост-пакетов пока недоступен на этом контроллере",
    diagHostLogReading: "Чтение…",
    diagHostLogEmpty: "Лог хост-пакетов пуст",
    diagHostLogCleared: "Лог хост-пакетов очищен",
    diagInfoTitle: "Диагностика",
    diagCopy: "Копировать отчёт",
    diagDownload: "Скачать JSON",
    diagCopied: "Отчёт скопирован",
    diagBattery: "Батарея",
    diagProfile: "Профиль",
    diagFirmware: "Прошивка",
    diagMapping: "Раскладка",
    diagAxesButtons: "Входы",
    diagActuator: "Вибрация",
    diagUpdateRate: "Обновления в браузере",
    diagReportInterval: "Интервал репортов",
    diagDataAge: "Возраст данных",
    diagLatencyEstimate: "Оценка задержки",
    diagMs: "мс",
    diagMedian: "медиана",
    diagMeasuring: "Замер… подвигайте стик",
    diagLatencyHint:
      "Подвигайте стик во время замера. Браузер видит обновления только с частотой дисплея, поэтому USB 1000 Гц здесь не покажется как 1000 Гц; оценка — половина интервала плюс возраст данных, а само физическое нажатие браузеру не видно",
    diagMaxTravel: "Макс. ход",
    diagUnavailable: "—",
    diagHz: "Гц",
    diagAxesWord: "оси",
    diagButtonsWord: "кнопок",
    diagMappingStandard: "Стандартная",
    diagMotors: "2 мотора (dual-rumble)",
    diagNoMotors: "Нет",
    diagUsbNote:
      "Батарея, профиль и прошивка доступны после подключения по USB",
    footerDisclaimer:
      "Открытый экспериментальный проект, не аффилирован с Google, Nintendo, Microsoft и Sony",
    themeLight: "Светлая тема",
    themeDark: "Тёмная тема",
    btnNames: [
      "A",
      "B",
      "X",
      "Y",
      "LB",
      "RB",
      "L3",
      "R3",
      "Menu",
      "Options",
      "Stadia",
      "↑",
      "↓",
      "←",
      "→",
      "Capture",
    ],
  },
  zh: {
    tabOverview: "概览",
    tabFlash: "固件",
    tabTuning: "调校",
    tabProfiles: "配置",
    tabTest: "测试",
    navFeatures: "功能",
    navApps: "应用",
    navTest: "输入测试",
    logLabel: "事件日志",
    mobileTitle: "请使用 Stadia+ 应用",
    mobileBody:
      "网页版仅可在电脑浏览器中使用。如需用手机管理手柄，请安装 Stadia+ 应用 — 它支持蓝牙和 USB",
    mobileBodyIos:
      "网页版仅可在电脑浏览器中使用。Stadia+ 应用提供 Android、Windows 和 Linux 版本",
    mobileCta: "下载应用",
    logTitle: "事件日志",
    logCopy: "复制",
    logClear: "清空",
    logCopied: "日志已复制",
    notConnected: "未连接",
    inputOnly: "仅输入",
    sdpMode: "刷机模式 (SDP)",
    connectedUsb: "已连接 · USB HID",
    unsupportedTitle: "请在 Chrome、Edge、Opera 或 Brave 中打开此页",
    unsupportedBody:
      "此浏览器无法通过 USB 与手柄通信。请在电脑上的 Chromium 浏览器（Chrome、Edge、Opera 或 Brave）中打开此页，并用线缆连接手柄",
    openInputTest: "打开输入测试",
    unsupportedApps:
      "蓝牙设置可在 Stadia+ 应用中完成；引导程序解锁只能通过桌面应用（Windows 和 Linux）进行",
    heroTitle: "Stadia+：Google Stadia 手柄",
    heroBody: "切换模拟模式、调校摇杆和扳机，并直接在浏览器中通过 USB 更新固件",
    connectBtn: "连接手柄",
    connectSdpBtn: "已处于刷机模式",
    featuresTitle: "功能",
    featureModesTitle: "模拟模式",
    featureModesBody:
      "面向 Windows、Linux、Steam 和 Android 的 Xbox、DualSense 与 Stadia 配置，以及面向 Nintendo Switch（包括 OLED 版）的 Switch Pro 模式",
    featureTuningTitle: "手柄调校",
    featureTuningBody:
      "死区、摇杆响应曲线、扳机行程、振动强度、连发和指示灯亮度",
    featureFlashTitle: "固件更新",
    featureFlashBody: "直接在此页面安装和更新 Stadia+ 固件，无需第三方工具",
    featureTestTitle: "输入测试",
    featureTestBody: "实时检查摇杆、扳机和每个按键 — 无需 WebHID 连接即可使用",
    appsTitle: "Android、Windows 和 Linux 应用",
    appsSubtitle: "可脱离浏览器独立使用，并支持蓝牙设置",
    appReason1Title: "蓝牙控制",
    appReason1Body: "无需线缆，用手机或电脑更改配置、死区和振动",
    appReason2Title: "无需浏览器",
    appReason2Body: "不依赖 Chromium 和网络 — 像普通应用一样在本地运行",
    appReason3Title: "解锁手柄",
    appReason3Body:
      "如果手柄仍运行 Google 原厂固件，桌面应用（Windows 和 Linux）可将其解锁以安装 Stadia+；Android 和网页版只能检查状态",
    appReason4Title: "一支手柄，适配所有设备",
    appReason4Body: "为电脑、Steam Deck、Nintendo Switch 和手机分别设置",
    downloadGithub: "在 GitHub 下载",
    ccProfile: "配置",
    ccFirmware: "固件",
    ccBattery: "电池",
    ccConnection: "连接",
    ccPower: "电源",
    ccSettings: "设置",
    ccCalibration: "校准",
    ccSettingsSaved: "已保存在手柄上",
    ccSettingsDefault: "默认设置",
    ccCalibDone: "已校准",
    ccCalibRange: "行程已校准",
    ccCalibNone: "未校准",
    ccPowerUsb: "USB 供电",
    ccPowerBattery: "电池供电",
    reconnect: "重新连接",
    disconnect: "断开连接",
    charging: "充电中",
    unlockCheckTitle: "引导程序状态",
    unlockCheckBody:
      "此检查可确认手柄能否安装 Stadia+，还是需要先通过桌面应用（Windows 或 Linux）解锁。检查需要一点时间，手柄会重启",
    moreDetails: "详情",
    unlockCheckDetails:
      "状态在刷机模式下读取：已解锁的手柄会显示为 FR Blank 并接受 Stadia+；已锁定的显示为 SP/SE Blank，只接受 Google 官方固件",
    unlockCheckNote:
      "检查会让手柄重启进入刷机模式；退出刷机模式必须完全断电 — 仅重新插拔 USB 无法退出",
    unlockCheckReboot: "重启到刷机模式并检查",
    unlockCheckPick: "选择刷机模式设备并检查",
    unlockCheckingPick:
      "手柄已重启。现在请选择刷机模式设备 (1fc9:0135) 以读取其状态",
    unlockResultUnlocked: "已解锁 — 可以在此安装 Stadia+",
    unlockResultLocked:
      "已锁定 — 请先通过 Stadia+ 桌面应用（Windows 或 Linux）解锁手柄，然后再回到这里",
    unlockResultUnknown:
      "无法从设备名称判断引导程序状态。请在 Stadia+ 桌面应用（Windows 或 Linux）中检查",
    unlockApp: "Stadia+ 应用",
    unlockGuide: "解锁指南",
    unlockDetected: "在刷机模式下检测为",
    flashWarn:
      "刷机前请将手柄充电至至少 10%。写入完成前不要拔下线缆或关闭此标签页。已锁定的手柄只接受 Google 官方固件 — 如需安装 Stadia+，请先通过桌面应用（Windows 或 Linux）解锁",
    flashPrep: "1. 准备文件",
    flashProcess: "2. 刷机过程",
    flashImage: "固件镜像 (.bin)",
    dropImageTitle: "将 .bin 文件拖到这里",
    dropImageBody: "或点击选择 — 镜像会在写入前先验证",
    flashAdvanced: "flashloader 文件（必需，共 3 个）",
    dropFlashloaderTitle: "将全部 3 个 flashloader 文件拖到这里",
    dropFlashloaderBody: "或点击选择 — 文件按名称识别",
    flashloaderHintTitle: "去哪里获取这些文件？",
    flashAdvancedBody:
      "它们位于 stadia-plus 仓库的 firmware/tools/stadiatool/data/ 中。浏览器不会在刷新后保留它们，请放在手边",
    fileMissing: "未选择",
    replace: "替换文件",
    flashloaderReady: "flashloader 文件已就绪 (3/3)",
    editFiles: "更改",
    bytesUnit: "字节",
    copySha: "复制 SHA-256",
    shaCopied: "SHA-256 已复制",
    customImage: "自定义镜像，不在目录中",
    slot: "槽位",
    imageFile: "文件",
    imageSize: "大小",
    imageBuild: "构建",
    imageBuilt: "构建时间",
    flashRisk: "我了解这是实验性功能，刷机风险自负",
    missingImage: "固件镜像",
    missingFlashloader: "flashloader 文件",
    missingRisk: "风险确认",
    missingBattery: "电量至少 {min}%（当前 {now}%）— 请先给手柄充电",
    flashMissingPrefix: "还缺少：",
    flashReady: "一切就绪 — 从第 1 步或第 2 步开始",
    stageUpdate: "进入刷机模式",
    stageUpdateBody: "手柄将重启并作为新的 USB 设备出现",
    stageUpdateBtn: "重启",
    stageSdp: "加载 flashloader",
    stageSdpBody: "在浏览器选择窗口中选择刷机模式设备 (1fc9:0135)",
    stageSdpBtn: "选择设备",
    stageFlashloader: "写入固件",
    stageFlashloaderBody:
      "选择 flashloader (15a2:0073)，随后擦除和写入将自动进行",
    stageFlashloaderBtn: "选择并刷机",
    stageWrite: "擦除、写入并重启",
    phaseErasing: "正在擦除",
    phaseWriting: "正在写入",
    phaseDetecting: "正在检测硬件",
    phaseBootloader: "正在写入引导程序区域",
    phaseRestarting: "正在重启",
    flashDone: "完成。手柄已重启 — 请在概览页重新连接",
    flashLoadingLoader: "正在加载 flashloader…",
    flashLoaderRunning: "flashloader 已运行。现在请在选择窗口中选择它",
    tuningProfile: "配置",
    tuningLoad: "从手柄加载设置",
    tuningLoadShort: "加载",
    tuningDefaults: "恢复默认",
    tuningCode: "配置代码",
    tuningDirty: "已修改",
    tuningCodeHint:
      "代码包含此配置的全部设置 — 将其粘贴到这里或应用中即可复制这套设置",
    tuningCodeExport: "当前设置的代码",
    tuningCodeImport: "应用来自其他地方的代码",
    tuningCopy: "复制",
    close: "关闭",
    subSticks: "摇杆",
    subTriggers: "扳机",
    subButtons: "按键与连发",
    subPower: "电源与系统",
    subMacros: "宏",
    cardSticks: "死区与曲线",
    cardStickOptions: "摇杆选项",
    cardTriggers: "行程与触发 (LT / RT)",
    cardResponse: "振动与指示灯",
    cardPowerOptions: "电源与选项",
    cardTurbo: "连发",
    cardRemap: "按键映射",
    remapChanged: "已修改",
    remapReset: "重置映射",
    groupFace: "ABXY 按键",
    groupDpad: "十字键",
    groupBumpers: "肩键与摇杆",
    groupSystem: "系统按键",
    turboHint:
      "按住按键，它便会反复自动按下 — 适合需要快速连按的游戏。在下方选择按键和每秒按下次数",
    trigRangeHint:
      "扳机行程的有效部分：低于起点无任何动作，超过终点则视为完全按下",
    trigDigitalHint: "Switch Pro 等数字扳机模式的触发阈值",
    triggerLiveNote: "按下 LT 或 RT 可查看实时行程标记",
    calibrationTitle: "摇杆校准",
    calibCenterTitle: "1 · 中心 — 修复漂移",
    calibCenterHint: "如果摇杆自行偏移：松开两个摇杆，按下按钮后不要触碰它们",
    calibRangeTitle: "2 · 行程 — 到达边缘",
    calibRangeHint:
      "如果摇杆达不到 100%：按“开始”，将两个摇杆沿边缘转动一圈，然后按“完成”",
    rangeHint: "将两个摇杆沿边缘转动几圈，然后按“完成”",
    calibResetHint: "恢复出厂中心和行程",
    calibReset: "重置校准",
    calibAutoHint: "校准会自动保存 — 无需额外保存",
    calibManualHint: "请按下方“保存到闪存”以保留结果",
    calibResetDone: "校准已重置并保存",
    calibResetManual: "校准已重置 — 请按下方“保存到闪存”",
    calibResetRangeOnly: "仅重置了行程。更新固件后可完整重置",
    calibCenterRunning: "正在校准中心 — 不要触碰摇杆",
    calibCenterDone: "中心已校准并保存",
    calibCenterManual: "中心已校准 — 请按下方“保存到闪存”",
    calibRangeDone: "行程已校准并保存",
    calibRangeManual: "行程已校准 — 请按下方“保存到闪存”",
    calibSaved: "已保存 — 校准在重启后仍有效",
    calibFailed: "校准失败 — 请查看日志",
    saveFailed: "保存失败 — 请查看日志",
    ledOff: "关",
    rumbleCheck: "测试",
    optBatteryHint: "电量低时发出提示",
    optDebugHint: "日志中显示详细技术信息",
    dzLeft: "左摇杆死区",
    dzRight: "右摇杆死区",
    dzOuter: "外侧死区",
    dzAnti: "反死区",
    dzShape: "死区形状",
    shapeRadial: "径向",
    shapeAxial: "轴向",
    curveLeft: "左摇杆曲线",
    curveRight: "右摇杆曲线",
    curveLinear: "线性",
    curveSoft: "柔和",
    curveAggressive: "激进",
    trigLow: "行程起点（低）",
    trigHigh: "行程终点（高）",
    trigDigital: "数字触发点",
    led: "指示灯亮度",
    rumble: "振动强度",
    idle: "未连接时休眠",
    idleLinked: "连接时休眠",
    idleUnit: "分钟",
    turboRate: "连发速度",
    turboButtons: "启用连发的按键",
    invertLX: "反转 X",
    invertLY: "反转 Y",
    invertRX: "反转 X",
    invertRY: "反转 Y",
    swapSticks: "交换左右摇杆",
    leftStickShort: "左摇杆",
    rightStickShort: "右摇杆",
    previewSticks: "摇杆预览",
    previewCurve: "响应曲线",
    previewTrigger: "扳机预览",
    trigLegendRange: "有效行程",
    trigLegendDigital: "数字触发点",
    tuningImport: "应用代码",
    calibrate: "校准中心",
    rangeStart: "开始",
    rangeFinish: "完成",
    rangeCancel: "取消",
    optBattery: "低电量提醒",
    optDebug: "调试控制台",
    optAudio: "音频振动",
    optAudioHint:
      "当游戏不发送自身振动时，USB 耳机音频驱动马达。DualSense 模式下不可用",
    cardSocd: "十字键 SOCD",
    socdHint: "当十字键相反方向同时按住时的处理方式，符合格斗游戏的预期",
    socdOff: "关闭",
    socdNeutral: "中立",
    socdLast: "最后输入",
    socdUp: "上优先",
    socdMode0: "两个方向都作为按下发送",
    socdMode1: "相反方向相互抵消",
    socdMode2: "最后按下的方向优先；松开后恢复另一个方向",
    socdMode3: "上优先于下；左右相互抵消",
    optLock: "锦标赛锁",
    optLockHint:
      "锁定模式切换、调节和连发。在手柄上按住 Capture + Options + Menu 2 秒解锁",
    optLockOnHint:
      "模式、调节和连发已锁定。在手柄上按住 Capture + Options + Menu 2 秒解锁",
    macroHint:
      "同时按下触发按键时，宏会执行其步骤。按下其他任何按键、摇杆或扳机都会取消。按“保存宏”将其写入手柄",
    macroEnabled: "启用宏",
    macroTrigger: "触发按键",
    macroForbidden: "Stadia 和 Assistant 不能加入宏：它们的组合键属于手柄手势",
    macroSteps: "步骤",
    macroNoSteps: "尚无步骤。在下方选择按键并添加第一步",
    macroNewStep: "新步骤的按键",
    macroAddStep: "添加步骤",
    macroClearSteps: "清空步骤",
    macroSave: "保存宏",
    macroRemove: "删除",
    macroWait: "等待",
    macroDuration: "步骤时长",
    macroSaved: "宏已保存",
    macroInvalid: "无法保存此宏：请检查触发按键和步骤",
    macroNeedFirmware: "此手柄尚不支持宏。请在固件标签页更新固件",
    macroLoadFailed: "无法从手柄读取宏",
    unsavedChanges: "有未保存的更改",
    revert: "撤销",
    tuningApply: "应用",
    tuningSave: "保存到闪存",
    savedToast: "已保存到闪存",
    appliedToast: "调校已应用",
    connectedToast: "手柄已连接",
    profilesBody:
      "切换配置会使手柄通过 USB 重新枚举 — 之后请在浏览器中重新连接。每个配置都有自己的蓝牙配对和调校设置",
    profileActive: "当前",
    profilePick: "选择",
    profileDetails: [
      "Switch Pro 布局 · 经典蓝牙 · 无 USB 音频",
      "Xbox BLE 身份 · XUSB 输入 · 通过 BLE 设置",
      "Stadia Classic HID · 通过 USB 设置 · USB 音频",
      "Stadia BLE HID · 通过 BLE 设置 · USB 音频",
      "兼容 DualSense 的输入 · 经典蓝牙 · USB 音频",
    ],
    resetTitle: "重置手柄设置",
    resetBody: "配置、调校和校准将恢复默认。固件和配对不受影响",
    factoryReset: "重置设置",
    resetConfirmTitle: "重置全部设置？",
    resetConfirmBody: "配置、调校和校准将恢复默认",
    cancel: "取消",
    resetConfirm: "重置",
    testHint: "按下手柄上的任意按键，让浏览器检测到它",
    digitalButtons: "数字按键",
    leftStick: "左摇杆",
    rightStick: "右摇杆",
    testStateTitle: "状态",
    testNoPresses: "没有按键被按下",
    diagRumbleTitle: "振动测试",
    diagRumbleHint: "通过浏览器或 WebHID 测试振动马达",
    diagWeak: "弱",
    diagStrong: "强",
    diagStop: "停止",
    diagRumbleUnavailable: "此浏览器或配置不提供振动功能",
    diagRumbleViaGamepad: "已通过 Gamepad API 发送",
    diagRumbleViaWebHid: "已通过 WebHID 发送",
    diagRumbleStopped: "已停止",
    diagDriftTitle: "摇杆漂移",
    diagDriftHint: "3 秒内不要触碰摇杆",
    diagDriftRepeat: "重新测量",
    diagDriftStart: "测量漂移",
    diagDriftMeasuring: "测量中… 不要触碰摇杆",
    diagDriftNeedPad: "请先连接手柄",
    diagDriftOk: "正常",
    diagDriftWarn: "偏移明显",
    diagDriftBad: "可能存在漂移",
    diagResetShort: "重置",
    diagHostLogTitle: "主机数据包",
    diagHostLogRead: "主机数据包日志",
    diagHostLogHint:
      "主机发送给手柄的数据包，从旧到新 — 在 Steam 中试过振动后读取",
    diagHostLogNeedUsb: "请先通过 USB 连接手柄",
    diagHostLogNeedFirmware: "此手柄尚不支持主机数据包日志",
    diagHostLogReading: "读取中…",
    diagHostLogEmpty: "主机数据包日志为空",
    diagHostLogCleared: "主机数据包日志已清空",
    diagInfoTitle: "诊断",
    diagCopy: "复制报告",
    diagDownload: "下载 JSON",
    diagCopied: "报告已复制",
    diagBattery: "电池",
    diagProfile: "配置",
    diagFirmware: "固件",
    diagMapping: "映射",
    diagAxesButtons: "输入",
    diagActuator: "振动",
    diagUpdateRate: "浏览器更新率",
    diagReportInterval: "报告间隔",
    diagDataAge: "数据年龄",
    diagLatencyEstimate: "延迟估算",
    diagMs: "毫秒",
    diagMedian: "中位数",
    diagMeasuring: "测量中… 移动一下摇杆",
    diagLatencyHint:
      "测量时移动摇杆。浏览器只能以显示器刷新率看到更新，因此这里的 USB 1000 Hz 不会显示为 1000 Hz；估算值为间隔的一半加数据年龄，物理按键本身浏览器看不到",
    diagMaxTravel: "最大行程",
    diagUnavailable: "—",
    diagHz: "Hz",
    diagAxesWord: "轴",
    diagButtonsWord: "按键",
    diagMappingStandard: "标准",
    diagMotors: "2 个马达（双振动）",
    diagNoMotors: "无",
    diagUsbNote: "通过 USB 连接后可查看电池、配置和固件信息",
    footerDisclaimer:
      "开放的实验性项目，与 Google、Nintendo、Microsoft 和 Sony 无关",
    themeLight: "浅色主题",
    themeDark: "深色主题",
    btnNames: [
      "A",
      "B",
      "X",
      "Y",
      "LB",
      "RB",
      "L3",
      "R3",
      "Menu",
      "Options",
      "Stadia",
      "↑",
      "↓",
      "←",
      "→",
      "Capture",
    ],
  },
};

// A saved choice wins; an unknown saved value falls back to the browser
// language instead of breaking every lookup.
const LANGS = ["en", "ru", "zh"];
const LANG_LABELS = { en: "EN", ru: "RU", zh: "中文" };
const savedLang = localStorage.getItem("stadia-lang");
const browserLang = navigator.language?.toLowerCase() || "";
let lang = LANGS.includes(savedLang)
  ? savedLang
  : browserLang.startsWith("zh")
    ? "zh"
    : browserLang.startsWith("ru")
      ? "ru"
      : "en";
const locale = () => ({ ru: "ru-RU", zh: "zh-CN" })[lang] ?? "en-GB";
const t = (key) => STRINGS[lang][key] ?? STRINGS.en[key] ?? key;
const escapeHtml = (s) =>
  String(s).replace(
    /[&<>"']/g,
    (c) =>
      ({
        "&": "&amp;",
        "<": "&lt;",
        ">": "&gt;",
        '"': "&quot;",
        "'": "&#39;",
      })[c],
  );
const fmtBytes = (n) => n.toLocaleString(locale()).replace(/,/g, " ");
const fmtSize = (n) => `${fmtBytes(n)} ${t("bytesUnit")}`;
const fmtMB = (n) =>
  `${(n / 1e6).toFixed(2).replace(".", lang === "ru" ? "," : ".")} ${lang === "ru" ? "МБ" : "MB"}`;

// Build stamps are stored in UTC ("2026-12-22 00:02 UTC"); show the
// user's local time next to it so freshness is obvious at a glance.
function buildTimes(built) {
  const m = /^(\d{4})-(\d{2})-(\d{2}) (\d{2}):(\d{2}) UTC$/.exec(built || "");
  if (!m) return null;
  const date = new Date(Date.UTC(+m[1], +m[2] - 1, +m[3], +m[4], +m[5]));
  const pad = (n) => String(n).padStart(2, "0");
  const tz =
    new Intl.DateTimeFormat(locale(), { timeZoneName: "shortOffset" })
      .formatToParts(date)
      .find((part) => part.type === "timeZoneName")?.value || "";
  const sameDay =
    date.getFullYear() === +m[1] &&
    date.getMonth() + 1 === +m[2] &&
    date.getDate() === +m[3];
  const local =
    (sameDay
      ? ""
      : `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())} `) +
    `${pad(date.getHours())}:${pad(date.getMinutes())}${tz ? ` ${tz}` : ""}`;
  const diffMin = Math.round((date - Date.now()) / 60000);
  const abs = Math.abs(diffMin);
  const units = {
    en: ["m", "h", "d"],
    ru: ["мин", "ч", "д"],
    zh: ["分钟", "小时", "天"],
  }[lang];
  const [amount, unit] =
    abs < 60
      ? [abs, units[0]]
      : abs < 60 * 24
        ? [Math.round(abs / 60), units[1]]
        : [Math.round(abs / 1440), units[2]];
  const relative =
    lang === "zh"
      ? `${amount} ${unit}${diffMin <= 0 ? "前" : "后"}`
      : diffMin <= 0
        ? lang === "ru"
          ? `${amount} ${unit} назад`
          : `${amount}${unit} ago`
        : lang === "ru"
          ? `через ${amount} ${unit}`
          : `in ${amount}${unit}`;
  return { local, relative };
}

// ------------------------------------------------------------------ state
const isIos = /iPhone|iPad|iPod/i.test(navigator.userAgent);
const isMobile =
  navigator.userAgentData?.mobile === true ||
  /Android|iPhone|iPad|iPod|Mobile/i.test(navigator.userAgent);
const supported = !isMobile && "hid" in navigator && window.isSecureContext;
const state = {
  device: null,
  info: null,
  build: null,
  telemetryTimer: null,
  battery: null,
  image: null,
  imageBytes: null,
  imageError: null,
  files: { flashloader: null, fcbVendor: null, fcbW25q: null },
  flashing: false,
  flashBusy: false,
  wakeLock: null,
  flashStage: "sdp",
  flashError: false,
  record: new Uint8Array(DEFAULT_RECORD),
  savedRecord: new Uint8Array(DEFAULT_RECORD),
  calibrationDirty: false,
  calibStatus: null,
  tuningProfile: 2,
  unlockStatus: "unknown",
  unlockProduct: "",
  awaitingUnlockCheck: false,
  tab: null,
  logCount: 0,
  logErrors: 0,
  flashloaderExpanded: false,
  macros: null,
  macroSlot: 0,
  macroDraft: null,
};

// ------------------------------------------------------------------ toast / log
function toast(message) {
  const el = document.createElement("div");
  el.className = "toast";
  el.textContent = message;
  $("toasts").append(el);
  setTimeout(() => el.remove(), 3000);
}
function log(message, level) {
  if (!level) {
    const m = String(message).toLowerCase();
    level = /fail|error|rejected|invalid|unknown|no reply|timed out/.test(m)
      ? "error"
      : /locked|warn|expected/.test(m)
        ? "warn"
        : /ok|complete|loaded|connected|applied|saved|done/.test(m)
          ? "ok"
          : "";
  }
  const time = new Date().toLocaleTimeString(locale());
  const line = document.createElement("div");
  line.innerHTML = `<span class="log-time">[${time}]</span> <span class="log-${level}">${escapeHtml(message)}</span>`;
  const logEl = $("log");
  logEl.append(line);
  logEl.scrollTop = logEl.scrollHeight;
  state.logCount++;
  if (level === "error") state.logErrors++;
  const badge = $("log-badge");
  badge.hidden = false;
  badge.textContent = state.logErrors ? "!" : String(state.logCount);
  badge.classList.toggle("has-error", state.logErrors > 0);
}
function openDrawer(open) {
  $("log-drawer").classList.toggle("open", open);
  $("log-drawer").setAttribute("aria-hidden", String(!open));
  $("drawer-scrim").hidden = !open;
  if (open) {
    state.logCount = 0;
    state.logErrors = 0;
    $("log-badge").hidden = true;
  }
}
$("log-open").onclick = () => openDrawer(true);
$("log-close").innerHTML = icon("x");
$("log-close").onclick = () => openDrawer(false);
$("drawer-scrim").onclick = () => openDrawer(false);
$("log-clear").onclick = () => {
  $("log").innerHTML = "";
};
$("log-copy").onclick = async () => {
  await navigator.clipboard?.writeText($("log").innerText);
  toast(t("logCopied"));
};

// ------------------------------------------------------------------ dialog
let dialogResolve = null;
function confirmDialog(title, body, confirmLabel) {
  $("dialog-title").textContent = title;
  $("dialog-body").textContent = body;
  $("dialog-cancel").textContent = t("cancel");
  $("dialog-confirm").textContent = confirmLabel;
  $("dialog-scrim").hidden = false;
  $("dialog-confirm").focus();
  return new Promise((r) => {
    dialogResolve = r;
  });
}
function closeDialog(value) {
  $("dialog-scrim").hidden = true;
  dialogResolve?.(value);
  dialogResolve = null;
}
$("dialog-cancel").onclick = () => closeDialog(false);
$("dialog-confirm").onclick = () => closeDialog(true);
$("dialog-scrim").onclick = (e) => {
  if (e.target === e.currentTarget) closeDialog(false);
};
document.addEventListener("keydown", (e) => {
  if (e.key !== "Escape") return;
  if (!$("dialog-scrim").hidden) closeDialog(false);
  else if ($("log-drawer").classList.contains("open")) openDrawer(false);
  document.querySelectorAll(".dropdown-menu").forEach((m) => {
    m.hidden = true;
  });
});

// ------------------------------------------------------------------ theme / lang
function renderTheme() {
  const dark = document.documentElement.dataset.theme !== "light";
  $("theme-toggle").innerHTML = icon(dark ? "sun" : "moon");
  $("theme-toggle").title = t(dark ? "themeLight" : "themeDark");
}
$("theme-toggle").onclick = () => {
  const next =
    document.documentElement.dataset.theme === "light" ? "dark" : "light";
  document.documentElement.dataset.theme = next;
  localStorage.setItem("stadia-theme", next);
  renderTheme();
};
function applyLang() {
  document.documentElement.lang = lang === "zh" ? "zh-CN" : lang;
  document.querySelectorAll("[data-i18n]").forEach((el) => {
    el.textContent = t(el.dataset.i18n);
  });
  document.querySelectorAll("[data-i18n-title]").forEach((el) => {
    el.title = t(el.dataset.i18nTitle);
  });
  $("lang-toggle").textContent = LANG_LABELS[lang];
  $("log-open").title = t("logLabel");
  $("log-open").setAttribute("aria-label", t("logLabel"));
  $("mobile-body").textContent = t(isIos ? "mobileBodyIos" : "mobileBody");
  renderTheme();
  renderCapabilities();
  renderStatus();
  renderUnlock();
  renderProfiles();
  buildTuningControls();
  syncTuningControls();
  buildMacroControls();
  profileDropdown?.setOptions(PROFILES, state.tuningProfile);
  renderChecklist();
  renderImageCard();
  refreshFlash();
  renderButtonsGrid();
  renderCalibStatus();
}
$("lang-toggle").onclick = () => {
  lang = LANGS[(LANGS.indexOf(lang) + 1) % LANGS.length];
  localStorage.setItem("stadia-lang", lang);
  applyLang();
};

// ------------------------------------------------------------------ caps
function renderCapabilities() {
  // The landing shows no API names; unsupported browsers get a plain screen.
  $("unsupported-test").hidden = !("getGamepads" in navigator);
}

let padVisible = false;

// ------------------------------------------------------------------ navigation
const TABS = ["overview", "flash", "tuning", "profiles", "test"];
function renderChrome() {
  const working = !!state.tab && supported;
  document.querySelector(".topbar").classList.toggle("working", working);
  $("landing-nav").hidden = working || !supported;
  $("tabs").hidden = !working;
  $("status-pill").hidden = !working;
  $("log-open").hidden = !working;
}
addEventListener(
  "scroll",
  () => {
    document.querySelector(".topbar").classList.toggle("scrolled", scrollY > 4);
  },
  { passive: true },
);
function showTab(tab) {
  state.tab = tab;
  $("view-home").hidden = !!tab;
  renderChrome();
  for (const name of TABS) {
    $(`tab-${name}`).hidden = name !== tab;
    document
      .querySelector(`[data-tab="${name}"]`)
      .setAttribute("aria-selected", String(name === tab));
  }
  for (const name of ["overview", "tuning", "profiles"]) {
    document.querySelector(`[data-tab="${name}"]`).disabled = !state.device;
  }
  if (tab === "test") startGamepadLoop();
  else stopGamepadLoop();
  window.scrollTo({ top: 0 });
}
document
  .querySelectorAll("[data-tab]")
  .forEach((btn) => (btn.onclick = () => showTab(btn.dataset.tab)));
$("brand").onclick = (e) => {
  e.preventDefault();
  if (!state.device && supported) showTab(null);
};
$("feature-test").onclick = () => showTab("test");
$("nav-test").onclick = () => showTab("test");
document.querySelectorAll("[data-scroll]").forEach((btn) => {
  btn.onclick = () =>
    $(btn.dataset.scroll)?.scrollIntoView({
      behavior: "smooth",
      block: "start",
    });
});
$("unsupported-test").onclick = () => {
  const host = $("unsupported-test-host");
  host.append($("tab-test"));
  $("tab-test").hidden = false;
  startGamepadLoop();
  $("tab-test").scrollIntoView({ behavior: "smooth" });
};

function syncTuningAvailability() {
  const off = !state.device;
  const socd = $("socd-card");
  if (socd) socd.hidden = !supports(CAP.TUNING_V2);
  for (const id of [
    "tuning-load",
    "calibrate-btn",
    "range-start",
    "calibration-reset",
  ]) {
    const el = document.getElementById(id);
    if (el) el.disabled = off;
  }
  document.querySelectorAll(".rumble-check-btn").forEach((el) => {
    el.disabled = off;
  });
}
function renderStatus() {
  syncTuningAvailability();
  const dot = $("status-dot"),
    text = $("status-text");
  if (state.device) {
    dot.className = "status-dot ok";
    const profile = state.info ? PROFILES[state.info.profile] : "Stadia";
    text.textContent =
      state.battery != null ? `${profile} · ${state.battery}%` : profile;
  } else if (
    state.awaitingUnlockCheck ||
    (state.flashStage !== "update" &&
      state.tab === "flash" &&
      state.unlockProduct)
  ) {
    dot.className = "status-dot warn";
    text.textContent = t("sdpMode");
  } else if (padVisible) {
    dot.className = "status-dot ok";
    text.textContent = t("inputOnly");
  } else {
    dot.className = "status-dot";
    text.textContent = t("notConnected");
  }
}
$("status-pill").onclick = () => {
  if (state.device) disconnect();
  else connect();
};

// ------------------------------------------------------------------ protocol
let commandQueue = Promise.resolve();
function command(op, payload = new Uint8Array(0), opts = {}) {
  // Serialize: concurrent commands (telemetry poll vs rumble test) race for
  // the single feature-report reply slot and the loser logs "no reply".
  const run = () => commandOnce(op, payload, opts);
  const result = commandQueue.then(run, run);
  commandQueue = result.catch(() => {});
  return result;
}
async function commandOnce(
  op,
  payload = new Uint8Array(0),
  { taggedSave = false } = {},
) {
  const device = state.device;
  if (!device) throw new Error("not connected");
  const { request, tag } = requestFrame(op, payload, taggedSave);
  const single = [
    OP.CALIBRATE,
    OP.TEST_RUMBLE,
    OP.SAVE,
    OP.RESET,
    OP.SDP,
  ].includes(op);
  const attempts = single ? 1 : 3;
  const replyMs = op === OP.SAVE || op === OP.RESET ? 900 : 150;
  for (let attempt = 0; attempt < attempts; attempt++) {
    await device.sendFeatureReport(REPORT_ID, request);
    await sleep(6);
    const deadline = Date.now() + replyMs;
    while (Date.now() < deadline) {
      // receiveFeatureReport can hang forever if the device resets
      // (OP.SDP) or is unplugged mid-reply; bound each wait.
      const view = await Promise.race([
        device.receiveFeatureReport(REPORT_ID),
        sleep(Math.max(1, deadline - Date.now())).then(() => null),
      ]);
      if (!view) break;
      const bytes = new Uint8Array(
        view.buffer,
        view.byteOffset,
        view.byteLength,
      );
      const data =
        bytes.length > 64 && bytes[0] === REPORT_ID
          ? bytes.slice(1, 65)
          : bytes.slice(0, 64);
      try {
        const r = parseResponse(data);
        if (responseMatches(r, op, tag)) return r;
      } catch {
        /* stale frame */
      }
      await sleep(2);
    }
  }
  throw new Error(`no reply for op 0x${op.toString(16).padStart(2, "0")}`);
}
async function checked(op, payload, opts) {
  const r = await command(op, payload, opts);
  if (r.status !== 0) throw new Error(statusName(r.status));
  return r.payload;
}
const supports = (cap) =>
  !!state.build && (state.build.capabilities & cap) === cap;

// OP.TEST_RUMBLE payload is a motor index (0 = left, 1 = right), not a
// level; the firmware runs it at 100% with a ~0.25 s watchdog, so repeat
// the command to sustain the test.
let rumbleRepeat = null;
function stopRumbleRepeat() {
  if (rumbleRepeat) {
    clearInterval(rumbleRepeat);
    rumbleRepeat = null;
  }
}
async function testRumbleWebHid(motors, durationMs = 700) {
  stopRumbleRepeat();
  let busy = false;
  const fire = async () => {
    if (busy) return;
    busy = true;
    try {
      for (const motor of motors) {
        const r = await command(OP.TEST_RUMBLE, new Uint8Array([motor]));
        if (r.status !== 0) throw new Error(statusName(r.status));
      }
    } finally {
      busy = false;
    }
  };
  await fire();
  if (durationMs > 250) {
    const until = Date.now() + durationMs;
    rumbleRepeat = setInterval(() => {
      if (Date.now() >= until) {
        stopRumbleRepeat();
        return;
      }
      fire().catch((e) => {
        stopRumbleRepeat();
        log(`rumble: ${e.message}`);
      });
    }, 200);
  }
}

async function pickDevice(filters, requiredOutputIds = []) {
  const devices = await navigator.hid.requestDevice({ filters });
  if (!devices.length) return null;
  const device = pickHidDevice(devices, requiredOutputIds);
  if (requiredOutputIds.length) {
    const sizes = outputReportSizes(device);
    const missing = requiredOutputIds.filter((id) => !sizes.has(id));
    log(
      `picked ${device.productName || "(unnamed)"}: output reports ` +
        ([...sizes].map(([id, n]) => `${id}:${n}B`).join(" ") || "none"),
    );
    if (missing.length) {
      throw new Error(
        `this device does not declare output report(s) ${missing.join(", ")} — ` +
          "pick the flashing-mode device itself, not another collection",
      );
    }
  }
  if (!device.opened) await device.open();
  return device;
}

async function refreshCard() {
  const info = parseInfo(await checked(OP.INFO));
  if (
    !info ||
    info.proto !== 1 ||
    !info.profileCount ||
    info.profile >= info.profileCount
  ) {
    throw new Error("invalid INFO reply");
  }
  state.info = info;
  try {
    state.build = parseBuild(await checked(OP.BUILD));
  } catch {
    state.build = null;
  }
  $("cc-name").textContent = state.device.productName || "Stadia Controller";
  $("cc-profile").textContent = PROFILES[info.profile] || `#${info.profile}`;
  const stamp = state.build && parseBuildStamp(state.build.id);
  $("cc-firmware").textContent = stamp
    ? stamp.version
    : `${info.fw[0]}.${info.fw[1]}`;
  $("cc-firmware-sub").textContent = stamp
    ? `${stamp.commit} · ${stamp.built}`
    : "";
  $("cc-firmware").title = stamp
    ? `${stamp.version} · ${stamp.commit} · ${stamp.built}`
    : "";
  $("cc-badge").textContent = t("connectedUsb");
  $("cc-profile-sub").textContent = t("profileDetails")[info.profile] || "";
  const vid = state.device.vendorId.toString(16).padStart(4, "0");
  const pid = state.device.productId.toString(16).padStart(4, "0");
  $("cc-connection").textContent = `USB · ${vid}:${pid}`;
  $("cc-connection-row").hidden = false;
  $("cc-settings").textContent = info.nvmLoaded
    ? t("ccSettingsSaved")
    : t("ccSettingsDefault");
  $("cc-settings-row").hidden = false;
  state.tuningProfile = info.profile;
  profileDropdown?.setValue(info.profile);
  $("options-row").hidden = !supports(CAP.OPTIONS);
  if (supports(CAP.OPTIONS)) {
    try {
      const options = parseOptions(await checked(OP.GET_OPTIONS));
      if (options) {
        $("opt-battery").checked = (options.value & OPTION.BATTERY_ALERT) !== 0;
        $("opt-debug").checked = (options.value & OPTION.DEBUG) !== 0;
        $("opt-audio-row").hidden = !(options.supported & OPTION.AUDIO_RUMBLE);
        $("opt-audio").checked = (options.value & OPTION.AUDIO_RUMBLE) !== 0;
        $("opt-lock-row").hidden = !(
          options.supported & OPTION.TOURNAMENT_LOCK
        );
        $("opt-lock").checked = (options.value & OPTION.TOURNAMENT_LOCK) !== 0;
        $("opt-lock-hint").textContent = t(
          $("opt-lock").checked ? "optLockOnHint" : "optLockHint",
        );
      }
    } catch (e) {
      log(`options: ${e.message}`);
    }
  }
  renderUnlock();
  renderProfiles();
  renderStatus();
  loadMacros().catch((e) => log(`macros: ${e.message}`));
  clearInterval(state.telemetryTimer);
  const poll = async () => {
    if (!state.device || state.flashing) return;
    try {
      const tel = parseTelemetry(await checked(OP.TELEMETRY));
      if (tel) {
        if (tel.percent != null) {
          const verdictBefore = flashBatteryCheck(state.battery);
          state.battery = tel.percent;
          if (flashBatteryCheck(state.battery) !== verdictBefore)
            refreshFlash();
          $("cc-battery").textContent =
            `${tel.percent}%${tel.charging ? ` · ${t("charging")}` : ""}`;
        }
        const power = [tel.usbPower ? t("ccPowerUsb") : t("ccPowerBattery")];
        if (tel.millivolts)
          power.push(`${(tel.millivolts / 1000).toFixed(2)} V`);
        if (tel.milliamps != null) power.push(`${tel.milliamps} mA`);
        $("cc-power").textContent = power.join(" · ");
        $("cc-power-row").hidden = false;
        $("cc-calibration").textContent = tel.range
          ? t("ccCalibRange")
          : tel.calibration
            ? t("ccCalibDone")
            : t("ccCalibNone");
        $("cc-calibration-row").hidden = false;
        renderStatus();
      }
    } catch {
      /* best effort */
    }
  };
  if (supports(CAP.TELEMETRY)) {
    poll();
    state.telemetryTimer = setInterval(poll, 3000);
  }
}

async function connect() {
  try {
    const device = await pickDevice(CONFIG_FILTERS);
    if (!device) {
      log("no device picked", "warn");
      return;
    }
    state.device = device;
    state.unlockStatus = "unknown";
    state.unlockProduct = "";
    state.awaitingUnlockCheck = false;
    log(
      `connected: ${device.productName || "(unnamed)"} ` +
        `${device.vendorId.toString(16).padStart(4, "0")}:${device.productId.toString(16).padStart(4, "0")}`,
      "ok",
    );
    await refreshCard();
    if (device.vendorId === 0x057e && device.productId === 0x2009) {
      const granted = await navigator.hid.getDevices().catch(() => []);
      for (const d of granted.filter(
        (d) => d.vendorId === 0x057e && d.productId === 0x2009,
      )) {
        attachSwitchDevice(d).catch((e) => log(`test WebHID: ${e.message}`));
      }
    }
    showTab("overview");
    toast(t("connectedToast"));
    await loadRecord().catch((e) => log(`tuning load: ${e.message}`));
  } catch (e) {
    log(`connect failed: ${e.message}`);
  }
}
function disconnect() {
  state.device?.close().catch(() => {});
  state.device = null;
  state.info = null;
  state.battery = null;
  clearInterval(state.telemetryTimer);
  renderStatus();
  renderProfiles();
  showTab(null);
}
$("connect-btn").onclick = connect;
$("cc-disconnect").onclick = disconnect;
$("cc-reconnect").onclick = async () => {
  disconnect();
  await connect();
};
$("connect-sdp-btn").onclick = () => {
  state.flashStage = "sdp";
  showTab("flash");
  refreshFlash();
};
navigator.hid?.addEventListener("disconnect", (e) => {
  if (e.device === state.device) {
    log("controller disconnected", "warn");
    state.device = null;
    state.battery = null;
    clearInterval(state.telemetryTimer);
    renderStatus();
    if (!state.flashing) showTab(null);
  }
});

// ------------------------------------------------------------------ unlock check
function renderUnlock() {
  const status = state.unlockStatus;
  const btn = $("check-unlock-btn");
  btn.textContent =
    state.device && !state.awaitingUnlockCheck
      ? t("unlockCheckReboot")
      : t("unlockCheckPick");
  btn.disabled = state.flashing;
  const known = status !== "unknown" || !!state.unlockProduct;
  const message =
    status === "unlocked"
      ? t("unlockResultUnlocked")
      : status === "locked"
        ? t("unlockResultLocked")
        : t("unlockResultUnknown");
  const detected = state.unlockProduct
    ? `<p>${t("unlockDetected")}: <b>${escapeHtml(state.unlockProduct)}</b> <span class="mono">(1fc9:0135)</span></p>`
    : "";
  const links =
    status === "unlocked"
      ? ""
      : `<div class="row"><a class="btn tonal" href="${APP_URL}" target="_blank" rel="noopener">${t("unlockApp")}</a>` +
        `<a class="btn text" href="${UNLOCK_GUIDE_URL}" target="_blank" rel="noopener">${t("unlockGuide")}</a></div>`;
  for (const id of ["unlock-result", "flash-unlock-result"]) {
    const el = $(id);
    el.hidden = !known;
    el.className = `unlock-result ${status === "unlocked" ? "ok" : "warn"}`;
    el.innerHTML = known
      ? `<strong>${escapeHtml(message)}</strong>${detected}${links}`
      : "";
  }
}
function setUnlockStatus(productName) {
  state.unlockStatus = sdpUnlockState(productName);
  state.unlockProduct = productName || "";
  state.awaitingUnlockCheck = false;
  renderUnlock();
  renderStatus();
  log(
    `bootloader status: ${state.unlockStatus} (${state.unlockProduct || "unnamed SDP device"})`,
    state.unlockStatus === "unlocked" ? "ok" : "warn",
  );
  return state.unlockStatus;
}
async function rebootToSdp() {
  try {
    const r = await command(OP.SDP);
    log(`SDP status ${statusName(r.status)}`);
  } catch {
    log("SDP sent, no reply (expected — device resets first)", "warn");
  }
  state.device = null;
  state.battery = null;
  clearInterval(state.telemetryTimer);
  renderStatus();
}
$("check-unlock-btn").onclick = async () => {
  try {
    if (state.device && !state.awaitingUnlockCheck) {
      await rebootToSdp();
      state.awaitingUnlockCheck = true;
      renderUnlock();
      renderStatus();
      log(t("unlockCheckingPick"), "warn");
      return;
    }
    const device = await pickDevice([SDP_ID]);
    if (!device) {
      log("no flashing-mode device picked", "warn");
      return;
    }
    try {
      setUnlockStatus(device.productName);
    } finally {
      await device.close().catch(() => {});
    }
  } catch (e) {
    log(`unlock check failed: ${e.message}`);
  }
};

// ------------------------------------------------------------------ profiles
function renderProfiles() {
  const list = $("profile-list");
  list.innerHTML = "";
  PROFILES.forEach((name, i) => {
    const active = state.info?.profile === i;
    const row = document.createElement("button");
    row.type = "button";
    row.className = "profile-row" + (active ? " active" : "");
    row.disabled = !state.device || active;
    row.innerHTML =
      `<span class="profile-text"><strong>${name}</strong><small>${escapeHtml(t("profileDetails")[i])}</small></span>` +
      (active
        ? `<span class="profile-status"><span class="dot"></span>${t("profileActive")}</span>`
        : `<span class="profile-pick">${t("profilePick")}${icon("chevron")}</span>`);
    row.onclick = async () => {
      try {
        const r = await command(OP.SET_PROFILE, new Uint8Array([i]));
        if (r.status !== 0) throw new Error(statusName(r.status));
        log(`profile -> ${name}; reconnect the controller`, "ok");
        disconnect();
      } catch (e) {
        log(`set profile: ${e.message}`);
      }
    };
    list.append(row);
  });
}
$("factory-reset").onclick = async () => {
  if (
    !(await confirmDialog(
      t("resetConfirmTitle"),
      t("resetConfirmBody"),
      t("resetConfirm"),
    ))
  )
    return;
  try {
    const r = await command(OP.RESET);
    log(`reset status ${statusName(r.status)}`, "ok");
    await refreshCard();
  } catch (e) {
    log(`reset: ${e.message}`);
  }
};

// ------------------------------------------------------------------ dropdowns
function createDropdown(root, options, value, onChange) {
  const btn = root.querySelector(".dropdown-btn");
  const menu = root.querySelector(".dropdown-menu");
  const valueEl = root.querySelector(".dropdown-value");
  let current = value,
    opts = options;
  function render() {
    valueEl.textContent = opts[current] ?? "";
    menu.innerHTML = "";
    opts.forEach((label, i) => {
      const li = document.createElement("li");
      li.setAttribute("role", "option");
      li.setAttribute("aria-selected", String(i === current));
      li.innerHTML = `<span>${escapeHtml(label)}</span>${i === current ? icon("check") : ""}`;
      li.onclick = () => {
        current = i;
        menu.hidden = true;
        btn.setAttribute("aria-expanded", "false");
        render();
        onChange(i);
      };
      menu.append(li);
    });
  }
  btn.onclick = (e) => {
    e.stopPropagation();
    const open = menu.hidden;
    document.querySelectorAll(".dropdown-menu").forEach((m) => {
      m.hidden = true;
    });
    menu.hidden = !open;
    btn.setAttribute("aria-expanded", String(open));
  };
  render();
  return {
    setValue(v) {
      current = v;
      render();
    },
    setOptions(o, v) {
      opts = o;
      if (v != null) current = v;
      render();
    },
  };
}
document.addEventListener("click", () =>
  document.querySelectorAll(".dropdown-menu").forEach((m) => {
    m.hidden = true;
  }),
);
const profileDropdown = createDropdown(
  $("tuning-profile-dd"),
  PROFILES,
  state.tuningProfile,
  (i) => {
    state.tuningProfile = i;
    if (state.device) loadRecord().catch((e) => log(e.message));
  },
);

// ------------------------------------------------------------------ tuning
// Firmware remap order without Assistant (index 16): it is reserved for
// controller gestures, so it is neither remappable nor an output target.
const BUTTON_COUNT = 16;
const SLIDER_DEFS = {
  dzL: { key: KEY.DEADZONE, label: "dzLeft", max: 40, unit: "%" },
  dzR: { key: KEY.RIGHT_DEADZONE, label: "dzRight", max: 40, unit: "%" },
  dzOuter: { key: KEY.OUTER_DEADZONE, label: "dzOuter", max: 30, unit: "%" },
  dzAnti: { key: KEY.ANTI_DEADZONE, label: "dzAnti", max: 40, unit: "%" },
  trigLow: { key: KEY.TRIGGER_LOW, label: "trigLow", max: 99, unit: "%" },
  trigHigh: { key: KEY.TRIGGER_HIGH, label: "trigHigh", max: 100, unit: "%" },
  trigDig: {
    key: KEY.TRIGGER_DIGITAL,
    label: "trigDigital",
    max: 100,
    unit: "%",
  },
  rumble: { key: KEY.RUMBLE, label: "rumble", max: 100, unit: "%" },
  idle: { key: KEY.IDLE, label: "idle", max: 60, unit: " min" },
  idleLinked: {
    key: KEY.IDLE_LINKED,
    label: "idleLinked",
    max: 60,
    unit: " min",
  },
  turboRate: { key: KEY.TURBO_RATE, label: "turboRate", max: 30, unit: " Hz" },
};
const unitText = (u) =>
  u === " Hz"
    ? lang === "ru"
      ? " Гц"
      : " Hz"
    : u === " min"
      ? " " + t("idleUnit")
      : u;
function sliderRow(def) {
  const row = document.createElement("div");
  row.className = "slider-row";
  const id = `slider-${def.key}`;
  row.innerHTML = `<label for="${id}">${t(def.label)}</label><output></output>`;
  const input = document.createElement("input");
  input.type = "range";
  input.id = id;
  input.min = 0;
  input.max = def.max;
  input.dataset.key = def.key;
  input.dataset.unit = def.unit;
  if (def.max <= 4) input.step = 1;
  input.oninput = () => {
    input.style.setProperty("--fill", `${(input.value / def.max) * 100}%`);
    state.record[def.key] = +input.value;
    row.querySelector("output").textContent = input.value + unitText(def.unit);
    onRecordEdited();
  };
  row.append(input);
  return row;
}
function connectedGroup(labelKey, key, optionKeys, extraClass = "") {
  const wrap = document.createElement("div");
  wrap.className = "select-block " + extraClass;
  if (labelKey) wrap.innerHTML = `<span>${t(labelKey)}</span>`;
  const group = document.createElement("div");
  group.className = "connected-group small";
  group.dataset.groupKey = key;
  optionKeys.forEach((optKey, i) => {
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "btn";
    btn.textContent = t(optKey);
    btn.onclick = () => {
      state.record[key] = i;
      syncTuningControls();
      onRecordEdited();
    };
    group.append(btn);
  });
  wrap.append(group);
  return wrap;
}
function card(titleKey, children, headExtra) {
  const el = document.createElement("div");
  el.className = "card";
  if (headExtra) {
    const head = document.createElement("div");
    head.className = "card-head-row";
    head.innerHTML = `<h2>${t(titleKey)}</h2>`;
    head.append(headExtra);
    el.append(head);
  } else {
    el.innerHTML = `<h2>${t(titleKey)}</h2>`;
  }
  children.forEach((c) => el.append(c));
  return el;
}
const pair = (a, b) => {
  const el = document.createElement("div");
  el.className = "slider-pair";
  el.append(sliderRow(SLIDER_DEFS[a]), sliderRow(SLIDER_DEFS[b]));
  return el;
};
function curvePair() {
  const el = document.createElement("div");
  el.className = "curve-pair";
  el.append(
    connectedGroup("curveLeft", KEY.CURVE, [
      "curveLinear",
      "curveSoft",
      "curveAggressive",
    ]),
    connectedGroup("curveRight", KEY.RIGHT_CURVE, [
      "curveLinear",
      "curveSoft",
      "curveAggressive",
    ]),
  );
  return el;
}
const REMAP_GROUPS = [
  ["groupFace", [0, 1, 2, 3]],
  ["groupDpad", [11, 12, 13, 14]],
  ["groupBumpers", [4, 5, 6, 7]],
  ["groupSystem", [8, 9, 10, 15]],
];
const TURBO_ORDER = [0, 1, 2, 3, 4, 5, 6, 7, 11, 12, 13, 14, 8, 9, 10, 15];
function hintEl(key) {
  const el = document.createElement("p");
  el.className = "muted small card-hint";
  el.textContent = t(key);
  return el;
}
function buildTuningControls() {
  const names = t("btnNames");

  // --- sticks
  const sticksHost = $("tuning-sticks");
  sticksHost.innerHTML = "";
  sticksHost.append(
    card("cardSticks", [
      pair("dzL", "dzR"),
      pair("dzOuter", "dzAnti"),
      connectedGroup(
        "dzShape",
        KEY.DEADZONE_SHAPE,
        ["shapeRadial", "shapeAxial"],
        "shape-block",
      ),
      curvePair(),
    ]),
  );
  const flagChip = (label, bit) => {
    const wrap = document.createElement("label");
    wrap.className = "check-chip";
    const input = document.createElement("input");
    input.type = "checkbox";
    input.dataset.flag = bit;
    input.onchange = () => {
      state.record[KEY.STICK_FLAGS] = input.checked
        ? state.record[KEY.STICK_FLAGS] | bit
        : state.record[KEY.STICK_FLAGS] & ~bit;
      onRecordEdited();
    };
    wrap.append(input, document.createTextNode(t(label)));
    return wrap;
  };
  const flagGroup = (titleKey, chips) => {
    const el = document.createElement("div");
    el.className = "flag-group";
    el.innerHTML = `<span>${t(titleKey)}</span>`;
    const row = document.createElement("div");
    row.className = "check-grid";
    chips.forEach((c) => row.append(c));
    el.append(row);
    return el;
  };
  const swapRow = document.createElement("label");
  swapRow.className = "option-row swap-row";
  swapRow.innerHTML = `<span>${t("swapSticks")}</span>`;
  const swapInput = document.createElement("input");
  swapInput.type = "checkbox";
  swapInput.className = "switch";
  swapInput.dataset.flag = 16;
  swapInput.onchange = () => {
    state.record[KEY.STICK_FLAGS] = swapInput.checked
      ? state.record[KEY.STICK_FLAGS] | 16
      : state.record[KEY.STICK_FLAGS] & ~16;
    onRecordEdited();
  };
  swapRow.append(swapInput);
  const flagGroups = document.createElement("div");
  flagGroups.className = "flag-groups";
  flagGroups.append(
    flagGroup("leftStickShort", [
      flagChip("invertLX", 1),
      flagChip("invertLY", 2),
    ]),
    flagGroup("rightStickShort", [
      flagChip("invertRX", 4),
      flagChip("invertRY", 8),
    ]),
  );
  sticksHost.append(card("cardStickOptions", [flagGroups, swapRow]));

  // --- triggers
  const trigHost = $("tuning-triggers");
  trigHost.innerHTML = "";
  const divider = document.createElement("div");
  divider.className = "option-divider";
  trigHost.append(
    card("cardTriggers", [
      hintEl("trigRangeHint"),
      pair("trigLow", "trigHigh"),
      divider,
      sliderRow(SLIDER_DEFS.trigDig),
      hintEl("trigDigitalHint"),
    ]),
  );

  // --- buttons: remap + turbo
  const btnHost = $("tuning-buttons");
  btnHost.innerHTML = "";
  const remapHead = document.createElement("div");
  remapHead.className = "row remap-head-actions";
  remapHead.innerHTML = `<span class="remap-count" id="remap-count"></span>`;
  const remapReset = document.createElement("button");
  remapReset.type = "button";
  remapReset.className = "btn text";
  remapReset.id = "remap-reset";
  remapReset.textContent = t("remapReset");
  remapReset.onclick = () => {
    for (let i = 0; i < BUTTON_COUNT; i++) state.record[KEY.REMAP + i] = i;
    syncTuningControls();
    onRecordEdited();
  };
  remapHead.append(remapReset);
  const remapGroups = document.createElement("div");
  remapGroups.className = "remap-groups";
  for (const [titleKey, indexes] of REMAP_GROUPS) {
    const group = document.createElement("div");
    group.className = "remap-group";
    group.innerHTML = `<h3>${t(titleKey)}</h3>`;
    for (const i of indexes) {
      const item = document.createElement("div");
      item.className = "remap-row";
      item.innerHTML = `<span class="remap-src${"↑↓←→".includes(names[i]) ? " arrow-label" : ""}">${escapeHtml(names[i])}</span>
        <span class="remap-arrow">→</span>
        <div class="dropdown"><button class="dropdown-btn" type="button" aria-haspopup="listbox" aria-expanded="false">
        <span class="dropdown-value"></span><span class="dropdown-chevron">${icon("chevron-down")}</span></button>
        <ul class="dropdown-menu" role="listbox" hidden></ul></div>
        <button class="remap-clear" type="button" aria-label="×" hidden>×</button>`;
      const dd = createDropdown(
        item.querySelector(".dropdown"),
        names,
        state.record[KEY.REMAP + i],
        (v) => {
          state.record[KEY.REMAP + i] = v;
          syncTuningControls();
          onRecordEdited();
        },
      );
      item.dataset.remapIndex = i;
      item._dropdown = dd;
      item.querySelector(".remap-clear").onclick = () => {
        state.record[KEY.REMAP + i] = i;
        syncTuningControls();
        onRecordEdited();
      };
      group.append(item);
    }
    remapGroups.append(group);
  }
  btnHost.append(card("cardRemap", [remapGroups], remapHead));

  const turboGrid = document.createElement("div");
  turboGrid.className = "turbo-grid";
  for (const i of TURBO_ORDER) {
    const wrap = document.createElement("label");
    wrap.className = "turbo-chip";
    const input = document.createElement("input");
    input.type = "checkbox";
    input.dataset.turbo = i;
    input.onchange = () => {
      const byte = KEY.TURBO + (i >> 3),
        bit = 1 << (i & 7);
      state.record[byte] = input.checked
        ? state.record[byte] | bit
        : state.record[byte] & ~bit;
      onRecordEdited();
    };
    const chipLabel = document.createElement("span");
    if ("↑↓←→".includes(names[i])) chipLabel.className = "arrow-label";
    chipLabel.textContent = names[i];
    wrap.append(input, chipLabel);
    turboGrid.append(wrap);
  }
  const turboRateRow = sliderRow(SLIDER_DEFS.turboRate);
  turboRateRow.classList.add("turbo-rate");
  const turboLabel = document.createElement("div");
  turboLabel.className = "select-block";
  turboLabel.innerHTML = `<span>${t("turboButtons")}</span>`;
  btnHost.append(
    card("cardTurbo", [
      hintEl("turboHint"),
      turboRateRow,
      turboLabel,
      turboGrid,
    ]),
  );

  const socdMode = hintEl("socdMode0");
  socdMode.id = "socd-mode-hint";
  const socdCard = card("cardSocd", [
    hintEl("socdHint"),
    connectedGroup(null, KEY.SOCD, [
      "socdOff",
      "socdNeutral",
      "socdLast",
      "socdUp",
    ]),
    socdMode,
  ]);
  socdCard.id = "socd-card";
  socdCard.hidden = !supports(CAP.TUNING_V2);
  btnHost.append(socdCard);

  // --- power: rumble + LED, sleep sliders go to the options card in HTML
  const powerHost = $("tuning-power");
  powerHost.innerHTML = "";
  const rumbleRow = sliderRow(SLIDER_DEFS.rumble);
  const rumbleCheck = document.createElement("button");
  rumbleCheck.type = "button";
  rumbleCheck.className = "btn tonal small-btn rumble-check-btn";
  rumbleCheck.textContent = t("rumbleCheck");
  rumbleCheck.onclick = async () => {
    try {
      await testRumbleWebHid([0, 1], 500);
      log("rumble test sent");
    } catch (e) {
      log(`rumble: ${e.message}`);
    }
  };
  rumbleRow.querySelector("output").after(rumbleCheck);
  rumbleRow.classList.add("rumble-row");
  const ledGroup = document.createElement("div");
  ledGroup.className = "select-block shape-block";
  ledGroup.innerHTML = `<span>${t("led")}</span>`;
  const ledSeg = document.createElement("div");
  ledSeg.className = "connected-group small led-group";
  ledSeg.dataset.groupKey = KEY.LED;
  [t("ledOff"), "1", "2", "3", "4"].forEach((label, i) => {
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "btn";
    btn.textContent = label;
    btn.onclick = () => {
      state.record[KEY.LED] = i;
      syncTuningControls();
      onRecordEdited();
    };
    ledSeg.append(btn);
  });
  ledGroup.append(ledSeg);
  powerHost.append(card("cardResponse", [rumbleRow, ledGroup]));

  const sleepHost = $("tuning-power-sliders");
  sleepHost.innerHTML = "";
  sleepHost.append(
    sliderRow(SLIDER_DEFS.idle),
    sliderRow(SLIDER_DEFS.idleLinked),
  );
  syncTuningAvailability();
}
function syncTuningControls() {
  document
    .querySelectorAll("#tab-tuning input[type=range]")
    .forEach((input) => {
      input.value = state.record[+input.dataset.key];
      input.style.setProperty("--fill", `${(input.value / input.max) * 100}%`);
      input.closest(".slider-row").querySelector("output").textContent =
        input.value + unitText(input.dataset.unit);
    });
  document.querySelectorAll("[data-group-key]").forEach((group) => {
    const key = +group.dataset.groupKey;
    [...group.children].forEach((btn, i) =>
      btn.setAttribute("aria-pressed", String(state.record[key] === i)),
    );
  });
  document.querySelectorAll("[data-flag]").forEach((input) => {
    input.checked = (state.record[KEY.STICK_FLAGS] & +input.dataset.flag) !== 0;
  });
  document.querySelectorAll("[data-turbo]").forEach((input) => {
    const i = +input.dataset.turbo;
    input.checked = (state.record[KEY.TURBO + (i >> 3)] & (1 << (i & 7))) !== 0;
  });
  let remapChanged = 0;
  document.querySelectorAll("[data-remap-index]").forEach((item) => {
    const i = +item.dataset.remapIndex;
    const changed = state.record[KEY.REMAP + i] !== i;
    if (changed) remapChanged++;
    item.classList.toggle("changed", changed);
    item.querySelector(".remap-clear").hidden = !changed;
    item._dropdown.setValue(state.record[KEY.REMAP + i]);
  });
  const socdHint = $("socd-mode-hint");
  if (socdHint) socdHint.textContent = t(`socdMode${state.record[KEY.SOCD]}`);
  const count = $("remap-count");
  if (count) count.textContent = `${t("remapChanged")}: ${remapChanged}`;
  const reset = $("remap-reset");
  if (reset) reset.disabled = remapChanged === 0;
  drawPreview();
  updateSaveBar();
}
function onRecordEdited() {
  drawPreview();
  updateSaveBar();
}
function recordDirty() {
  return state.record.some((v, i) => v !== state.savedRecord[i]);
}
function updateSaveBar() {
  const dirty = recordDirty() || state.calibrationDirty;
  $("save-bar").hidden = !dirty || state.tab !== "tuning";
  $("tuning-dirty").hidden = !dirty;
  // Calibration has nothing to revert/apply in the tuning record: only
  // the flash save matters, so hide those two buttons in that case.
  $("tuning-revert").hidden = !recordDirty();
  $("tuning-apply").hidden = !recordDirty();
}
const calibAutosaves = () => supports(CAP.CALIBRATION_AUTOSAVE);
function renderCalibStatus() {
  const el = $("calib-status");
  if (el)
    el.textContent = state.calibStatus
      ? t(state.calibStatus)
      : t(calibAutosaves() ? "calibAutoHint" : "calibManualHint");
}
function setCalibStatus(key) {
  state.calibStatus = key;
  renderCalibStatus();
}
// New firmware persists calibration itself; only older firmware needs the
// manual Save to flash bar, so the toast/status say which one happened.
function calibrationDone(autoKey, manualKey) {
  if (calibAutosaves()) {
    state.calibrationDirty = false;
    setCalibStatus(autoKey);
    toast(t(autoKey));
  } else {
    state.calibrationDirty = true;
    setCalibStatus(manualKey);
    toast(t(manualKey));
  }
  updateSaveBar();
}

// preview: stick circles, response curve, trigger range
function curveValue(curve, x) {
  if (curve === 1) return x * x * (3 - 2 * x) * 0.7 + x * 0.3; // soft
  if (curve === 2) return Math.min(1, x * 1.35) ** 0.75; // aggressive
  return x; // linear
}
function drawStickPreview(svg, dz) {
  const r = state.record;
  const outer = 54,
    cx = 60,
    cy = 60;
  const dzR = (outer * dz) / 50,
    outerR = outer * (1 - r[KEY.OUTER_DEADZONE] / 100);
  const antiR = (outer * r[KEY.ANTI_DEADZONE]) / 100;
  const axial = r[KEY.DEADZONE_SHAPE] === 1;
  const dzShape = axial
    ? `<rect x="${cx - dzR}" y="${cy - dzR}" width="${dzR * 2}" height="${dzR * 2}" rx="4"/>`
    : `<circle cx="${cx}" cy="${cy}" r="${dzR}"/>`;
  svg.innerHTML = `
    <circle cx="${cx}" cy="${cy}" r="${outer}" fill="var(--surface-container)"/>
    <circle cx="${cx}" cy="${cy}" r="${outerR}" fill="none" stroke="var(--outline-variant)" stroke-width="1.5"/>
    <g fill="var(--error-container)" stroke="var(--error)" stroke-width="1">${dzShape}</g>
    ${antiR > 1 ? `<circle cx="${cx}" cy="${cy}" r="${antiR}" fill="none" stroke="var(--warning)" stroke-width="1.5" stroke-dasharray="3 3"/>` : ""}
    <path d="M${cx - outer} ${cy}H${cx + outer}M${cx} ${cy - outer}V${cy + outer}" stroke="var(--outline-variant)" stroke-width="1"/>
    <circle cx="${cx}" cy="${cy}" r="4" fill="var(--primary)"/>`;
}
function drawPreview() {
  const r = state.record;
  drawStickPreview($("preview-l"), r[KEY.DEADZONE]);
  drawStickPreview($("preview-r"), r[KEY.RIGHT_DEADZONE]);
  const W = 260,
    H = 150,
    pad = 14;
  const path = (curve) => {
    let d = "";
    for (let i = 0; i <= 24; i++) {
      const x = i / 24,
        y = curveValue(curve, x);
      d += `${i ? "L" : "M"}${(pad + x * (W - pad * 2)).toFixed(1)} ${(H - pad - y * (H - pad * 2)).toFixed(1)}`;
    }
    return d;
  };
  $("preview-curve").innerHTML = `
    <path d="M${pad} ${pad}V${H - pad}H${W - pad}" fill="none" stroke="var(--outline-variant)"/>
    <path d="M${pad} ${H - pad}L${W - pad} ${pad}" fill="none" stroke="var(--outline-variant)" stroke-dasharray="3 4"/>
    <path d="${path(r[KEY.RIGHT_CURVE])}" fill="none" stroke="var(--on-surface-variant)" stroke-width="2"/>
    <path d="${path(r[KEY.CURVE])}" fill="none" stroke="var(--primary)" stroke-width="2.5"/>`;
  const range = document.querySelector("#preview-trigger .trigger-range");
  range.style.left = `${r[KEY.TRIGGER_LOW]}%`;
  range.style.width = `${Math.max(0, r[KEY.TRIGGER_HIGH] - r[KEY.TRIGGER_LOW])}%`;
  document.querySelector("#preview-trigger .trigger-digital").style.left =
    `${r[KEY.TRIGGER_DIGITAL]}%`;
  $("preview-trigger-label").textContent =
    `${r[KEY.TRIGGER_LOW]}% – ${r[KEY.TRIGGER_HIGH]}% · ${r[KEY.TRIGGER_DIGITAL]}%`;
}

async function loadRecord() {
  const profile = state.tuningProfile;
  if (!supports(CAP.RECORD))
    throw new Error("firmware does not expose profile records (CAP_RECORD)");
  const parsed = parseRecord(
    await checked(OP.GET_PROFILE_RECORD, new Uint8Array([profile])),
  );
  if (!parsed) throw new Error("invalid record reply");
  state.record = parsed.record;
  state.savedRecord = new Uint8Array(parsed.record);
  syncTuningControls();
  log(`tuning loaded for ${PROFILES[profile]}`, "ok");
}
document.querySelectorAll("[data-subtab]").forEach((btn) => {
  btn.onclick = () => {
    document
      .querySelectorAll("[data-subtab]")
      .forEach((b) => b.setAttribute("aria-selected", String(b === btn)));
    document.querySelectorAll("[data-subpanel]").forEach((panel) => {
      panel.hidden = panel.dataset.subpanel !== btn.dataset.subtab;
    });
  };
});
$("tuning-code-open").onclick = () => {
  $("tuning-share-out").value = exportRecord(state.record);
  $("code-dialog").hidden = false;
};
$("code-dialog-close").onclick = () => {
  $("code-dialog").hidden = true;
};
$("code-dialog").onclick = (e) => {
  if (e.target === e.currentTarget) $("code-dialog").hidden = true;
};
$("tuning-load").onclick = () =>
  loadRecord().catch((e) => log(`tuning load: ${e.message}`));
$("tuning-defaults").onclick = () => {
  state.record = new Uint8Array(DEFAULT_RECORD);
  syncTuningControls();
  onRecordEdited();
};
$("tuning-revert").onclick = () => {
  state.record = new Uint8Array(state.savedRecord);
  syncTuningControls();
};
$("tuning-apply").onclick = async () => {
  try {
    if (!recordValid(state.record))
      throw new Error("record is out of range (check trigger low < high)");
    const parsed = parseRecord(
      await checked(
        OP.SET_PROFILE_RECORD,
        recordWrite(state.tuningProfile, 0, state.record),
      ),
    );
    if (!parsed) throw new Error("invalid record reply");
    state.record = parsed.record;
    state.savedRecord = new Uint8Array(parsed.record);
    syncTuningControls();
    log(`tuning applied to ${PROFILES[state.tuningProfile]}`, "ok");
    toast(t("appliedToast"));
    return true;
  } catch (e) {
    log(`tuning apply: ${e.message}`);
    return false;
  }
};
$("tuning-save").onclick = async () => {
  try {
    if (recordDirty() && !(await $("tuning-apply").onclick()))
      throw new Error("apply failed");
    const r = await command(OP.SAVE, new Uint8Array(0), { taggedSave: true });
    if (r.status !== 0) throw new Error(statusName(r.status));
    if (state.calibrationDirty) setCalibStatus("calibSaved");
    state.calibrationDirty = false;
    updateSaveBar();
    log(`save status ${statusName(r.status)}`, "ok");
    toast(t("savedToast"));
  } catch (e) {
    log(`save: ${e.message}`);
    toast(t("saveFailed"));
  }
};
$("tuning-export").onclick = async () => {
  $("tuning-share-out").value = exportRecord(state.record);
  try {
    await navigator.clipboard.writeText($("tuning-share-out").value);
    toast(t("logCopied"));
  } catch {
    $("tuning-share-out").select();
  }
};
$("tuning-import").onclick = () => {
  const record = importRecord($("tuning-share").value);
  if (!record) {
    log("import: invalid share code");
    return;
  }
  state.record = record;
  syncTuningControls();
  onRecordEdited();
  log("tuning imported (not applied yet)", "warn");
  $("code-dialog").hidden = true;
};
const calibrate = (step) => async () => {
  try {
    // Firmware protocol: center calibration is OP.CALIBRATE with an empty
    // payload; steps 1-5 (range/reset) carry one byte.
    const payload = await checked(
      OP.CALIBRATE,
      step === 0 ? new Uint8Array(0) : new Uint8Array([step]),
    );
    log(`calibrate step ${step} -> ${payload[0] ?? 0}`, "ok");
    return true;
  } catch (e) {
    // Graceful fallbacks for firmware/web version skew: center also as
    // [0], and a reset the firmware does not know (step 5) degrades to
    // forgetting the range (step 4), which older firmware supports.
    try {
      if (step === 0 && e.message === "BAD_ARG") {
        await checked(OP.CALIBRATE, new Uint8Array([0]));
        log("calibrate step 0 -> ok (fallback [0])", "ok");
        return true;
      }
      if (step === 5 && e.message === "BAD_ARG") {
        await checked(OP.CALIBRATE, new Uint8Array([4]));
        log(
          "calibrate step 5 -> BAD_ARG, fell back to step 4 (range only)",
          "warn",
        );
        toast(t("calibResetRangeOnly"));
        return "fallback";
      }
    } catch {
      /* fall through to the original error */
    }
    log(`calibrate step ${step}: ${e.message}`);
    toast(t("calibFailed"));
    return false;
  }
};
$("calibrate-btn").onclick = async () => {
  if (!(await calibrate(0)())) return;
  // Sampling runs on the controller; wait for telemetry to confirm the
  // center landed (and, on new firmware, was saved) before claiming done.
  setCalibStatus("calibCenterRunning");
  $("calibrate-btn").disabled = true;
  try {
    let sawSampling = false;
    for (let i = 0; i < 40; i++) {
      await new Promise((r) => setTimeout(r, 250));
      const payload = await checked(OP.TELEMETRY).catch(() => null);
      const tel = payload && parseTelemetry(payload);
      if (tel?.calibration === 1) sawSampling = true;
      // calibration 2 alone may be the previous center; trust it only
      // after sampling was seen, or once sampling surely had time to run.
      if (tel?.calibration === 2 && (sawSampling || i >= 6)) break;
      if (i === 39) throw new Error("center calibration timed out");
    }
    calibrationDone("calibCenterDone", "calibCenterManual");
  } catch (e) {
    log(`calibrate center: ${e.message}`);
    setCalibStatus("calibFailed");
    toast(t("calibFailed"));
  }
  $("calibrate-btn").disabled = !state.device;
};
const setRangeActive = (active) => {
  $("calibration-idle").hidden = active;
  $("calibration-active").hidden = !active;
  $("calibrate-btn").disabled = active || !state.device;
  $("calibration-reset").disabled = active || !state.device;
};
$("range-start").onclick = async () => {
  if (await calibrate(1)()) setRangeActive(true);
};
$("range-finish").onclick = async () => {
  if (await calibrate(2)()) {
    setRangeActive(false);
    calibrationDone("calibRangeDone", "calibRangeManual");
  }
};
$("range-cancel").onclick = async () => {
  await calibrate(3)();
  setRangeActive(false);
};
$("calibration-reset").onclick = async () => {
  if (await calibrate(5)())
    calibrationDone("calibResetDone", "calibResetManual");
};
for (const [id, bit] of [
  ["opt-battery", OPTION.BATTERY_ALERT],
  ["opt-debug", OPTION.DEBUG],
  ["opt-audio", OPTION.AUDIO_RUMBLE],
  ["opt-lock", OPTION.TOURNAMENT_LOCK],
]) {
  $(id).onchange = async (e) => {
    try {
      await checked(
        OP.SET_OPTIONS,
        new Uint8Array([bit, e.target.checked ? bit : 0]),
      );
      log(`option ${bit} -> ${e.target.checked}`);
      if (bit === OPTION.TOURNAMENT_LOCK) {
        $("opt-lock-hint").textContent = t(
          e.target.checked ? "optLockOnHint" : "optLockHint",
        );
      }
    } catch (err) {
      log(`options: ${err.message}`);
      e.target.checked = !e.target.checked;
    }
  };
}

// ------------------------------------------------------------------ input test
const GRID_BUTTONS = [
  ["A", 0],
  ["B", 1],
  ["X", 2],
  ["Y", 3],
  ["LB", 4],
  ["RB", 5],
  ["L3", 10],
  ["R3", 11],
  ["Start", 9],
  ["Back", 8],
  ["Guide", 16],
  ["Capture", 17],
  ["up", 12],
  ["down", 13],
  ["left", 14],
  ["right", 15],
  null,
  null,
];
const SVG_BUTTONS = {
  0: "btn-a",
  1: "btn-b",
  2: "btn-x",
  3: "btn-y",
  4: "btn-lb",
  5: "btn-rb",
  8: "btn-back",
  9: "btn-start",
  12: "btn-up",
  13: "btn-down",
  14: "btn-left",
  15: "btn-right",
  16: "btn-guide",
  17: "btn-capture",
};
function renderButtonsGrid() {
  const grid = $("buttons-grid");
  grid.innerHTML = "";
  const names = { up: "↑", down: "↓", left: "←", right: "→" };
  GRID_BUTTONS.forEach((entry) => {
    const el = document.createElement("span");
    el.className = "pad-btn";
    if (entry) {
      el.textContent = names[entry[0]] || entry[0];
      el.dataset.padIndex = entry[1];
    } else el.classList.add("empty");
    grid.append(el);
  });
}
let gamepadRaf = null;

// Diagnostics are measured from what the browser exposes; battery,
// profile and firmware come from WebHID telemetry when connected.
const DIAG_BUTTONS = [
  ["A", 0],
  ["B", 1],
  ["X", 2],
  ["Y", 3],
  ["LB", 4],
  ["RB", 5],
  ["LT", 6],
  ["RT", 7],
  ["Back", 8],
  ["Start", 9],
  ["L3", 10],
  ["R3", 11],
  ["↑", 12],
  ["↓", 13],
  ["←", 14],
  ["→", 15],
  ["Guide", 16],
  ["Capture", 17],
];
const diag = {
  pad: null,
  seen: new Set(),
  drift: null,
  driftSamples: null,
  hostLog: null,
  maxTravel: { lt: 0, rt: 0, l: 0, r: 0 },
  lastStamp: null,
  // Latency samples: {at, interval, age} from Gamepad timestamp changes
  // observed in the rAF loop, plus direct WebHID report intervals for the
  // Switch Pro fallback (those arrive as events, not capped by rAF).
  samples: [],
  hidSamples: [],
  hidLast: null,
  padId: null,
};
const fmtMs = (v) => v.toFixed(1).replace(".", lang === "ru" ? "," : ".");
function diagLatencyStats() {
  const now = performance.now();
  diag.samples = diag.samples.filter((x) => now - x.at <= 4000);
  diag.hidSamples = diag.hidSamples.filter((x) => now - x.at <= 4000);
  const useHid = diag.pad?.mapping === "webhid" && diag.hidSamples.length >= 10;
  const intervals = (useHid ? diag.hidSamples : diag.samples).map(
    (x) => x.interval,
  );
  const ages = diag.samples.map((x) => x.age);
  if (intervals.length < 10 || ages.length < 10) return null;
  const stat = (values) => {
    const sorted = [...values].sort((a, b) => a - b);
    const at = (q) =>
      sorted[Math.min(sorted.length - 1, Math.floor((sorted.length - 1) * q))];
    return { median: at(0.5), p95: at(0.95) };
  };
  const interval = stat(intervals),
    age = stat(ages);
  return {
    source: useHid ? "webhid" : "gamepad",
    samples: intervals.length,
    rateHz: 1000 / interval.median,
    intervalMedianMs: interval.median,
    intervalP95Ms: interval.p95,
    ageMedianMs: age.median,
    ageP95Ms: age.p95,
    // An input lands uniformly between reports, so it waits half an
    // interval on average before a report carries it; the data is then
    // age-old when the browser frame reads it. The physical press moment
    // is not visible to the browser, so this is an estimate, not a
    // button-to-photon measurement.
    estimateMs: age.median + interval.median / 2,
  };
}
function diagExpected() {
  // Assistant is not part of the test: it is reserved for gestures and
  // most profiles do not report it at all. Count only what the pad
  // actually reports, otherwise the checklist can never reach full.
  const n = diag.pad?.buttons?.length;
  return DIAG_BUTTONS.filter(([, i]) => !n || i < n);
}
function renderDiagChecklist() {
  const expected = diagExpected();
  const done = expected.filter(([, i]) => diag.seen.has(i)).length;
  $("diag-checklist-count").textContent = `${done} / ${expected.length}`;
  $("diag-checklist-bar").style.width =
    `${expected.length ? (done / expected.length) * 100 : 0}%`;
  document
    .querySelectorAll("#buttons-grid .pad-btn[data-pad-index]")
    .forEach((el) => {
      el.classList.toggle("checked", diag.seen.has(+el.dataset.padIndex));
      el.classList.toggle(
        "unavailable",
        !!diag.pad && +el.dataset.padIndex >= diag.pad.buttons.length,
      );
    });
  $("lt-checked").hidden = !diag.seen.has(6);
  $("rt-checked").hidden = !diag.seen.has(7);
}
function diagReport() {
  const pad = diag.pad;
  return {
    generatedAt: new Date().toISOString(),
    controller: pad ? pad.id : null,
    mapping: pad?.mapping || null,
    axes: pad?.axes?.length ?? null,
    buttons: pad?.buttons?.length ?? null,
    vibrationActuator: pad?.vibrationActuator?.type || null,
    batteryPercent: state.battery,
    profile: state.info
      ? PROFILES[state.info.profile] || state.info.profile
      : null,
    firmware: state.build?.id || null,
    dataUpdatesPerSecond: Math.round(diagLatencyStats()?.rateHz || 0),
    latency: (() => {
      const st = diagLatencyStats();
      if (!st) return null;
      const round = (v) => Math.round(v * 10) / 10;
      return {
        source: st.source,
        samples: st.samples,
        reportIntervalMedianMs: round(st.intervalMedianMs),
        reportIntervalP95Ms: round(st.intervalP95Ms),
        dataAgeMedianMs: round(st.ageMedianMs),
        dataAgeP95Ms: round(st.ageP95Ms),
        estimateMs: round(st.estimateMs),
        note: "Estimate is half the report interval plus data age at the browser frame; the physical button press is not visible to the browser, and Gamepad API updates are capped by display refresh",
      };
    })(),
    maxTravel: diag.maxTravel,
    drift: diag.drift,
    buttonsChecked: diagExpected()
      .filter(([, i]) => diag.seen.has(i))
      .map(([n]) => n),
    buttonsMissing: diagExpected()
      .filter(([, i]) => !diag.seen.has(i))
      .map(([n]) => n),
    hostLog: diag.hostLog,
  };
}
function renderDiagInfo() {
  const host = $("diag-info");
  if (!host) return;
  const pad = diag.pad;
  $("diag-usb-note").hidden = !!state.device;
  const rows = [];
  if (state.device) {
    rows.push(
      [
        t("diagBattery"),
        state.battery != null ? `${state.battery}%` : t("diagUnavailable"),
      ],
      [
        t("diagProfile"),
        state.info
          ? PROFILES[state.info.profile] || `#${state.info.profile}`
          : t("diagUnavailable"),
      ],
      [t("diagFirmware"), state.build?.id || t("diagUnavailable")],
    );
  }
  rows.push(
    [
      t("diagMapping"),
      !pad
        ? t("diagUnavailable")
        : pad.mapping === "standard"
          ? t("diagMappingStandard")
          : pad.mapping === "webhid"
            ? "WebHID"
            : pad.mapping || t("diagUnavailable"),
    ],
    [
      t("diagAxesButtons"),
      pad
        ? `${pad.axes.length} ${t("diagAxesWord")} · ${pad.buttons.length} ${t("diagButtonsWord")}`
        : t("diagUnavailable"),
    ],
    [
      t("diagActuator"),
      pad?.vibrationActuator?.type === "dual-rumble"
        ? t("diagMotors")
        : pad?.vibrationActuator?.type ||
          (state.device ? "WebHID" : t("diagNoMotors")),
    ],
    ...(() => {
      if (!pad)
        return [
          [t("diagUpdateRate"), t("diagUnavailable")],
          [t("diagLatencyEstimate"), t("diagUnavailable")],
        ];
      const st = diagLatencyStats();
      if (!st)
        return [
          [t("diagUpdateRate"), t("diagMeasuring")],
          [t("diagLatencyEstimate"), t("diagMeasuring")],
        ];
      const pair = (median, p95) =>
        `${t("diagMedian")} ${fmtMs(median)} ${t("diagMs")} · p95 ${fmtMs(p95)} ${t("diagMs")}`;
      return [
        [t("diagUpdateRate"), `~${Math.round(st.rateHz)} ${t("diagHz")}`],
        [t("diagReportInterval"), pair(st.intervalMedianMs, st.intervalP95Ms)],
        [t("diagDataAge"), pair(st.ageMedianMs, st.ageP95Ms)],
        [t("diagLatencyEstimate"), `~${fmtMs(st.estimateMs)} ${t("diagMs")}`],
      ];
    })(),
    [
      t("diagMaxTravel"),
      `LT ${Math.round(diag.maxTravel.lt * 100)}% · RT ${Math.round(diag.maxTravel.rt * 100)}% · L ${diag.maxTravel.l.toFixed(2)} · R ${diag.maxTravel.r.toFixed(2)}`,
    ],
  );
  if (diag.hostLog) {
    rows.push([
      t("diagHostLogRead"),
      `${diag.hostLog.entries.length} · out ${diag.hostLog.out} · bad ${diag.hostLog.bad}`,
    ]);
  }
  host.innerHTML = rows
    .map(
      ([k, v]) =>
        `<div><dt>${escapeHtml(k)}</dt><dd>${escapeHtml(String(v))}</dd></div>`,
    )
    .join("");
}
let rumbleTimer = null;
function setRumbleActive(btn) {
  for (const id of ["diag-rumble-weak", "diag-rumble-strong"])
    $(id).classList.toggle("rumble-active", $(id) === btn);
  $("diag-rumble-stop").disabled = !btn;
  clearTimeout(rumbleTimer);
  if (btn) rumbleTimer = setTimeout(() => setRumbleActive(null), 700);
}
async function diagRumble(motors, strong, weak, btn) {
  const status = $("diag-rumble-status");
  const actuator = diag.pad?.vibrationActuator;
  try {
    // WebHID first when connected: it works in every profile, while the
    // Gamepad actuator is absent for the Switch Pro WebHID pad and may be
    // frozen when Chromium's Nintendo init never completed.
    if (state.device && supports(CAP.RUMBLE)) {
      setRumbleActive(btn);
      await testRumbleWebHid(motors, 700);
      status.textContent = t("diagRumbleViaWebHid");
    } else if (actuator?.playEffect) {
      setRumbleActive(btn);
      await actuator.playEffect("dual-rumble", {
        duration: 700,
        strongMagnitude: strong,
        weakMagnitude: weak,
      });
      status.textContent = t("diagRumbleViaGamepad");
    } else {
      status.textContent = t("diagRumbleUnavailable");
    }
  } catch (e) {
    setRumbleActive(null);
    status.textContent = e.message;
  }
}
$("diag-rumble-weak").onclick = (e) =>
  diagRumble([0], 0.15, 0.6, e.currentTarget);
$("diag-rumble-strong").onclick = (e) =>
  diagRumble([0, 1], 1, 0.7, e.currentTarget);
$("diag-rumble-stop").onclick = async () => {
  stopRumbleRepeat();
  try {
    await diag.pad?.vibrationActuator?.reset?.();
  } catch {
    /* ignore */
  }
  setRumbleActive(null);
  $("diag-rumble-status").textContent = t("diagRumbleStopped");
};
// Host packet log (OP.HOST_LOG): what the host sent the controller,
// read page by page over the vendor channel. Checked after trying
// rumble in Steam, where Switch Pro vibration may never arrive.
function hostLogOutput(text) {
  const el = $("diag-hostlog-output");
  el.hidden = false;
  el.textContent = text;
}
function hostLogReport(result) {
  return {
    total: result.total,
    out: result.out,
    bad: result.bad,
    entries: result.entries.map((e) => ({
      seq: e.seq,
      repeats: e.repeats,
      transport: HOST_LOG_TRANSPORTS[e.transport] ?? e.transport,
      profile: HOST_LOG_PROFILES[e.profile] ?? e.profile,
      result: HOST_LOG_RESULTS[e.result] ?? e.result,
      len: e.len,
      bytes: formatHostLogBytes(e.bytes),
    })),
  };
}
function hostLogGate() {
  if (!state.device) {
    hostLogOutput(t("diagHostLogNeedUsb"));
    return false;
  }
  if (!supports(CAP.HOST_LOG)) {
    hostLogOutput(t("diagHostLogNeedFirmware"));
    log("host log: firmware has no CAP_HOST_LOG", "warn");
    return false;
  }
  return true;
}
function hostLogFailed(e) {
  hostLogOutput(`${t("diagHostLogNeedFirmware")} (${e.message})`);
  log(`host log: ${e.message}`);
}
async function hostLogBusy(run) {
  const buttons = [$("diag-hostlog-read"), $("diag-hostlog-clear")];
  buttons.forEach((b) => {
    b.disabled = true;
  });
  try {
    await run();
  } finally {
    buttons.forEach((b) => {
      b.disabled = false;
    });
  }
}
$("diag-hostlog-read").onclick = () =>
  hostLogBusy(async () => {
    if (!hostLogGate()) return;
    hostLogOutput(t("diagHostLogReading"));
    try {
      const entries = [];
      let start = 0,
        total = 0,
        out = 0,
        bad = 0;
      for (let pages = 0; ; pages++) {
        if (pages > 300) throw new Error("host log has too many pages");
        let page = null;
        for (let attempt = 0; attempt < 3 && !page; attempt++) {
          const parsed = parseHostLogPage(
            await checked(OP.HOST_LOG, new Uint8Array([start])),
          );
          if (!parsed) throw new Error("bad host log page");
          // An untagged reply can be a stale previous page; re-ask.
          if (parsed.start === start) page = parsed;
        }
        if (!page) throw new Error(`host log page start mismatch at ${start}`);
        ({ total, out, bad } = page);
        entries.push(...page.entries);
        start += page.count;
        if (start >= total) break;
        if (!page.count)
          throw new Error(`host log stopped at ${start} of ${total}`);
      }
      const result = { total, out, bad, entries };
      diag.hostLog = hostLogReport(result);
      const text = formatHostLog(result);
      hostLogOutput(
        entries.length ? text : `${text}\n${t("diagHostLogEmpty")}`,
      );
      for (const line of text.split("\n")) log(line, "info");
      renderDiagInfo();
    } catch (e) {
      hostLogFailed(e);
    }
  });
$("diag-hostlog-clear").onclick = () =>
  hostLogBusy(async () => {
    if (!hostLogGate()) return;
    try {
      const page = parseHostLogPage(
        await checked(OP.HOST_LOG, new Uint8Array([HOST_LOG_CLEAR])),
      );
      diag.hostLog = page
        ? hostLogReport({
            total: page.total,
            out: page.out,
            bad: page.bad,
            entries: page.entries,
          })
        : { total: 0, out: 0, bad: 0, entries: [] };
      hostLogOutput(t("diagHostLogCleared"));
      log("host log cleared", "ok");
      renderDiagInfo();
    } catch (e) {
      hostLogFailed(e);
    }
  });
$("diag-drift-start").onclick = () => {
  if (!diag.pad) {
    $("diag-drift-result").textContent = t("diagDriftNeedPad");
    return;
  }
  diag.driftSamples = [];
  $("diag-drift-start").disabled = true;
  $("diag-drift-result").textContent = t("diagDriftMeasuring");
  const bar = $("diag-drift-progress");
  bar.hidden = false;
  const fill = bar.querySelector("i");
  fill.style.transition = "none";
  fill.style.width = "0%";
  requestAnimationFrame(() => {
    fill.style.transition = "width 3s linear";
    fill.style.width = "100%";
  });
  setTimeout(() => {
    const samples = diag.driftSamples || [];
    diag.driftSamples = null;
    $("diag-drift-start").disabled = false;
    $("diag-drift-progress").hidden = true;
    if (!samples.length) {
      $("diag-drift-result").textContent = t("diagDriftNeedPad");
      return;
    }
    const stat = (idx) => {
      const xs = samples.map((a) => a[idx]),
        ys = samples.map((a) => a[idx + 1]);
      const mx = xs.reduce((a, b) => a + b, 0) / xs.length;
      const my = ys.reduce((a, b) => a + b, 0) / ys.length;
      const offset = Math.hypot(mx, my);
      const peak = Math.max(
        ...samples.map((a) => Math.hypot(a[idx], a[idx + 1])),
      );
      const verdict =
        offset < 0.03
          ? t("diagDriftOk")
          : offset < 0.08
            ? t("diagDriftWarn")
            : t("diagDriftBad");
      return {
        meanX: +mx.toFixed(3),
        meanY: +my.toFixed(3),
        offset: +offset.toFixed(3),
        peak: +peak.toFixed(3),
        verdict,
      };
    };
    diag.drift = { left: stat(0), right: stat(2), samples: samples.length };
    $("diag-drift-result").textContent =
      `L: ${diag.drift.left.offset.toFixed(2)} · R: ${diag.drift.right.offset.toFixed(2)}`;
    $("diag-drift-result").title =
      `L ${diag.drift.left.verdict}, peak ${diag.drift.left.peak.toFixed(3)} · R ${diag.drift.right.verdict}, peak ${diag.drift.right.peak.toFixed(3)}`;
    $("diag-drift-start").textContent = t("diagDriftRepeat");
  }, 3000);
};
$("diag-reset").onclick = () => {
  diag.seen.clear();
  diag.drift = null;
  diag.hostLog = null;
  $("diag-hostlog-output").hidden = true;
  diag.maxTravel = { lt: 0, rt: 0, l: 0, r: 0 };
  diag.samples = [];
  diag.hidSamples = [];
  diag.hidLast = null;
  diag.lastStamp = null;
  $("diag-drift-result").textContent = "";
  $("diag-drift-start").textContent = t("diagDriftStart");
  renderDiagChecklist();
  renderDiagInfo();
};
$("diag-copy").onclick = async () => {
  await navigator.clipboard.writeText(JSON.stringify(diagReport(), null, 2));
  toast(t("diagCopied"));
};
$("diag-download").onclick = () => {
  const blob = new Blob([JSON.stringify(diagReport(), null, 2)], {
    type: "application/json",
  });
  const a = document.createElement("a");
  a.href = URL.createObjectURL(blob);
  a.download = "stadia-plus-test-report.json";
  a.click();
  URL.revokeObjectURL(a.href);
};
renderDiagChecklist();

let webHidPad = null;
// Switch Pro (057e:2009) fallback: Chromium's Gamepad API may never expose
// the pad if its Nintendo init sequence is not answered in full, so parse
// the streamed 0x30 report here, by physical button position.
function parseSwitchReport(data) {
  const v = new Uint8Array(data.buffer, data.byteOffset, data.byteLength);
  if (v.length < 11) return null;
  const br = v[2],
    bs = v[3],
    bl = v[4];
  const axis12 = (raw) => Math.max(-1, Math.min(1, (raw - 2048) / 2048));
  const lx = v[5] | ((v[6] & 0x0f) << 8),
    ly = (v[6] >> 4) | (v[7] << 4);
  const rx = v[8] | ((v[9] & 0x0f) << 8),
    ry = (v[9] >> 4) | (v[10] << 4);
  const pressed = {
    0: br & 0x02,
    1: br & 0x04,
    2: br & 0x01,
    3: br & 0x08, // B A Y X by position
    4: bl & 0x40,
    5: br & 0x40,
    6: bl & 0x80,
    7: br & 0x80,
    8: bs & 0x01,
    9: bs & 0x02,
    10: bs & 0x08,
    11: bs & 0x04,
    12: bl & 0x02,
    13: bl & 0x01,
    14: bl & 0x08,
    15: bl & 0x04,
    16: bs & 0x10,
    17: bs & 0x20,
  };
  return {
    id: "Switch Pro (WebHID) · 057e:2009",
    timestamp: performance.now(),
    mapping: "webhid",
    axes: [axis12(lx), -axis12(ly), axis12(rx), -axis12(ry)],
    buttons: Array.from({ length: 18 }, (_, i) => ({
      pressed: !!pressed[i],
      value: pressed[i] ? 1 : 0,
    })),
  };
}
const switchListeners = new WeakSet();
async function attachSwitchDevice(device) {
  if (!device || switchListeners.has(device)) return;
  switchListeners.add(device);
  if (!device.opened) await device.open();
  const cols = (device.collections || [])
    .map((c) => `0x${c.usagePage.toString(16)}/0x${c.usage.toString(16)}`)
    .join(" ");
  log(
    `test WebHID: ${device.productName || "Switch Pro"} collections ${cols || "?"}`,
  );
  const seenReports = new Set();
  device.addEventListener("inputreport", (e) => {
    if (!seenReports.has(e.reportId)) {
      seenReports.add(e.reportId);
      log(
        `test WebHID: input report 0x${e.reportId.toString(16)} (${e.data.byteLength} bytes)`,
      );
    }
    if (e.reportId === 0x30) {
      const now = performance.now();
      if (diag.hidLast != null) {
        const interval = now - diag.hidLast;
        if (interval > 0 && interval < 1000)
          diag.hidSamples.push({ at: now, interval });
      }
      diag.hidLast = now;
      webHidPad = parseSwitchReport(e.data);
    }
  });
  // Ask for full report mode 0x30 (subcommand 0x03) in case the firmware
  // waits for it like a real Pro Controller; harmless if it streams anyway.
  const hasOut1 = (device.collections || []).some((c) =>
    (c.outputReports || []).some((r) => r.reportId === 0x01),
  );
  if (hasOut1) {
    const pkt = new Uint8Array(48);
    pkt[1] = 0x00;
    pkt[2] = 0x01;
    pkt[3] = 0x40;
    pkt[4] = 0x40; // neutral rumble L
    pkt[5] = 0x00;
    pkt[6] = 0x01;
    pkt[7] = 0x40;
    pkt[8] = 0x40; // neutral rumble R
    pkt[9] = 0x03;
    pkt[10] = 0x30; // subcommand: set report mode 0x30
    device
      .sendReport(0x01, pkt)
      .catch((e) => log(`test WebHID: report mode: ${e.message}`));
    const vib = new Uint8Array(pkt);
    vib[9] = 0x48;
    vib[10] = 0x01; // subcommand: enable vibration
    device
      .sendReport(0x01, vib)
      .catch((e) => log(`test WebHID: vibration: ${e.message}`));
  }
}
function startGamepadLoop() {
  stopGamepadLoop();
  const fmt = (v) => `${v >= 0 ? "+" : "−"}${Math.abs(v).toFixed(2)}`;
  const tick = () => {
    // Schedule first: one bad frame must not kill the tester loop for good.
    gamepadRaf = requestAnimationFrame(tick);
    // A fresh WebHID report wins over the Gamepad API entry: Chrome may list
    // the Switch Pro (so it looks connected/selectable) while delivering
    // frozen zero axes/buttons because Nintendo init never completed.
    const freshWebHid =
      webHidPad && performance.now() - webHidPad.timestamp < 1000
        ? webHidPad
        : null;
    let pad = freshWebHid || [...navigator.getGamepads()].find(Boolean);
    // Stadia stock report swaps Capture/Assistant vs every other profile
    // (HID usages 18/17); swap back so the Capture chip means Capture.
    if (
      pad &&
      pad.buttons.length > 18 &&
      /18d1/i.test(pad.id) &&
      /9400/.test(pad.id)
    ) {
      const buttons = [...pad.buttons];
      [buttons[17], buttons[18]] = [buttons[18], buttons[17]];
      // Gamepad attributes are WebIDL getters, so { ...pad } copies none
      // of them; copy the fields the tester uses explicitly.
      pad = {
        id: pad.id,
        index: pad.index,
        connected: pad.connected,
        timestamp: pad.timestamp,
        mapping: pad.mapping,
        axes: pad.axes,
        buttons,
        vibrationActuator: pad.vibrationActuator,
        hapticActuators: pad.hapticActuators,
      };
    }
    diag.pad = pad || null;
    if (!!pad !== padVisible) {
      padVisible = !!pad;
      renderStatus();
    }
    if (pad) {
      let changed = false;
      pad.buttons.forEach((b, i) => {
        const hit =
          i === 6 || i === 7 ? b.value > 0.1 : b.pressed || b.value > 0.5;
        if (hit && !diag.seen.has(i)) {
          diag.seen.add(i);
          changed = true;
        }
      });
      if (changed) renderDiagChecklist();
      diag.maxTravel.lt = Math.max(
        diag.maxTravel.lt,
        pad.buttons[6]?.value || 0,
      );
      diag.maxTravel.rt = Math.max(
        diag.maxTravel.rt,
        pad.buttons[7]?.value || 0,
      );
      diag.maxTravel.l = Math.max(
        diag.maxTravel.l,
        Math.hypot(pad.axes[0] || 0, pad.axes[1] || 0),
      );
      diag.maxTravel.r = Math.max(
        diag.maxTravel.r,
        Math.hypot(pad.axes[2] || 0, pad.axes[3] || 0),
      );
      if (diag.driftSamples) diag.driftSamples.push([...pad.axes]);
      if (pad.id !== diag.padId) {
        diag.padId = pad.id;
        diag.samples = [];
        diag.lastStamp = null;
      }
      const stamp = pad.timestamp;
      if (stamp != null && stamp !== diag.lastStamp) {
        const now = performance.now();
        const interval = diag.lastStamp != null ? stamp - diag.lastStamp : null;
        const age = now - stamp;
        diag.lastStamp = stamp;
        if (interval > 0 && interval < 1000 && age >= -1 && age < 1000)
          diag.samples.push({ at: now, interval, age: Math.max(0, age) });
      }
      if (!tick._diagAt || performance.now() - tick._diagAt > 500) {
        tick._diagAt = performance.now();
        renderDiagInfo();
        renderDiagChecklist();
      }
    }
    $("gamepad-name").textContent = pad
      ? pad.id.replace(/\s*\(Vendor:.*\)$/, "") +
        (pad.id.match(/Vendor: ([0-9a-f]+) Product: ([0-9a-f]+)/i)
          ? ` · ${RegExp.$1}:${RegExp.$2}`
          : "")
      : t("testHint");
    const axes = pad ? pad.axes : [0, 0, 0, 0];
    const [lx, ly, rx, ry] = axes;
    const setRadar = (id, coordsId, x, y) => {
      const dot = document.querySelector(`#${id} .radar-dot`);
      dot.style.left = `${50 + x * 42}%`;
      dot.style.top = `${50 + y * 42}%`;
      $(coordsId).textContent = `X ${fmt(x)} · Y ${fmt(y)}`;
    };
    setRadar("radar-l", "coords-l", lx, ly);
    setRadar("radar-r", "coords-r", rx, ry);
    const lt = pad?.buttons[6]?.value || 0,
      rt = pad?.buttons[7]?.value || 0;
    $("bar-lt").style.width = `${lt * 100}%`;
    $("bar-rt").style.width = `${rt * 100}%`;
    const liveL = $("trigger-live-l"),
      liveR = $("trigger-live-r");
    if (liveL) {
      liveL.hidden = !pad;
      liveL.style.left = `${lt * 100}%`;
    }
    if (liveR) {
      liveR.hidden = !pad;
      liveR.style.left = `${rt * 100}%`;
    }
    $("pct-lt").textContent = `${Math.round(lt * 100)}%`;
    $("pct-rt").textContent = `${Math.round(rt * 100)}%`;
    document
      .querySelectorAll("#buttons-grid .pad-btn[data-pad-index]")
      .forEach((el) => {
        el.classList.toggle(
          "on",
          !!pad?.buttons[+el.dataset.padIndex]?.pressed,
        );
      });
    const dirNames = { up: "↑", down: "↓", left: "←", right: "→" };
    const pressedNames = GRID_BUTTONS.filter(Boolean)
      .filter(([, i]) => pad?.buttons[i]?.pressed)
      .map(([name]) => dirNames[name] || name);
    if (lt > 0.05) pressedNames.push("LT");
    if (rt > 0.05) pressedNames.push("RT");
    const stateKey = pressedNames.join("|") + lang;
    if (stateKey !== tick._stateKey) {
      tick._stateKey = stateKey;
      $("active-presses").innerHTML = pressedNames.length
        ? pressedNames
            .map((n) => `<span class="press-chip">${escapeHtml(n)}</span>`)
            .join("")
        : `<span class="muted small">${t("testNoPresses")}</span>`;
    }
    $("test-summary").textContent = pad
      ? `L ${fmt(lx)}, ${fmt(ly)} · R ${fmt(rx)}, ${fmt(ry)} · LT ${Math.round(lt * 100)}% · RT ${Math.round(rt * 100)}%`
      : "";
    for (const [index, id] of Object.entries(SVG_BUTTONS)) {
      document
        .getElementById(id)
        ?.classList.toggle("pressed", !!pad?.buttons[index]?.pressed);
    }
    const stickL = document.getElementById("stick-left");
    const stickR = document.getElementById("stick-right");
    stickL?.setAttribute("transform", `translate(${lx * 10} ${ly * 10})`);
    stickR?.setAttribute("transform", `translate(${rx * 10} ${ry * 10})`);
    stickL?.classList.toggle("pressed", !!pad?.buttons[10]?.pressed);
    stickR?.classList.toggle("pressed", !!pad?.buttons[11]?.pressed);
    const ltFill = document.getElementById("lt-fill");
    const rtFill = document.getElementById("rt-fill");
    if (ltFill) ltFill.setAttribute("width", String(lt * 52));
    if (rtFill) rtFill.setAttribute("width", String(rt * 52));
  };
  tick();
}
function stopGamepadLoop() {
  if (gamepadRaf) cancelAnimationFrame(gamepadRaf);
  gamepadRaf = null;
}

// ------------------------------------------------------------------ flashing
const FLASHLOADER_FILES = [
  ["flashloader", "restricted_ivt_flashloader.bin", 100672],
  ["fcbVendor", "flashloader_fcb_get_vendor_id.bin", 512],
  ["fcbW25q", "flashloader_fcb_w25q128jw.bin", 512],
];
function renderChecklist() {
  const list = $("file-checklist");
  list.innerHTML = "";
  for (const [key, name] of FLASHLOADER_FILES) {
    const data = state.files[key];
    const li = document.createElement("li");
    li.className = data ? "loaded" : "";
    li.tabIndex = 0;
    li.innerHTML = `<span class="ficon">${icon("file")}</span>
      <span class="fname">${name}</span>
      <span class="fstatus">${data ? fmtSize(data.length) : t("fileMissing")}</span>
      <span class="fcheck">${data ? icon("check") : ""}</span>`;
    const pick = () => pickFlashloaderFile(key);
    li.onclick = pick;
    li.onkeydown = (e) => {
      if (e.key === "Enter" || e.key === " ") {
        e.preventDefault();
        pick();
      }
    };
    list.append(li);
  }
  const allLoaded = FLASHLOADER_FILES.every(([key]) => state.files[key]);
  if (allLoaded && !state.flashloaderExpanded) {
    $("flashloader-drop").hidden = true;
    $("flashloader-summary").hidden = false;
  } else {
    $("flashloader-drop").hidden = false;
    $("flashloader-summary").hidden = true;
  }
}
function pickFlashloaderFile(key) {
  const input = document.createElement("input");
  input.type = "file";
  input.accept = ".bin";
  input.hidden = true;
  document.body.append(input);
  input.onchange = async () => {
    const file = input.files?.[0];
    if (file) await acceptFlashloaderFiles([file], key);
    input.remove();
  };
  input.click();
}
async function acceptFlashloaderFiles(files, forceKey = null) {
  for (const file of files) {
    const bytes = new Uint8Array(await file.arrayBuffer());
    // A known filename always wins over the clicked row, so the two
    // same-sized FCB files cannot be swapped by picking in the wrong row.
    const byName = FLASHLOADER_FILES.find(([, name]) => name === file.name);
    const key = byName ? byName[0] : forceKey;
    if (!key) {
      log(`ignored unknown file: ${file.name}`, "warn");
      continue;
    }
    const [, expectedName, expectedSize] = FLASHLOADER_FILES.find(
      ([k]) => k === key,
    );
    if (bytes.length !== expectedSize) {
      log(
        `rejected ${file.name}: expected ${expectedName} (${expectedSize} bytes), got ${bytes.length}`,
        "warn",
      );
      continue;
    }
    state.files[key] = bytes;
    log(`${file.name}: ${bytes.length} bytes`, "ok");
  }
  if (FLASHLOADER_FILES.every(([key]) => state.files[key]))
    state.flashloaderExpanded = false;
  renderChecklist();
  refreshFlash();
}
function setupDropzone(el, onFiles) {
  el.onclick = () => onFiles(null);
  el.onkeydown = (e) => {
    if (e.key === "Enter" || e.key === " ") {
      e.preventDefault();
      onFiles(null);
    }
  };
  el.ondragover = (e) => {
    e.preventDefault();
    el.classList.add("drag");
  };
  el.ondragleave = () => el.classList.remove("drag");
  el.ondrop = (e) => {
    e.preventDefault();
    el.classList.remove("drag");
    onFiles([...e.dataTransfer.files]);
  };
}
setupDropzone($("image-drop"), (files) => {
  if (files?.length) acceptImage(files[0]);
  else $("flash-file").click();
});
$("flash-file").onchange = (e) => {
  if (e.target.files?.[0]) acceptImage(e.target.files[0]);
  e.target.value = "";
};
setupDropzone($("flashloader-drop"), (files) => {
  if (files?.length) acceptFlashloaderFiles(files);
  else $("flashloader-multi").click();
});
$("flashloader-multi").onchange = (e) => {
  acceptFlashloaderFiles([...e.target.files]);
  e.target.value = "";
};
$("flashloader-edit").onclick = () => {
  state.flashloaderExpanded = true;
  renderChecklist();
};
async function acceptImage(file) {
  state.image = null;
  state.imageBytes = null;
  try {
    const bytes = new Uint8Array(await file.arrayBuffer());
    const image = await validateImage(bytes, file.name);
    state.image = image;
    state.imageBytes = bytes;
    log(
      `image ok: ${image.filename} -> ${image.partition}${image.official ? " (official)" : ""}`,
      "ok",
    );
  } catch (err) {
    log(`image rejected: ${err.message}`);
    state.imageError = err.message;
  }
  renderImageCard();
  refreshFlash();
}
function renderImageCard() {
  const el = $("flash-report");
  const image = state.image;
  $("image-drop").hidden = !!image;
  if (!image && !state.imageError) {
    el.hidden = true;
    return;
  }
  el.hidden = false;
  if (!image) {
    el.className = "image-card error";
    el.innerHTML = `<span>${escapeHtml(state.imageError)}</span>`;
    return;
  }
  el.className = "image-card";
  const times = image.build ? buildTimes(image.build.built) : null;
  const detail = (label, value, cls = "") =>
    `<div class="image-detail ${cls}"><span class="image-label">${label}</span>${value}</div>`;
  const buildCells = image.build
    ? `
    ${detail(t("imageBuild"), `<span class="mono">${escapeHtml(image.build.version)} · ${escapeHtml(image.build.commit)}</span>`)}
    ${detail(
      t("imageBuilt"),
      `<span class="mono">${escapeHtml(image.build.built)}</span>` +
        (times
          ? `<span class="mono image-local">${times.local} · ${times.relative}</span>`
          : ""),
    )}`
    : "";
  el.innerHTML = `
    <div class="row"><strong>${escapeHtml(image.known || t("customImage"))}</strong>
      <button class="btn text" type="button" id="image-replace">${t("replace")}</button></div>
    <div class="image-details">
      ${detail(t("imageFile"), `<span class="mono image-filename">${escapeHtml(image.filename)}</span>`, "wide")}
      ${detail(t("imageSize"), `<span class="mono">${fmtMB(image.size)}</span><span class="image-sub">${fmtSize(image.size)}</span>`)}
      ${detail(t("slot"), `<span class="mono image-slot">${image.partition.replace("Application ", "")} · 0x${image.offset.toString(16)}</span>`)}
      ${buildCells}
      <div class="image-detail wide">
        <span class="image-label-row"><span class="image-label">SHA-256</span>
          <button class="icon-btn sha-copy" type="button" id="image-copy-sha" title="${t("copySha")}" aria-label="${t("copySha")}">${icon("copy")}</button></span>
        <span class="mono sha-value" title="${image.sha256}">${image.sha256.replace(/(.{8})/g, "$1 ").trim()}</span>
      </div>
    </div>`;
  $("image-replace").onclick = () => $("flash-file").click();
  $("image-copy-sha").onclick = async () => {
    await navigator.clipboard?.writeText(image.sha256);
    toast(t("shaCopied"));
  };
}
function flashMissing() {
  const missing = [];
  if (state.device && flashBatteryCheck(state.battery) === "low") {
    missing.push(
      t("missingBattery")
        .replace("{min}", MIN_FLASH_BATTERY_PERCENT)
        .replace("{now}", state.battery),
    );
  }
  if (!state.image) missing.push(t("missingImage"));
  if (!FLASHLOADER_FILES.every(([key]) => state.files[key]))
    missing.push(t("missingFlashloader"));
  if (!$("flash-risk").checked) missing.push(t("missingRisk"));
  return missing;
}
// flashReady gates on flashBusy (per-operation), not state.flashing,
// which stays true for the whole multi-stage session.
const flashReady = () => flashMissing().length === 0 && !state.flashBusy;
function refreshFlash() {
  renderUnlock();
  const missing = flashMissing();
  $("flash-missing").textContent = missing.length
    ? `${t("flashMissingPrefix")} ${missing.join(", ")}`
    : t("flashReady");
  const ready = flashReady();
  $("stage-update-btn").disabled = !(ready && state.device);
  $("stage-sdp-btn").disabled = !ready;
  $("stage-flashloader-btn").disabled = !ready;
  const order = ["update", "sdp", "flashloader", "write"];
  document.querySelectorAll("#flash-stages li").forEach((li) => {
    const i = order.indexOf(li.dataset.stage),
      cur = order.indexOf(state.flashStage);
    li.classList.toggle("current", i === cur && state.flashStage !== "done");
    li.classList.toggle("done", i < cur || state.flashStage === "done");
    li.classList.toggle("error", state.flashError && i === cur);
    const marker = li.querySelector(".stage-marker");
    marker.innerHTML =
      i < cur || state.flashStage === "done"
        ? icon("check")
        : `<span class="stage-num">${i + 1}</span>`;
  });
}
$("flash-risk").onchange = refreshFlash;

async function acquireWakeLock() {
  try {
    state.wakeLock = await navigator.wakeLock?.request("screen");
  } catch {}
}
document.addEventListener("visibilitychange", () => {
  // The browser drops the wake lock when the tab is hidden.
  if (
    state.flashing &&
    document.visibilityState === "visible" &&
    !state.wakeLock
  ) {
    acquireWakeLock();
  }
});
async function beginFlash() {
  state.flashing = true;
  state.flashError = false;
  await acquireWakeLock();
  window.addEventListener("beforeunload", warnUnload);
  refreshFlash();
}
function endFlash() {
  state.flashing = false;
  const lock = state.wakeLock;
  state.wakeLock = null;
  lock?.release().catch(() => {});
  window.removeEventListener("beforeunload", warnUnload);
  refreshFlash();
}
function warnUnload(e) {
  e.preventDefault();
  e.returnValue = "";
}
function setFlashStatus(text) {
  $("flash-status").textContent = text;
}
function flashProgress(p) {
  const bar = $("flash-progress-bar");
  switch (p.stage) {
    case "target":
      setFlashStatus(
        `${p.partition} · 0x${p.offset.toString(16)} · ${fmtSize(p.bytes)}`,
      );
      break;
    case "detecting-mcu":
    case "detecting-flash":
      $("flash-phase").textContent = t("phaseDetecting");
      break;
    case "writing-bootloader":
      $("flash-phase").textContent = t("phaseBootloader");
      break;
    case "erasing":
    case "writing": {
      const pct = Math.round((p.done / p.total) * 100);
      bar.style.width = `${pct}%`;
      $("flash-percent").textContent = `${pct}%`;
      $("flash-phase").textContent = t(
        p.stage === "erasing" ? "phaseErasing" : "phaseWriting",
      );
      $("flash-bytes").textContent =
        `${fmtBytes(p.done)} / ${fmtSize(p.total)}`;
      break;
    }
    case "restarting":
      $("flash-phase").textContent = t("phaseRestarting");
      break;
  }
}
$("stage-update-btn").onclick = async () => {
  if (!flashReady() || !state.device) return;
  state.flashBusy = true;
  await beginFlash();
  try {
    state.flashStage = "update";
    refreshFlash();
    await rebootToSdp();
    state.flashStage = "sdp";
    setFlashStatus(t("unlockCheckingPick"));
  } catch (e) {
    state.flashError = true;
    log(`flashing mode: ${e.message}`);
    setFlashStatus(e.message);
    endFlash();
  } finally {
    state.flashBusy = false;
  }
  refreshFlash();
};
$("stage-sdp-btn").onclick = async () => {
  if (!flashReady()) return;
  state.flashBusy = true;
  if (!state.flashing) await beginFlash();
  let transport = null,
    device = null;
  try {
    state.flashStage = "sdp";
    refreshFlash();
    device = await pickDevice([SDP_ID], [1, 2]);
    if (!device) {
      log("no flashing-mode device picked", "warn");
      return;
    }
    const unlockStatus = setUnlockStatus(device.productName);
    log(
      `flashing mode: ${device.productName || "(unnamed)"} — ${unlockStatus}`,
    );
    if (unlockStatus !== "unlocked" && !state.image.official) {
      throw new Error(t("unlockResultLocked"));
    }
    transport = new WebHidTransport(device);
    setFlashStatus(t("flashLoadingLoader"));
    await loadFlashloader(transport, state.files.flashloader);
    log("flashloader loaded, controller re-enumerates as 15a2:0073", "ok");
    state.flashStage = "flashloader";
    setFlashStatus(t("flashLoaderRunning"));
  } catch (e) {
    state.flashError = true;
    log(`flashloader load failed: ${e.message}`);
    setFlashStatus(e.message);
    endFlash();
  } finally {
    transport?.close();
    await device?.close().catch(() => {});
    state.flashBusy = false;
    refreshFlash();
  }
};
$("stage-flashloader-btn").onclick = async () => {
  if (!flashReady()) return;
  state.flashBusy = true;
  if (!state.flashing) await beginFlash();
  let transport = null,
    device = null;
  try {
    state.flashStage = "flashloader";
    refreshFlash();
    device = await pickDevice([FLASHLOADER_ID], [1, 2]);
    if (!device) {
      log("no flashloader device picked", "warn");
      return;
    }
    transport = new WebHidTransport(device);
    state.flashStage = "write";
    refreshFlash();
    const flasher = new Flashloader(
      transport,
      state.files.fcbVendor,
      state.files.fcbW25q,
    );
    await flasher.flash(state.imageBytes, flashProgress);
    state.flashStage = "done";
    $("flash-progress-bar").style.width = "100%";
    $("flash-percent").textContent = "100%";
    setFlashStatus(t("flashDone"));
    log("flash complete", "ok");
    toast(t("flashDone"));
  } catch (e) {
    state.flashError = true;
    log(`flash failed: ${e.message}`);
    setFlashStatus(e.message);
  } finally {
    transport?.close();
    await device?.close().catch(() => {});
    state.flashBusy = false;
    endFlash();
  }
};

// ------------------------------------------------------------------ init
$("mobile-block").hidden = !isMobile;
$("unsupported").hidden = isMobile || supported;
$("app").hidden = isMobile || !supported;
buildTuningControls();
applyLang();
syncTuningControls();
showTab(null);
refreshFlash();
if (supported) log("WebHID ready. Connect the controller over USB.", "ok");
else if (!isMobile) log("WebHID is not available in this browser", "warn");

// ------------------------------------------------------------------ macros
async function loadMacros() {
  if (!supports(CAP.MACROS)) {
    state.macros = null;
    state.macroDraft = null;
    buildMacroControls();
    return;
  }
  const slots = [];
  for (let slot = 0; slot < MACRO_SLOTS; slot++) {
    const image = new Uint8Array(MACRO_SLOT_BYTES);
    let offset = 0;
    while (offset < MACRO_SLOT_BYTES) {
      const payload = await checked(
        OP.GET_MACRO,
        new Uint8Array([slot, offset & 0xff, offset >> 8]),
      );
      const [confirmed, lo, hi, totalLo, totalHi, ...rest] = payload;
      if (
        confirmed !== slot ||
        (lo | (hi << 8)) !== offset ||
        (totalLo | (totalHi << 8)) !== MACRO_SLOT_BYTES ||
        !rest.length ||
        offset + rest.length > MACRO_SLOT_BYTES
      ) {
        throw new Error(t("macroLoadFailed"));
      }
      image.set(rest, offset);
      offset += rest.length;
    }
    slots.push(
      decodeMacroSlot(image) || { enabled: false, trigger: 0, steps: [] },
    );
  }
  state.macros = slots;
  state.macroDraft = structuredClone(slots[state.macroSlot]);
  buildMacroControls();
}

function macroStepSummary(step, index) {
  const names = t("btnNames");
  const parts = names.filter((_, i) => step.buttons & (1 << i));
  if (step.lx || step.ly) parts.push(`L(${step.lx},${step.ly})`);
  if (step.rx || step.ry) parts.push(`R(${step.rx},${step.ry})`);
  if (step.lt) parts.push(`LT ${step.lt}%`);
  if (step.rt) parts.push(`RT ${step.rt}%`);
  if (!parts.length) parts.push(t("macroWait"));
  return `${index + 1}. ${parts.join(" + ")} · ${step.durationMs} ms`;
}

function buildMacroControls() {
  const host = $("tuning-macros");
  if (!host) return;
  host.innerHTML = "";
  if (!state.macros || !state.macroDraft) {
    host.append(card("subMacros", [hintEl("macroNeedFirmware")]));
    return;
  }
  const draft = state.macroDraft;
  const names = t("btnNames");
  const chipGrid = (mask, onChange) => {
    const grid = document.createElement("div");
    grid.className = "turbo-grid";
    names.forEach((name, i) => {
      const wrap = document.createElement("label");
      wrap.className = "turbo-chip";
      const input = document.createElement("input");
      input.type = "checkbox";
      input.disabled = (MACRO_FORBIDDEN_BITS & (1 << i)) !== 0;
      input.checked = (mask & (1 << i)) !== 0;
      input.onchange = () =>
        onChange(input.checked ? mask | (1 << i) : mask & ~(1 << i));
      const label = document.createElement("span");
      if ("↑↓←→".includes(name)) label.className = "arrow-label";
      label.textContent = name;
      wrap.append(input, label);
      grid.append(wrap);
    });
    return grid;
  };
  const rangeRow = (label, min, max, value, unit, onChange, step = 1) => {
    const row = document.createElement("div");
    row.className = "slider-row";
    row.innerHTML = `<label>${label}</label><output>${value}${unit}</output>`;
    const input = document.createElement("input");
    input.type = "range";
    input.min = min;
    input.max = max;
    input.value = value;
    input.step = step;
    input.oninput = () => {
      row.querySelector("output").textContent = input.value + unit;
      onChange(+input.value);
    };
    row.append(input);
    return row;
  };

  const slotSeg = document.createElement("div");
  slotSeg.className = "connected-group small";
  for (let i = 0; i < MACRO_SLOTS; i++) {
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "btn";
    btn.textContent = String(i + 1);
    btn.setAttribute("aria-pressed", String(state.macroSlot === i));
    btn.onclick = () => {
      state.macroSlot = i;
      state.macroDraft = structuredClone(state.macros[i]);
      buildMacroControls();
    };
    slotSeg.append(btn);
  }
  const enabledRow = document.createElement("label");
  enabledRow.className = "option-row";
  enabledRow.innerHTML = `<span>${t("macroEnabled")}</span>`;
  const enabledInput = document.createElement("input");
  enabledInput.type = "checkbox";
  enabledInput.className = "switch";
  enabledInput.checked = draft.enabled;
  enabledInput.onchange = () => {
    draft.enabled = enabledInput.checked;
  };
  enabledRow.append(enabledInput);

  const stepList = document.createElement("div");
  draft.steps.forEach((step, i) => {
    const row = document.createElement("div");
    row.className = "row";
    const text = document.createElement("span");
    text.textContent = macroStepSummary(step, i);
    const remove = document.createElement("button");
    remove.type = "button";
    remove.className = "btn text";
    remove.textContent = t("macroRemove");
    remove.onclick = () => {
      draft.steps.splice(i, 1);
      buildMacroControls();
    };
    row.append(text, remove);
    stepList.append(row);
  });
  if (!draft.steps.length) stepList.append(hintEl("macroNoSteps"));

  const form = {
    buttons: 0,
    lx: 0,
    ly: 0,
    rx: 0,
    ry: 0,
    lt: 0,
    rt: 0,
    durationMs: 100,
  };
  const actions = document.createElement("div");
  actions.className = "row wrap";
  const add = document.createElement("button");
  add.type = "button";
  add.className = "btn outlined";
  add.textContent = t("macroAddStep");
  add.disabled = draft.steps.length >= MACRO_MAX_STEPS;
  add.onclick = () => {
    draft.steps.push({ ...form });
    buildMacroControls();
  };
  const clear = document.createElement("button");
  clear.type = "button";
  clear.className = "btn text";
  clear.textContent = t("macroClearSteps");
  clear.disabled = !draft.steps.length;
  clear.onclick = () => {
    draft.steps = [];
    buildMacroControls();
  };
  const save = document.createElement("button");
  save.type = "button";
  save.className = "btn filled";
  save.textContent = t("macroSave");
  save.onclick = async () => {
    if (!macroSlotValid(draft)) {
      toast(t("macroInvalid"));
      return;
    }
    try {
      for (const payload of macroWritePayloads(
        state.macroSlot,
        encodeMacroSlot(draft),
      )) {
        await checked(OP.SET_MACRO, payload);
      }
      state.macros[state.macroSlot] = structuredClone(draft);
      toast(t("macroSaved"));
      log(`macro ${state.macroSlot + 1} saved, ${draft.steps.length} steps`);
    } catch (e) {
      log(`macro: ${e.message}`);
    }
  };
  actions.append(add, clear, save);

  const triggerLabel = document.createElement("div");
  triggerLabel.className = "select-block";
  triggerLabel.innerHTML = `<span>${t("macroTrigger")}</span>`;
  const stepsLabel = document.createElement("div");
  stepsLabel.className = "select-block";
  stepsLabel.innerHTML = `<span>${t("macroSteps")} (${draft.steps.length})</span>`;
  const newStepLabel = document.createElement("div");
  newStepLabel.className = "select-block";
  newStepLabel.innerHTML = `<span>${t("macroNewStep")}</span>`;

  host.append(
    card("subMacros", [
      hintEl("macroHint"),
      slotSeg,
      enabledRow,
      triggerLabel,
      chipGrid(draft.trigger, (mask) => {
        draft.trigger = mask & ~MACRO_FORBIDDEN_BITS;
        buildMacroControls();
      }),
      hintEl("macroForbidden"),
      stepsLabel,
      stepList,
      newStepLabel,
      chipGrid(form.buttons, (mask) => {
        form.buttons = mask & ~MACRO_FORBIDDEN_BITS;
      }),
      rangeRow("LX", -100, 100, 0, "%", (v) => {
        form.lx = v;
      }),
      rangeRow("LY", -100, 100, 0, "%", (v) => {
        form.ly = v;
      }),
      rangeRow("RX", -100, 100, 0, "%", (v) => {
        form.rx = v;
      }),
      rangeRow("RY", -100, 100, 0, "%", (v) => {
        form.ry = v;
      }),
      rangeRow("LT", 0, 100, 0, "%", (v) => {
        form.lt = v;
      }),
      rangeRow("RT", 0, 100, 0, "%", (v) => {
        form.rt = v;
      }),
      rangeRow(
        t("macroDuration"),
        10,
        2550,
        100,
        " ms",
        (v) => {
          form.durationMs = v;
        },
        10,
      ),
      actions,
    ]),
  );
}
buildMacroControls();
