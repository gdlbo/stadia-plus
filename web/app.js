import {
  OP,
  CAP,
  OPTION,
  DEFAULT_RECORD,
  PROFILES,
  CONFIG_FILTERS,
  SDP_ID,
  REPORT_ID,
  requestFrame,
  parseResponse,
  responseMatches,
  parseInfo,
  parseBuild,
  parseBuildStamp,
  parseTelemetry,
  parseOptions,
  statusName,
  flashBatteryCheck,
} from "./protocol.js?v=20261224b";
import {
  sdpUnlockState,
  pickHidDevice,
  outputReportSizes,
} from "./flasher.js?v=20261224b";
import {
  LANGS,
  LANG_LABELS,
  getLang,
  setLang,
  locale,
  t,
  fmtBytes,
  fmtSize,
  fmtMB,
  fmtMs,
  buildTimes,
} from "./i18n.js?v=20261224b";
import { createTuningUi } from "./tuning_ui.js?v=20261224b";
import { createTestUi } from "./test_ui.js?v=20261224b";
import { createFlashUi } from "./flash_ui.js?v=20261224b";
import { createMacrosUi } from "./macros_ui.js?v=20261224b";

const $ = (id) => document.getElementById(id);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const APP_URL = "https://github.com/kr3st1k/stadia-plus/releases";
const UNLOCK_GUIDE_URL =
  "https://github.com/kr3st1k/stadia-plus/blob/main/docs/install-firmware.md";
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

