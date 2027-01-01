// App Settings dialog: all settings fields, input method and theme selects.

import { button, checkbox, el, field, selectControl, wrapSelect } from "../../lib/dom";
import { inputMethodsFromStore } from "../../lib/actions";
import { deepClone } from "../../lib/actions";
import { clamp, parseNumber } from "../../lib/format";
import { applyTheme } from "../../theme";
import { state } from "../../state";
import * as api from "../../api";
import { errorMessage } from "../../api";
import { emitAll, reportError } from "../../appOps";
import { openModal } from "./modal";

export function openSettingsDialog(): Promise<void> {
  return new Promise((resolve) => {
    const original = deepClone(state.settings);
    const originalTheme = state.activeTheme;
    const errorNode = el("div", { class: "modal-error hidden" });

    const grayscale = checkbox(
      "Grayscale image matching (faster, recommended)",
      Boolean(original.grayscale_matching),
      () => undefined,
    );
    const multiScale = checkbox(
      "Multi-scale matching",
      Boolean(original.multi_scale_matching),
      () => undefined,
      {
        title:
          "If a template misses at its native size, retry at 90% and 110%. " +
          "Helps when the target window was resized. Slightly slower.",
      },
    );
    const confirmDelete = checkbox(
      "Confirm before deleting profiles/macros",
      Boolean(original.confirm_delete),
      () => undefined,
    );

    const numInput = (value: string, label: string, step = "any") =>
      el("input", {
        type: "number",
        class: "input",
        value,
        step,
        ariaLabel: label,
      });
    const captureInput = numInput(String(original.capture_interval), "Capture interval (sec)");
    const confidenceInput = numInput(
      String(Math.round(Number(original.default_confidence) * 100)),
      "Default confidence (%)",
      "1",
    );
    const cooldownInput = numInput(String(original.default_cooldown), "Default cooldown (sec)");
    const loopDelayInput = numInput(
      String(original.default_loop_delay),
      "Default loop delay (sec)",
    );
    const pauseHotkeyInput = el("input", {
      type: "text",
      class: "input",
      value: String(original.pause_hotkey ?? ""),
      ariaLabel: "Pause hotkey",
    });
    const autosaveInput = numInput(String(original.autosave_seconds), "Autosave interval (sec)", "1");
    const maxLogInput = numInput(String(original.max_log_entries), "Max log entries", "1");

    const methods = inputMethodsFromStore(state.inputMethods);
    const methodSelect = selectControl(
      methods.map((item) => ({ value: item.key, label: item.label })),
      String(original.default_input_method),
      () => undefined,
      { ariaLabel: "Default input method" },
    );
    const themeNames = state.themes.length > 0 ? state.themes.map((t) => t.name) : [original.theme];
    const themeSelect = selectControl(
      themeNames.map((name) => ({ value: name, label: name })),
      String(original.theme),
      (value) => {
        const preview = state.themes.find((t) => t.name === value);
        if (preview) {
          applyTheme(preview);
        }
      },
      { ariaLabel: "Theme" },
    );

    const checkedValue = (wrapper: HTMLElement): boolean => {
      const input = wrapper.querySelector<HTMLInputElement>("input");
      return Boolean(input?.checked);
    };

    const handle = openModal({
      title: "App Settings",
      size: "md",
      body: [
        el(
          "div",
          { class: "dialog-form" },
          grayscale,
          multiScale,
          confirmDelete,
          el(
            "div",
            { class: "dialog-grid" },
            field("Capture interval (sec):", captureInput, { labelFor: "settings-capture" }),
            field("Default confidence (%):", confidenceInput, {
              labelFor: "settings-confidence",
            }),
            field("Default cooldown (sec):", cooldownInput, { labelFor: "settings-cooldown" }),
            field("Default loop delay (sec):", loopDelayInput, {
              labelFor: "settings-loop-delay",
            }),
            field("Pause hotkey:", pauseHotkeyInput, { labelFor: "settings-pause-hotkey" }),
            field("Autosave interval (sec):", autosaveInput, { labelFor: "settings-autosave" }),
            field("Max log entries:", maxLogInput, { labelFor: "settings-max-log" }),
            field("Default input method:", wrapSelect(methodSelect)),
            field("Theme:", wrapSelect(themeSelect), { class: "field-span" }),
          ),
          errorNode,
        ),
      ],
      footer: null,
      onClose: () => {
        applyTheme(state.activeTheme ?? originalTheme);
        resolve();
      },
      onEnter: () => {
        void save();
      },
    });

    const save = async () => {
      errorNode.classList.add("hidden");
      const capture = parseNumber(captureInput.value);
      const confidence = parseNumber(confidenceInput.value);
      const cooldown = parseNumber(cooldownInput.value);
      const loopDelay = parseNumber(loopDelayInput.value);
      const autosave = parseNumber(autosaveInput.value);
      const maxLog = parseNumber(maxLogInput.value);
      if (
        capture === null ||
        confidence === null ||
        cooldown === null ||
        loopDelay === null ||
        autosave === null ||
        maxLog === null
      ) {
        errorNode.textContent = "Please enter valid numbers.";
        errorNode.classList.remove("hidden");
        return;
      }
      const next = deepClone(original);
      next.grayscale_matching = checkedValue(grayscale);
      next.multi_scale_matching = checkedValue(multiScale);
      next.confirm_delete = checkedValue(confirmDelete);
      next.capture_interval = Math.max(0.01, capture);
      next.default_confidence = clamp(confidence / 100, 0, 1);
      next.default_cooldown = Math.max(0, cooldown);
      next.default_loop_delay = Math.max(0, loopDelay);
      next.pause_hotkey = pauseHotkeyInput.value.trim();
      next.autosave_seconds = Math.max(1, Math.round(autosave));
      next.max_log_entries = Math.max(1, Math.round(maxLog));
      next.default_input_method = methodSelect.value;
      next.theme = themeSelect.value;
      try {
        const saved = await api.updateSettings(next);
        state.settings = saved;
        const theme = state.themes.find((t) => t.name === saved.theme);
        if (theme) {
          state.activeTheme = theme;
          applyTheme(theme);
        } else {
          try {
            const active = await api.getActiveTheme();
            state.activeTheme = active;
            applyTheme(active);
          } catch {
            applyTheme(state.activeTheme);
          }
        }
        handle.close();
        emitAll();
      } catch (error) {
        errorNode.textContent = errorMessage(error);
        errorNode.classList.remove("hidden");
        reportError("Settings Save Failed", error);
      }
    };

    handle.setFooter([
      button("Save", () => {
        void save();
      }, { variant: "primary", iconName: "check" }),
      button(
        "Cancel",
        () => {
          handle.close();
        },
        { variant: "ghost", iconName: "x" },
      ),
    ]);
    handle.footer.classList.remove("hidden");
  });
}
