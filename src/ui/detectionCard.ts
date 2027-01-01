// Detection & Target card: scan target, input method, region, confidence and
// mode-specific fields (text target, preset delay) plus Test Match.

import { button, cardTitle, el, wrapSelect } from "../lib/dom";
import { icon } from "../icons";
import { inputMethodsFromStore } from "../lib/actions";
import { parseNumber } from "../lib/format";
import { markMacroEdited } from "../lib/macroEdit";
import { currentMacro, state, subscribe } from "../state";
import {
  pickWindowFlow,
  refreshTargetOptions,
  refreshTargetStatus,
  testMatchFlow,
} from "../appOps";

export function mountDetectionCard(container: HTMLElement): void {
  let updating = false;
  let boundMacroName = "";

  const targetSelect = el("select", {
    class: "select",
    ariaLabel: "Scan target",
    title: "Window or monitor the macro scans for its trigger",
    on: {
      change: () => {
        if (updating) {
          return;
        }
        const macro = currentMacro();
        if (!macro) {
          return;
        }
        macro.trigger.target_window = targetSelect.value;
        markMacroEdited(["macro", "table", "target"]);
        void refreshTargetStatus();
      },
    },
  });

  const refreshBtn = button(
    "Refresh",
    () => {
      void refreshTargetOptions();
    },
    { iconName: "refresh-cw", class: "btn-sm" },
  );
  refreshBtn.title = "Reload the list of open windows";
  const pickBtn = button(
    "Pick...",
    () => {
      void pickWindowFlow();
    },
    { iconName: "crosshair", class: "btn-sm" },
  );
  pickBtn.title = "Click a window on screen to use it as the scan target";

  const statusBadge = el("span", {
    class: "target-status unknown",
    title: "Whether the selected scan target is currently available",
  });

  const inputSelect = el("select", {
    class: "select",
    ariaLabel: "Input method",
    title: "How mouse/keyboard actions are sent to the target window",
    on: {
      change: () => {
        if (updating) {
          return;
        }
        const macro = currentMacro();
        if (!macro) {
          return;
        }
        macro.trigger.input_method = inputSelect.value;
        markMacroEdited(["macro", "table"]);
      },
    },
  });

  const textInput = el("input", {
    type: "text",
    class: "input",
    ariaLabel: "Text to find",
    title: "Text to look for inside the scan region",
    placeholder: "Text to find",
    on: {
      input: () => {
        if (updating) {
          return;
        }
        const macro = currentMacro();
        if (!macro) {
          return;
        }
        macro.trigger.target_text = textInput.value;
        markMacroEdited(["macro", "table"], true);
      },
    },
  });
  const textRow = el(
    "div",
    { class: "field" },
    el("span", { class: "field-label", text: "Text to find:" }),
    el("div", { class: "field-control" }, textInput),
  );

  const delayInput = el("input", {
    type: "number",
    class: "input input-sm",
    min: 0,
    step: 0.1,
    ariaLabel: "Preset delay",
    title: "Seconds to wait before the macro fires once",
    on: {
      change: () => {
        if (updating) {
          return;
        }
        const macro = currentMacro();
        if (!macro) {
          return;
        }
        const parsed = parseNumber(delayInput.value);
        if (parsed === null) {
          sync();
          return;
        }
        macro.trigger.delay_seconds = Math.max(0, parsed);
        markMacroEdited(["macro", "table"]);
      },
    },
  });
  const delayRow = el(
    "div",
    { class: "field field-inline" },
    el("span", { class: "field-label", text: "Preset delay:" }),
    el(
      "div",
      { class: "field-control" },
      delayInput,
      el("span", { class: "field-hint", text: "s" }),
    ),
  );

  const cooldownInput = el("input", {
    type: "number",
    class: "input input-sm",
    min: 0,
    step: 0.1,
    ariaLabel: "Cooldown (s)",
    title: "Minimum time between two successful runs",
    on: {
      change: () => {
        if (updating) {
          return;
        }
        const macro = currentMacro();
        if (!macro) {
          return;
        }
        const parsed = parseNumber(cooldownInput.value);
        if (parsed === null) {
          sync();
          return;
        }
        macro.trigger.cooldown_seconds = Math.max(0, parsed);
        markMacroEdited(["macro", "table"]);
      },
    },
  });
  const loopDelayInput = el("input", {
    type: "number",
    class: "input input-sm",
    min: 0,
    step: 0.1,
    ariaLabel: "Loop delay (s)",
    title: "Pause between scan loops of the macro",
    on: {
      change: () => {
        if (updating) {
          return;
        }
        const macro = currentMacro();
        if (!macro) {
          return;
        }
        const parsed = parseNumber(loopDelayInput.value);
        if (parsed === null) {
          sync();
          return;
        }
        macro.trigger.loop_delay = Math.max(0, parsed);
        markMacroEdited(["macro", "table"]);
      },
    },
  });
  const timingRow = el(
    "div",
    { class: "timing-row" },
    el(
      "div",
      { class: "field" },
      el("span", { class: "field-label", text: "Cooldown (s):" }),
      el("div", { class: "field-control" }, cooldownInput),
    ),
    el(
      "div",
      { class: "field" },
      el("span", { class: "field-label", text: "Loop delay (s):" }),
      el("div", { class: "field-control" }, loopDelayInput),
    ),
  );

  const testBtn = button(
    "Test Match",
    () => {
      void testMatchFlow();
    },
    { iconName: "search", class: "btn-sm" },
  );

  container.classList.add("card");
  container.replaceChildren(
    cardTitle("Detection & Target"),
    el(
      "div",
      { class: "field" },
      el("span", { class: "field-label", text: "Scan target:" }),
      el(
        "div",
        { class: "row" },
        el("div", { class: "grow" }, wrapSelect(targetSelect)),
        refreshBtn,
        pickBtn,
      ),
    ),
    el("div", { class: "row" }, statusBadge),
    el(
      "div",
      { class: "field" },
      el("span", { class: "field-label", text: "Input method:" }),
      el("div", { class: "field-control" }, wrapSelect(inputSelect)),
    ),
    el("div", { class: "divider", role: "separator" }),
    textRow,
    delayRow,
    timingRow,
    el("div", { class: "row" }, testBtn),
  );

  const syncTargetOptions = () => {
    const macro = currentMacro();
    const target = macro?.trigger.target_window ?? "";
    const options = state.targetOptions.slice();
    if (target && !options.some((item) => item.value === target)) {
      options.unshift({ value: target, label: target, kind: "window" });
    }
    if (options.length === 0 && target) {
      options.push({ value: target, label: target, kind: "window" });
    }
    const key = options.map((item) => `${item.value}:${item.label}`).join("|");
    if (targetSelect.dataset.optionsKey !== key) {
      while (targetSelect.firstChild) {
        targetSelect.removeChild(targetSelect.firstChild);
      }
      for (const item of options) {
        targetSelect.appendChild(el("option", { value: item.value, text: item.label }));
      }
      targetSelect.dataset.optionsKey = key;
    }
    targetSelect.value = target;
  };

  const syncInputOptions = () => {
    const methods = inputMethodsFromStore(state.inputMethods);
    const current = currentMacro()?.trigger.input_method ?? "";
    const allMethods = methods.some((item) => item.key === current)
      ? methods
      : current
        ? [{ key: current, label: current }, ...methods]
        : methods;
    const key = allMethods.map((item) => `${item.key}:${item.label}`).join("|");
    if (inputSelect.dataset.optionsKey !== key) {
      while (inputSelect.firstChild) {
        inputSelect.removeChild(inputSelect.firstChild);
      }
      for (const item of allMethods) {
        inputSelect.appendChild(el("option", { value: item.key, text: item.label }));
      }
      inputSelect.dataset.optionsKey = key;
    }
  };

  const sync = () => {
    const macro = currentMacro();
    updating = true;
    try {
      syncTargetOptions();
      syncInputOptions();
      if (!macro) {
        boundMacroName = "";
        targetSelect.disabled = true;
        inputSelect.disabled = true;
        textRow.classList.add("hidden");
        delayRow.classList.add("hidden");
        cooldownInput.disabled = true;
        loopDelayInput.disabled = true;
        testBtn.disabled = true;
        statusBadge.className = "target-status unknown";
        statusBadge.replaceChildren(el("span", { text: "" }));
        return;
      }
      const macroChanged = boundMacroName !== macro.name;
      boundMacroName = macro.name;
      targetSelect.disabled = false;
      inputSelect.disabled = false;
      cooldownInput.disabled = false;
      loopDelayInput.disabled = false;
      testBtn.disabled = false;
      targetSelect.value = macro.trigger.target_window;
      inputSelect.value = macro.trigger.input_method;
      const mode = macro.trigger.mode;
      const textMode = mode === "text" || mode === "text_absent";
      const delayMode = mode === "delay";

      textRow.classList.toggle("hidden", !textMode);
      delayRow.classList.toggle("hidden", !delayMode);

      if (document.activeElement !== textInput) {
        textInput.value = macro.trigger.target_text;
      }
      if (document.activeElement !== delayInput) {
        delayInput.value = String(macro.trigger.delay_seconds);
      }
      if (document.activeElement !== cooldownInput) {
        cooldownInput.value = String(macro.trigger.cooldown_seconds);
      }
      if (document.activeElement !== loopDelayInput) {
        loopDelayInput.value = String(macro.trigger.loop_delay);
      }

      if (macroChanged) {
        void refreshTargetStatus();
      }
    } finally {
      updating = false;
    }
  };

  const syncStatus = () => {
    const macro = currentMacro();
    const status = state.targetStatus;
    statusBadge.replaceChildren();
    if (!macro) {
      statusBadge.className = "target-status unknown";
      return;
    }
    if (!status) {
      statusBadge.className = "target-status unknown";
      statusBadge.appendChild(icon("target", 12));
      statusBadge.appendChild(el("span", { text: "checking..." }));
      return;
    }
    statusBadge.className = `target-status ${status.ok ? "ok" : "err"}`;
    statusBadge.title = status.reason ?? status.label;
    statusBadge.appendChild(icon(status.ok ? "check-circle" : "alert-circle", 12));
    statusBadge.appendChild(
      el("span", { text: status.label || (status.ok ? "target found" : "target not found") }),
    );
  };

  sync();
  syncStatus();
  subscribe(["macro", "table", "target", "settings"], sync);
  subscribe("target", syncStatus);
}
