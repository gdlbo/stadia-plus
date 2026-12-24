import {
  OP,
  CAP,
  MACRO_SLOTS,
  MACRO_MAX_STEPS,
  MACRO_SLOT_BYTES,
  MACRO_FORBIDDEN_BITS,
  macroSlotValid,
  encodeMacroSlot,
  decodeMacroSlot,
  macroWritePayloads,
} from "./protocol.js?v=20261224a";

export function createMacrosUi(ctx) {
  const { $, t, state, log, toast, checked, supports, card, hintEl } = ctx;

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

  return {
    loadMacros,
    buildMacroControls,
  };
}
