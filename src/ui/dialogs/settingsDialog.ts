// App Settings dialog: grouped settings sections, input method and theme
// selects, fonts, Catppuccin accent and the pause hotkey recorder.

import {
  button,
  checkbox,
  el,
  field,
  selectControl,
  wrapSelect,
  type Child,
} from "../../lib/dom";
import { inputMethodsFromStore } from "../../lib/actions";
import { deepClone } from "../../lib/actions";
import { clamp, parseNumber } from "../../lib/format";
import {
  applyFonts,
  applyTheme,
  CATPPUCCIN_ACCENTS,
  DEFAULT_EDITOR_FONT,
  DEFAULT_UI_FONT,
  EDITOR_FONT_PRESETS,
  isCatppuccinTheme,
  normalizeCatppuccinAccent,
  UI_FONT_PRESETS,
} from "../../theme";
import { state } from "../../state";
import * as api from "../../api";
import { errorMessage } from "../../api";
import { emitAll, reportError } from "../../appOps";
import { createHotkeyRecorder, normalizeHotkey } from "./advancedTriggerDialog";
import { openModal } from "./modal";

function settingsSection(title: string, ...children: Child[]): HTMLElement {
  return el(
    "section",
    { class: "settings-section" },
    el("div", { class: "settings-section-title", text: title }),
    ...children,
  );
}

