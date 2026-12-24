import {
  OP,
  CAP,
  PROFILES,
  HOST_LOG_CLEAR,
  HOST_LOG_TRANSPORTS,
  HOST_LOG_PROFILES,
  HOST_LOG_RESULTS,
  parseHostLogPage,
  formatHostLog,
  formatHostLogBytes,
} from "./protocol.js?v=20261224a";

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

export function createTestUi(ctx) {
  const {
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
    onPadVisibleChange,
  } = ctx;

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
  let padVisible = false;
  let webHidPad = null;

  const diag = {
    pad: null,
    seen: new Set(),
    drift: null,
    driftSamples: null,
    hostLog: null,
    maxTravel: { lt: 0, rt: 0, l: 0, r: 0 },
    lastStamp: null,
    samples: [],
    hidSamples: [],
    hidLast: null,
    padId: null,
  };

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
      estimateMs: age.median + interval.median / 2,
    };
  }

  function diagExpected() {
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
      3: br & 0x08,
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
    const hasOut1 = (device.collections || []).some((c) =>
      (c.outputReports || []).some((r) => r.reportId === 0x01),
    );
    if (hasOut1) {
      const pkt = new Uint8Array(48);
      pkt[1] = 0x00;
      pkt[2] = 0x01;
      pkt[3] = 0x40;
      pkt[4] = 0x40;
      pkt[5] = 0x00;
      pkt[6] = 0x01;
      pkt[7] = 0x40;
      pkt[8] = 0x40;
      pkt[9] = 0x03;
      pkt[10] = 0x30;
      device
        .sendReport(0x01, pkt)
        .catch((e) => log(`test WebHID: report mode: ${e.message}`));
      const vib = new Uint8Array(pkt);
      vib[9] = 0x48;
      vib[10] = 0x01;
      device
        .sendReport(0x01, vib)
        .catch((e) => log(`test WebHID: vibration: ${e.message}`));
    }
  }
  function startGamepadLoop() {
    stopGamepadLoop();
    const fmt = (v) => `${v >= 0 ? "+" : "−"}${Math.abs(v).toFixed(2)}`;
    const tick = () => {
      gamepadRaf = requestAnimationFrame(tick);
      const freshWebHid =
        webHidPad && performance.now() - webHidPad.timestamp < 1000
          ? webHidPad
          : null;
      let pad = freshWebHid || [...navigator.getGamepads()].find(Boolean);
      if (
        pad &&
        pad.buttons.length > 18 &&
        /18d1/i.test(pad.id) &&
        /9400/.test(pad.id)
      ) {
        const buttons = [...pad.buttons];
        [buttons[17], buttons[18]] = [buttons[18], buttons[17]];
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
        onPadVisibleChange(padVisible);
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
      const stateKey = pressedNames.join("|") + getLang();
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

  return {
    renderButtonsGrid,
    attachSwitchDevice,
    startGamepadLoop,
    stopGamepadLoop,
  };
}
