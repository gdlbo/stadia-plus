import {
  SDP_ID,
  FLASHLOADER_ID,
  validateImage,
  MIN_FLASH_BATTERY_PERCENT,
  flashBatteryCheck,
} from "./protocol.js?v=20261224a";
import {
  WebHidTransport,
  loadFlashloader,
  Flashloader,
} from "./flasher.js?v=20261224a";

const FLASHLOADER_FILES = [
  ["flashloader", "restricted_ivt_flashloader.bin", 100672],
  ["fcbVendor", "flashloader_fcb_get_vendor_id.bin", 512],
  ["fcbW25q", "flashloader_fcb_w25q128jw.bin", 512],
];

export function createFlashUi(ctx) {
  const {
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
  } = ctx;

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
    if (
      state.flashing &&
      document.visibilityState === "visible" &&
      !state.wakeLock
    ) {
      acquireWakeLock();
    }
  });
  function warnUnload(e) {
    e.preventDefault();
    e.returnValue = "";
  }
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

  return {
    renderChecklist,
    renderImageCard,
    refreshFlash,
  };
}