function fontPresetList(id: string, values: string[]): HTMLDataListElement {
  return el(
    "datalist",
    { id },
    ...values.map((value) => el("option", { value })),
  );
}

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

    const numInput = (value: string, label: string, id: string, step = "any") =>
      el("input", {
        type: "number",
        id,
        class: "input",
        value,
        step,
        ariaLabel: label,
      });
    const captureInput = numInput(
      String(original.capture_interval),
      "Capture interval (sec)",
      "settings-capture",
    );
    const confidenceInput = numInput(
      String(Math.round(Number(original.default_confidence) * 100)),
      "Default confidence (%)",
      "settings-confidence",
      "1",
    );
    const cooldownInput = numInput(
      String(original.default_cooldown),
      "Default cooldown (sec)",
      "settings-cooldown",
    );
    const loopDelayInput = numInput(
      String(original.default_loop_delay),
      "Default loop delay (sec)",
      "settings-loop-delay",
    );
    const autosaveInput = numInput(
      String(original.autosave_seconds),
      "Autosave interval (sec)",
      "settings-autosave",
      "1",
    );
    const maxLogInput = numInput(
      String(original.max_log_entries),
      "Max log entries",
      "settings-max-log",
      "1",
    );

    const pauseRecorder = createHotkeyRecorder({
      value: String(original.pause_hotkey ?? ""),
      ariaLabel: "Pause hotkey",
      id: "settings-pause-hotkey",
      placeholder: "f9",
    });

    const uiFontInput = el("input", {
      type: "text",
      id: "settings-ui-font",
      class: "input",
      value: String(original.ui_font ?? DEFAULT_UI_FONT),
      ariaLabel: "UI font",
      placeholder: DEFAULT_UI_FONT,
      attrs: { list: "settings-ui-font-presets", autocomplete: "off" },
      on: { input: () => previewFonts() },
    });
    const editorFontInput = el("input", {
      type: "text",
      id: "settings-editor-font",
      class: "input",
      value: String(original.editor_font ?? DEFAULT_EDITOR_FONT),
      ariaLabel: "Editor font",
      placeholder: DEFAULT_EDITOR_FONT,
      attrs: { list: "settings-editor-font-presets", autocomplete: "off" },
      on: { input: () => previewFonts() },
    });

    const methods = inputMethodsFromStore(state.inputMethods);
    const methodSelect = selectControl(
      methods.map((item) => ({ value: item.key, label: item.label })),
      String(original.default_input_method),
      () => undefined,
      { ariaLabel: "Default input method", id: "settings-input-method" },
    );
    const themeNames = state.themes.length > 0 ? state.themes.map((t) => t.name) : [original.theme];
    const themeSelect = selectControl(
      themeNames.map((name) => ({ value: name, label: name })),
      String(original.theme),
      () => {
        updateAccentVisibility();
        previewTheme();
      },
      { ariaLabel: "Theme", id: "settings-theme" },
    );
    const accentSelect = selectControl(
      CATPPUCCIN_ACCENTS.map((accent) => ({ value: accent.key, label: accent.label })),
      normalizeCatppuccinAccent(original.catppuccin_accent),
      () => {
        previewTheme();
      },
      { ariaLabel: "Catppuccin accent", id: "settings-catppuccin-accent" },
    );
    const accentField = field("Catppuccin accent:", wrapSelect(accentSelect), {
      labelFor: "settings-catppuccin-accent",
    });

    function updateAccentVisibility(): void {
      accentField.classList.toggle("hidden", !isCatppuccinTheme(themeSelect.value));
    }

    function previewFonts(): void {
      applyFonts({ ui_font: uiFontInput.value, editor_font: editorFontInput.value });
    }

    function previewTheme(): void {
      const preview = state.themes.find((t) => t.name === themeSelect.value);
      if (preview) {
        applyTheme(preview, accentSelect.value);
      }
      previewFonts();
    }

    const checkedValue = (wrapper: HTMLElement): boolean => {
      const input = wrapper.querySelector<HTMLInputElement>("input");
      return Boolean(input?.checked);
    };

    const handle = openModal({
      title: "App Settings",
      size: "lg",
      body: [
        el(
          "div",
          { class: "dialog-form" },
          settingsSection(
            "Matching",
            grayscale,
            multiScale,
            el(
              "div",
              { class: "dialog-grid" },
              field("Capture interval (sec):", captureInput, { labelFor: "settings-capture" }),
            ),
          ),
          settingsSection(
            "Macro Defaults",
            el(
              "div",
              { class: "dialog-grid" },
              field("Default confidence (%):", confidenceInput, {
                labelFor: "settings-confidence",
              }),
              field("Default cooldown (sec):", cooldownInput, { labelFor: "settings-cooldown" }),
              field("Default loop delay (sec):", loopDelayInput, {
                labelFor: "settings-loop-delay",
              }),
              field("Default input method:", wrapSelect(methodSelect), {
                labelFor: "settings-input-method",
              }),
            ),
          ),
          settingsSection(
            "Hotkeys",
            field("Pause hotkey:", pauseRecorder.element, {
              labelFor: "settings-pause-hotkey",
              hint: "Click the field, then press a key combination. Esc cancels recording.",
            }),
          ),
          settingsSection(
            "Behavior and Storage",
            confirmDelete,
            el(
              "div",
              { class: "dialog-grid" },
              field("Autosave interval (sec):", autosaveInput, { labelFor: "settings-autosave" }),
              field("Max log entries:", maxLogInput, { labelFor: "settings-max-log" }),
            ),
          ),
          settingsSection(
            "Appearance",
            el(
              "div",
              { class: "dialog-grid" },
              field("Theme:", wrapSelect(themeSelect), {
                labelFor: "settings-theme",
                class: "field-span",
              }),
              accentField,
              field("UI font:", uiFontInput, {
                labelFor: "settings-ui-font",
                hint: "Menus, panels and dialogs. Pick a preset or type a font name.",
              }),
              field("Editor font:", editorFontInput, {
                labelFor: "settings-editor-font",
                hint: "Logs, code and key fields. Pick a preset or type a font name.",
              }),
            ),
          ),
          errorNode,
        ),
        fontPresetList("settings-ui-font-presets", UI_FONT_PRESETS),
        fontPresetList("settings-editor-font-presets", EDITOR_FONT_PRESETS),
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

    updateAccentVisibility();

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
      const rawPause = pauseRecorder.value().trim();
      let pauseHotkey = "";
      if (rawPause) {
        const normalized = normalizeHotkey(rawPause);
        if (normalized === null) {
          errorNode.textContent = "Invalid hotkey. Use combinations like ctrl+shift+f8.";
          errorNode.classList.remove("hidden");
          return;
        }
        pauseHotkey = normalized;
        try {
          const valid = await api.validateHotkey(pauseHotkey);
          if (!valid) {
            errorNode.textContent = "Invalid hotkey. Use combinations like ctrl+shift+f8.";
            errorNode.classList.remove("hidden");
            return;
          }
        } catch {
          // Validation is best effort when the backend is a scaffold stub.
        }
      }
      const next = deepClone(original);
      next.grayscale_matching = checkedValue(grayscale);
      next.multi_scale_matching = checkedValue(multiScale);
      next.confirm_delete = checkedValue(confirmDelete);
      next.capture_interval = Math.max(0.01, capture);
      next.default_confidence = clamp(confidence / 100, 0, 1);
      next.default_cooldown = Math.max(0, cooldown);
      next.default_loop_delay = Math.max(0, loopDelay);
      next.pause_hotkey = pauseHotkey;
      next.autosave_seconds = Math.max(1, Math.round(autosave));
      next.max_log_entries = Math.max(1, Math.round(maxLog));
      next.default_input_method = methodSelect.value;
      next.theme = themeSelect.value;
      next.ui_font = uiFontInput.value.trim() || DEFAULT_UI_FONT;
      next.editor_font = editorFontInput.value.trim() || DEFAULT_EDITOR_FONT;
      next.catppuccin_accent = normalizeCatppuccinAccent(accentSelect.value);
      try {
        const saved = await api.updateSettings(next);
        state.settings = saved;
        const theme = state.themes.find((t) => t.name === saved.theme);
        if (theme) {
          state.activeTheme = theme;
          applyTheme(theme, saved.catppuccin_accent);
        } else {
          try {
            const active = await api.getActiveTheme();
            state.activeTheme = active;
            applyTheme(active, saved.catppuccin_accent);
          } catch {
            applyTheme(state.activeTheme, saved.catppuccin_accent);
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
