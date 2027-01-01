// Detection & Target card: scan target, input method, region, confidence and
// mode-specific fields (text target, preset delay) plus Test Match.

import { button, cardTitle, checkbox, el, iconButton } from "../lib/dom";
import { icon } from "../icons";
import { inputMethodsFromStore } from "../lib/actions";
import { clamp, parseNumber } from "../lib/format";
import { markMacroEdited } from "../lib/macroEdit";
import { currentMacro, state, subscribe } from "../state";
import {
  clearTriggerImageFlow,
  pickRegionFlow,
  pickWindowFlow,
  refreshTargetOptions,
  refreshTargetStatus,
  runHealthCheck,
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

  const regionBtn = button(
    "Save Region",
    () => {
      void pickRegionFlow("trigger");
    },
    { iconName: "camera", class: "btn-sm" },
  );
  regionBtn.title = "Drag to capture a region; the crop becomes the template image";
  const clearBtn = button(
    "Clear",
    () => {
      void clearTriggerImageFlow();
    },
    { iconName: "eraser", class: "btn-sm" },
  );
  clearBtn.title = "Remove the saved region and template image";

  const wholeScreen = checkbox(
    "Scan entire target",
    false,
    (checked) => {
      if (updating) {
        return;
      }
      const macro = currentMacro();
      if (!macro) {
        return;
      }
      macro.trigger.scan_whole_screen = checked;
      markMacroEdited(["macro", "table"]);
    },
    { title: "Ignore the saved region and scan the entire target" },
  );

  const confInput = el("input", {
    type: "number",
    class: "input input-sm",
    min: 0,
    max: 100,
    step: 1,
    ariaLabel: "Confidence (%)",
    title: "Match threshold as a percentage (higher = stricter)",
    on: {
      change: () => {
        if (updating) {
          return;
        }
        const macro = currentMacro();
        if (!macro) {
          return;
        }
        const parsed = parseNumber(confInput.value);
        if (parsed === null) {
          sync();
          return;
        }
        const pct = clamp(parsed, 0, 100);
        macro.trigger.confidence = pct / 100;
        confInput.value = String(Math.round(pct));
        markMacroEdited(["macro", "table"]);
      },
    },
  });
  const confField = el(
    "div",
    { class: "field field-inline" },
    el("span", { class: "field-label", text: "Confidence (%):" }),
    el(
      "div",
      { class: "field-control" },
      confInput,
      el("span", { class: "field-hint", text: "%" }),
    ),
  );

  const regionRow = el(
    "div",
    { class: "row-wrap" },
    regionBtn,
    clearBtn,
    wholeScreen,
    confField,
  );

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

  const testBtn = button(
    "Test Match",
    () => {
      void testMatchFlow();
    },
    { iconName: "search", class: "btn-sm" },
  );

  container.classList.add("card");
  container.replaceChildren(
    cardTitle(
      "Detection & Target",
      iconButton(
        "activity",
        "Health Check",
        () => {
          void runHealthCheck();
        },
        { class: "icon-btn-sm icon-btn-ghost", title: "Health Check", ariaLabel: "Health Check" },
      ),
    ),
    el(
      "div",
      { class: "field" },
      el("span", { class: "field-label", text: "Scan target:" }),
      el(
        "div",
        { class: "row" },
        el("div", { class: "grow" }, targetSelect),
        refreshBtn,
        pickBtn,
      ),
    ),
    el("div", { class: "row" }, statusBadge),
    el(
      "div",
      { class: "field" },
      el("span", { class: "field-label", text: "Input method:" }),
      el("div", { class: "field-control" }, inputSelect),
    ),
    el("div", { class: "divider", role: "separator" }),
    regionRow,
    textRow,
    delayRow,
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
    const key = methods.map((item) => `${item.key}:${item.label}`).join("|");
    if (inputSelect.dataset.optionsKey !== key) {
      while (inputSelect.firstChild) {
        inputSelect.removeChild(inputSelect.firstChild);
      }
      for (const item of methods) {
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
        regionBtn.disabled = true;
        clearBtn.disabled = true;
        wholeScreen.classList.add("hidden");
        confField.classList.add("hidden");
        textRow.classList.add("hidden");
        delayRow.classList.add("hidden");
        regionRow.classList.add("hidden");
        testBtn.disabled = true;
        statusBadge.className = "target-status unknown";
        statusBadge.replaceChildren(el("span", { text: "" }));
        return;
      }
      const macroChanged = boundMacroName !== macro.name;
      boundMacroName = macro.name;
      targetSelect.disabled = false;
      inputSelect.disabled = false;
      testBtn.disabled = false;
      targetSelect.value = macro.trigger.target_window;
      inputSelect.value = macro.trigger.input_method;
      const mode = macro.trigger.mode;
      const imageMode = mode === "image" || mode === "image_absent";
      const textMode = mode === "text" || mode === "text_absent";
      const delayMode = mode === "delay";

      regionRow.classList.toggle("hidden", !(imageMode || textMode));
      regionBtn.classList.toggle("hidden", !(imageMode || textMode));
      regionBtn.disabled = !(imageMode || textMode);
      const regionLabel = regionBtn.querySelector(".btn-label");
      if (regionLabel) {
        regionLabel.textContent = imageMode ? "Save Region" : "Scan Region";
      }
      clearBtn.classList.toggle("hidden", !(imageMode || textMode));
      clearBtn.disabled = !(imageMode || textMode);
      wholeScreen.classList.toggle("hidden", !imageMode);
      confField.classList.toggle("hidden", !imageMode);
      textRow.classList.toggle("hidden", !textMode);
      delayRow.classList.toggle("hidden", !delayMode);

      if (document.activeElement !== wholeScreen.querySelector("input")) {
        const box = wholeScreen.querySelector<HTMLInputElement>("input");
        if (box) {
          box.checked = macro.trigger.scan_whole_screen;
        }
      }
      if (document.activeElement !== confInput) {
        confInput.value = String(Math.round(macro.trigger.confidence * 100));
      }
      if (document.activeElement !== textInput) {
        textInput.value = macro.trigger.target_text;
      }
      if (document.activeElement !== delayInput) {
        delayInput.value = String(macro.trigger.delay_seconds);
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