// ------------------------------------------------------------------ icons
// Material Symbols Outlined 24px (Google, Apache-2.0), official paths from
// google/material-design-icons: symbols/web/<name>/materialsymbolsoutlined/<name>_24px.svg
const ICONS = {
  flash:
    '<path d="m422-232 207-248H469l29-227-185 267h139l-30 208ZM320-80l40-280H160l360-520h80l-40 320h240L400-80h-80Zm151-390Z"/>',
  tune: '<path d="M440-120v-240h80v80h320v80H520v80h-80Zm-320-80v-80h240v80H120Zm160-160v-80H120v-80h160v-80h80v240h-80Zm160-80v-80h400v80H440Zm160-160v-240h80v80h160v80H680v80h-80Zm-480-80v-80h400v80H120Z"/>',
  layers:
    '<path d="M480-118 120-398l66-50 294 228 294-228 66 50-360 280Zm0-202L120-600l360-280 360 280-360 280Zm0-280Zm0 178 230-178-230-178-230 178 230 178Z"/>',
  gamepad:
    '<path d="M182-200q-51 0-79-35.5T82-322l42-300q9-60 53.5-99T282-760h396q60 0 104.5 39t53.5 99l42 300q7 51-21 86.5T778-200q-21 0-39-7.5T706-230l-90-90H344l-90 90q-15 15-33 22.5t-39 7.5Zm16-86 114-114h336l114 114q2 2 16 6 11 0 17.5-6.5T800-304l-44-308q-4-29-26-48.5T678-680H282q-30 0-52 19.5T204-612l-44 308q-2 11 4.5 17.5T182-280q2 0 16-6Zm482-154q17 0 28.5-11.5T720-480q0-17-11.5-28.5T680-520q-17 0-28.5 11.5T640-480q0 17 11.5 28.5T680-440Zm-80-120q17 0 28.5-11.5T640-600q0-17-11.5-28.5T600-640q-17 0-28.5 11.5T560-600q0 17 11.5 28.5T600-560ZM310-440h60v-70h70v-60h-70v-70h-60v70h-70v60h70v70Zm170-40Z"/>',
  info: '<path d="M440-280h80v-240h-80v240Zm40-320q17 0 28.5-11.5T520-640q0-17-11.5-28.5T480-680q-17 0-28.5 11.5T440-640q0 17 11.5 28.5T480-600Zm0 520q-83 0-156-31.5T197-197q-54-54-85.5-127T80-480q0-83 31.5-156T197-763q54-54 127-85.5T480-880q83 0 156 31.5T763-763q54 54 85.5 127T880-480q0 83-31.5 156T763-197q-54 54-127 85.5T480-80Zm0-80q134 0 227-93t93-227q0-134-93-227t-227-93q-134 0-227 93t-93 227q0 134 93 227t227 93Zm0-320Z"/>',
  warning:
    '<path d="m40-120 440-760 440 760H40Zm138-80h604L480-720 178-200Zm302-40q17 0 28.5-11.5T520-280q0-17-11.5-28.5T480-320q-17 0-28.5 11.5T440-280q0 17 11.5 28.5T480-240Zm-40-120h80v-200h-80v200Zm40-100Z"/>',
  upload:
    '<path d="M440-320v-326L336-542l-56-58 200-200 200 200-56 58-104-104v326h-80ZM240-160q-33 0-56.5-23.5T160-240v-120h80v120h480v-120h80v120q0 33-23.5 56.5T720-160H240Z"/>',
  chevron: '<path d="M504-480 320-664l56-56 240 240-240 240-56-56 184-184Z"/>',
  "chevron-down":
    '<path d="M480-344 240-584l56-56 184 184 184-184 56 56-240 240Z"/>',
  check: '<path d="M382-240 154-468l57-57 171 171 367-367 57 57-424 424Z"/>',
  x: '<path d="m256-200-56-56 224-224-224-224 56-56 224 224 224-224 56 56-224 224 224 224-56 56-224-224-224 224Z"/>',
  sun: '<path d="M480-360q50 0 85-35t35-85q0-50-35-85t-85-35q-50 0-85 35t-35 85q0 50 35 85t85 35Zm0 80q-83 0-141.5-58.5T280-480q0-83 58.5-141.5T480-680q83 0 141.5 58.5T680-480q0 83-58.5 141.5T480-280ZM200-440H40v-80h160v80Zm720 0H760v-80h160v80ZM440-760v-160h80v160h-80Zm0 720v-160h80v160h-80ZM256-650l-101-97 57-59 96 100-52 56Zm492 496-97-101 53-55 101 97-57 59Zm-98-550 97-101 59 57-100 96-56-52ZM154-212l101-97 55 53-97 101-59-57Zm326-268Z"/>',
  moon: '<path d="M480-120q-150 0-255-105T120-480q0-150 105-255t255-105q14 0 27.5 1t26.5 3q-41 29-65.5 75.5T444-660q0 90 63 153t153 63q55 0 101-24.5t75-65.5q2 13 3 26.5t1 27.5q0 150-105 255T480-120Zm0-80q88 0 158-48.5T740-375q-20 5-40 8t-40 3q-123 0-209.5-86.5T364-660q0-20 3-40t8-40q-78 32-126.5 102T200-480q0 116 82 198t198 82Zm-10-270Z"/>',
  file: '<path d="M320-240h320v-80H320v80Zm0-160h320v-80H320v80ZM240-80q-33 0-56.5-23.5T160-160v-640q0-33 23.5-56.5T240-880h320l240 240v480q0 33-23.5 56.5T720-80H240Zm280-520v-200H240v640h480v-440H520ZM240-800v200-200 640-640Z"/>',
  copy: '<path d="M360-240q-33 0-56.5-23.5T280-320v-480q0-33 23.5-56.5T360-880h360q33 0 56.5 23.5T800-800v480q0 33-23.5 56.5T720-240H360Zm0-80h360v-480H360v480ZM200-80q-33 0-56.5-23.5T120-160v-560h80v560h440v80H200Zm160-240v-480 480Z"/>',
  terminal:
    '<path d="M160-160q-33 0-56.5-23.5T80-240v-480q0-33 23.5-56.5T160-800h640q33 0 56.5 23.5T880-720v480q0 33-23.5 56.5T800-160H160Zm0-80h640v-400H160v400Zm140-40-56-56 103-104-104-104 57-56 160 160-160 160Zm180 0v-80h240v80H480Z"/>',
  bluetooth:
    '<path d="M440-80v-304L256-200l-56-56 224-224-224-224 56-56 184 184v-304h40l228 228-172 172 172 172L480-80h-40Zm80-496 76-76-76-74v150Zm0 342 76-74-76-76v150Z"/>',
  offline:
    '<path d="M790-56 414-434q-47 11-87.5 33T254-346l-84-86q32-32 69-56t79-42l-90-90q-41 21-76.5 46.5T84-516L0-602q32-32 66.5-57.5T140-708l-84-84 56-56 736 736-58 56Zm-310-64q-42 0-71-29.5T380-220q0-42 29-71t71-29q42 0 71 29t29 71q0 41-29 70.5T480-120Zm236-238-29-29-29-29-144-144q81 8 151.5 41T790-432l-74 74Zm160-158q-77-77-178.5-120.5T480-680q-21 0-40.5 1.5T400-674L298-776q44-12 89.5-18t92.5-6q142 0 265 53t215 145l-84 86Z"/>',
  unlock:
    '<path d="M240-640h360v-80q0-50-35-85t-85-35q-50 0-85 35t-35 85h-80q0-83 58.5-141.5T480-920q83 0 141.5 58.5T680-720v80h40q33 0 56.5 23.5T800-560v400q0 33-23.5 56.5T720-80H240q-33 0-56.5-23.5T160-160v-400q0-33 23.5-56.5T240-640Zm0 480h480v-400H240v400Zm240-120q33 0 56.5-23.5T560-360q0-33-23.5-56.5T480-440q-33 0-56.5 23.5T400-360q0 33 23.5 56.5T480-280ZM240-160v-400 400Z"/>',
  devices:
    '<path d="M80-160v-120h80v-440q0-33 23.5-56.5T240-800h600v80H240v440h240v120H80Zm520 0q-17 0-28.5-11.5T560-200v-400q0-17 11.5-28.5T600-640h240q17 0 28.5 11.5T880-600v400q0 17-11.5 28.5T840-160H600Zm40-120h160v-280H640v280Zm0 0h160-160Z"/>',
  "arrow-outward":
    '<path d="m256-240-56-56 384-384H240v-80h480v480h-80v-344L256-240Z"/>',
};
const icon = (name) =>
  `<svg viewBox="0 -960 960 960" aria-hidden="true">${ICONS[name] || ""}</svg>`;
