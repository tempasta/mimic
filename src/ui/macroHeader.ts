// Sticky macro header: name, trigger type, live state badge and run controls.

import { button, cardTitle, el, wrapSelect } from "../lib/dom";
import { icon } from "../icons";
import { triggerModesFromStore } from "../lib/actions";
import { markMacroEdited } from "../lib/macroEdit";
import {
  activeProfileName,
  currentMacro,
  state,
  subscribe,
  workerFor,
} from "../state";
import {
  commitMacroRename,
  runOnceFlow,
  startMacroFlow,
  stopMacroFlow,
} from "../appOps";

const STATE_LABELS: Record<string, string> = {
  off: "OFF",
  on: "ON",
  run: "RUN",
  cd: "CD",
};

export function mountMacroHeader(container: HTMLElement): void {
  let boundMacroName = "";
  let updating = false;

  const nameInput = el("input", {
    type: "text",
    id: "macro-name-input",
    class: "input name-input",
    ariaLabel: "Macro name",
    title: "Macro name",
    placeholder: "Macro name",
  });
  const dirtyDot = el("span", { class: "dirty-dot hidden", title: "Unsaved changes" });
  const badge = el("span", { class: "badge badge-off", text: "OFF" });
  const startStopBtn = button(
    "Start Macro",
    () => {
      const macro = currentMacro();
      if (!macro) {
        return;
      }
      const worker = workerFor(activeProfileName(), macro.name);
      if (worker && worker.state !== "off") {
        void stopMacroFlow(macro.name);
      } else {
        void startMacroFlow(macro.name);
      }
    },
    { iconName: "play", variant: "success" },
  );
  const runOnceBtn = button(
    "Run Once",
    () => {
      const macro = currentMacro();
      if (macro) {
        void runOnceFlow(macro.name);
      }
    },
    { iconName: "skip-forward" },
  );
  const modeSelect = el("select", {
    id: "macro-mode-select",
    class: "select mode-select",
    ariaLabel: "Trigger type",
    title: "Trigger type",
    on: {
      change: () => {
        if (updating) {
          return;
        }
        const macro = currentMacro();
        if (!macro) {
          return;
        }
        macro.trigger.mode = modeSelect.value;
        markMacroEdited(["macro", "table", "target"]);
      },
    },
  });

  nameInput.addEventListener("change", () => {
    if (updating || !boundMacroName) {
      return;
    }
    void commitMacroRename(boundMacroName, nameInput.value);
  });
  nameInput.addEventListener("keydown", (event) => {
    if (event.key === "Enter") {
      nameInput.blur();
    } else if (event.key === "Escape") {
      const macro = currentMacro();
      nameInput.value = macro?.name ?? "";
      nameInput.blur();
    }
  });

  container.replaceChildren(
    cardTitle("Macro", badge),
    el(
      "div",
      { class: "macro-header-row" },
      el(
        "div",
        { class: "macro-field" },
        el("label", { class: "field-label", for: "macro-name-input", text: "Name:" }),
        nameInput,
        dirtyDot,
      ),
      el(
        "div",
        { class: "macro-field" },
        el("label", { class: "field-label", for: "macro-mode-select", text: "Trigger Type:" }),
        wrapSelect(modeSelect),
      ),
      el("div", { class: "spacer" }),
      el("div", { class: "macro-header-actions" }, startStopBtn, runOnceBtn),
    ),
  );

  const update = () => {
    const macro = currentMacro();
    updating = true;
    try {
      if (!macro) {
        boundMacroName = "";
        nameInput.value = "";
        nameInput.disabled = true;
        modeSelect.disabled = true;
        startStopBtn.disabled = true;
        runOnceBtn.disabled = true;
        badge.textContent = "OFF";
        badge.className = "badge badge-off";
        dirtyDot.classList.add("hidden");
        return;
      }
      nameInput.disabled = false;
      modeSelect.disabled = false;
      startStopBtn.disabled = false;
      runOnceBtn.disabled = false;
      if (document.activeElement !== nameInput) {
        nameInput.value = macro.name;
      }
      boundMacroName = macro.name;
      const modes = triggerModesFromStore(state.triggerModes);
      const mode = macro.trigger.mode;
      const allModes = modes.some((item) => item.key === mode)
        ? modes
        : [{ key: mode, label: mode }, ...modes];
      const optionsKey = allModes.map((item) => `${item.key}:${item.label}`).join("|");
      if (modeSelect.dataset.optionsKey !== optionsKey) {
        while (modeSelect.firstChild) {
          modeSelect.removeChild(modeSelect.firstChild);
        }
        for (const item of allModes) {
          modeSelect.appendChild(el("option", { value: item.key, text: item.label }));
        }
        modeSelect.dataset.optionsKey = optionsKey;
      }
      modeSelect.value = mode;
      const worker = workerFor(activeProfileName(), macro.name);
      const runnerState = worker?.state ?? "off";
      badge.textContent = STATE_LABELS[runnerState] ?? "OFF";
      badge.className = `badge badge-${runnerState}`;
      badge.title =
        runnerState === "cd" && worker
          ? `Cooldown ${worker.cooldown_remaining.toFixed(1)}s`
          : (STATE_LABELS[runnerState] ?? "OFF");
      const running = runnerState !== "off";
      const labelSpan = startStopBtn.querySelector(".btn-label");
      if (labelSpan) {
        labelSpan.textContent = running ? "Stop Macro" : "Start Macro";
      }
      startStopBtn.classList.toggle("btn-success", !running);
      startStopBtn.classList.toggle("btn-danger", running);
      const iconHost = startStopBtn.querySelector("svg");
      if (iconHost) {
        iconHost.replaceWith(icon(running ? "square" : "play", 14));
      }
      dirtyDot.classList.toggle("hidden", !state.dirty);
    } finally {
      updating = false;
    }
  };

  update();
  subscribe(["macro", "runner", "titlebar", "table"], update);
}
