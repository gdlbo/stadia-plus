import {
  OP,
  CAP,
  KEY,
  OPTION,
  DEFAULT_RECORD,
  PROFILES,
  parseTelemetry,
  parseRecord,
  recordWrite,
  recordValid,
  exportRecord,
  importRecord,
  statusName,
} from "./protocol.js?v=20261224b";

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
const REMAP_GROUPS = [
  ["groupFace", [0, 1, 2, 3]],
  ["groupDpad", [11, 12, 13, 14]],
  ["groupBumpers", [4, 5, 6, 7]],
  ["groupSystem", [8, 9, 10, 15]],
];
const TURBO_ORDER = [0, 1, 2, 3, 4, 5, 6, 7, 11, 12, 13, 14, 8, 9, 10, 15];

export function createTuningUi(ctx) {
  const {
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
  } = ctx;

  const unitText = (u) =>
    u === " Hz"
      ? getLang() === "ru"
        ? " Гц"
        : " Hz"
      : u === " min"
        ? " " + t("idleUnit")
        : u;

  function hintEl(key) {
    const el = document.createElement("p");
    el.className = "muted small card-hint";
    el.textContent = t(key);
    return el;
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
      const v2 = supports(CAP.TUNING_V2);
      const parsed = parseRecord(
        await checked(
          v2 ? OP.SET_PROFILE_RECORD_V2 : OP.SET_PROFILE_RECORD,
          recordWrite(
            state.tuningProfile,
            0,
            v2 ? state.record : state.record.slice(0, 36),
          ),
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
      const payload = await checked(
        OP.CALIBRATE,
        step === 0 ? new Uint8Array(0) : new Uint8Array([step]),
      );
      log(`calibrate step ${step} -> ${payload[0] ?? 0}`, "ok");
      return true;
    } catch (e) {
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
    setCalibStatus("calibCenterRunning");
    $("calibrate-btn").disabled = true;
    try {
      let sawSampling = false;
      for (let i = 0; i < 40; i++) {
        await new Promise((r) => setTimeout(r, 250));
        const payload = await checked(OP.TELEMETRY).catch(() => null);
        const tel = payload && parseTelemetry(payload);
        if (tel?.calibration === 1) sawSampling = true;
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

  return {
    card,
    hintEl,
    buildTuningControls,
    syncTuningControls,
    syncTuningAvailability,
    renderCalibStatus,
    loadRecord,
  };
}