document.querySelectorAll("[data-icon]").forEach((el) => {
  el.innerHTML = icon(el.dataset.icon);
});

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
let padVisible = false;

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

// ------------------------------------------------------------------ theme / caps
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
function renderCapabilities() {
  $("unsupported-test").hidden = !("getGamepads" in navigator);
}

// ------------------------------------------------------------------ protocol
let commandQueue = Promise.resolve();
function command(op, payload = new Uint8Array(0), opts = {}) {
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

// ------------------------------------------------------------------ modules
const tuningUi = createTuningUi({
  $,
  t,
  getLang,
  escapeHtml,
  icon,
  state,
  log,
  toast,
  command,
  checked,
  supports,
  createDropdown,
  testRumbleWebHid,
});
const macrosUi = createMacrosUi({
  $,
  t,
  state,
  log,
  toast,
  checked,
  supports,
  card: tuningUi.card,
  hintEl: tuningUi.hintEl,
});
const testUi = createTestUi({
  $,
  t,
  getLang,
  fmtMs,
  escapeHtml,
  state,
  log,
  toast,
  checked,
  supports,
  testRumbleWebHid,
  stopRumbleRepeat,
  onPadVisibleChange(visible) {
    padVisible = visible;
    renderStatus();
  },
});
const flashUi = createFlashUi({
  $,
  t,
  escapeHtml,
  icon,
  fmtBytes,
  fmtSize,
  fmtMB,
  buildTimes,
  state,
  log,
  toast,
  pickDevice,
  renderUnlock,
  setUnlockStatus,
  rebootToSdp,
});

const profileDropdown = createDropdown(
  $("tuning-profile-dd"),
  PROFILES,
  state.tuningProfile,
  (i) => {
    state.tuningProfile = i;
    if (state.device) tuningUi.loadRecord().catch((e) => log(e.message));
  },
);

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
  if (tab === "test") testUi.startGamepadLoop();
  else testUi.stopGamepadLoop();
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
  testUi.startGamepadLoop();
  $("tab-test").scrollIntoView({ behavior: "smooth" });
};

function renderStatus() {
  tuningUi.syncTuningAvailability();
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

// ------------------------------------------------------------------ connect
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
  macrosUi.loadMacros().catch((e) => log(`macros: ${e.message}`));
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
            flashUi.refreshFlash();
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
        testUi
          .attachSwitchDevice(d)
          .catch((e) => log(`test WebHID: ${e.message}`));
      }
    }
    showTab("overview");
    toast(t("connectedToast"));
    await tuningUi.loadRecord().catch((e) => log(`tuning load: ${e.message}`));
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
  flashUi.refreshFlash();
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

// ------------------------------------------------------------------ lang / init
function applyLang() {
  const lang = getLang();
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
  tuningUi.buildTuningControls();
  tuningUi.syncTuningControls();
  macrosUi.buildMacroControls();
  profileDropdown?.setOptions(PROFILES, state.tuningProfile);
  flashUi.renderChecklist();
  flashUi.renderImageCard();
  flashUi.refreshFlash();
  testUi.renderButtonsGrid();
  tuningUi.renderCalibStatus();
}
$("lang-toggle").onclick = () => {
  setLang(LANGS[(LANGS.indexOf(getLang()) + 1) % LANGS.length]);
  applyLang();
};

$("mobile-block").hidden = !isMobile;
$("unsupported").hidden = isMobile || supported;
$("app").hidden = isMobile || !supported;
tuningUi.buildTuningControls();
applyLang();
tuningUi.syncTuningControls();
macrosUi.buildMacroControls();
showTab(null);
flashUi.refreshFlash();
if (supported) log("WebHID ready. Connect the controller over USB.", "ok");
else if (!isMobile) log("WebHID is not available in this browser", "warn");

// Build commit in the footer: the exact deployed commit stamped by the
// Pages workflow, falling back to the current main commit
const showBuildCommit = (sha) => {
  const el = document.getElementById("build-commit");
  const full = sha.trim();
  if (el && /^[0-9a-f]{40}$/.test(full)) {
    el.textContent = full.slice(0, 7);
    el.href = "https://github.com/kr3st1k/stadia-plus/commit/" + full;
    return true;
  }
  return false;
};
fetch("build-commit.txt", { cache: "no-store" })
  .then((r) => (r.ok ? r.text() : ""))
  .then((sha) => {
    if (showBuildCommit(sha)) return;
    return fetch("https://api.github.com/repos/kr3st1k/stadia-plus/commits/main", {
      headers: { Accept: "application/vnd.github.sha" },
    })
      .then((r) => (r.ok ? r.text() : ""))
      .then(showBuildCommit);
  })
  .catch(() => {});
