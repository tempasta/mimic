// Advanced Trigger dialog: trigger mode, match mode, regex, fire-once, extra
// templates, max cycles, stop minutes, action delay and macro hotkey.

import { open } from "@tauri-apps/plugin-dialog";
import {
  button,
  checkbox,
  el,
  field,
  iconButton,
  selectControl,
  setChildren,
  wrapSelect,
} from "../../lib/dom";
import { parseNumber } from "../../lib/format";
import { triggerModesFromStore } from "../../lib/actions";
import { state } from "../../state";
import * as api from "../../api";
import { errorMessage } from "../../api";
import type { AdvancedTriggerPatch, Macro } from "../../types";
import { openModal } from "./modal";

// Shared key-press hotkey recorder. Canonical strings match the backend
// parser in src-tauri/src/runner/hotkeys.rs: lowercase modifiers sorted as
// alt, ctrl, shift, win, followed by a lowercase key token.

const CANONICAL_MODIFIER_ORDER = ["alt", "ctrl", "shift", "win"];

const HOTKEY_SPECIAL_TOKENS: Record<string, string> = {
  space: "space",
  tab: "tab",
  enter: "enter",
  return: "enter",
  esc: "esc",
  escape: "esc",
  backspace: "backspace",
  delete: "delete",
  insert: "insert",
  home: "home",
  end: "end",
  pageup: "pageup",
  pagedown: "pagedown",
  up: "up",
  down: "down",
  left: "left",
  right: "right",
  pause: "pause",
};

const EVENT_KEY_TOKENS: Record<string, string> = {
  " ": "space",
  spacebar: "space",
  tab: "tab",
  enter: "enter",
  backspace: "backspace",
  delete: "delete",
  insert: "insert",
  home: "home",
  end: "end",
  pageup: "pageup",
  pagedown: "pagedown",
  arrowup: "up",
  arrowdown: "down",
  arrowleft: "left",
  arrowright: "right",
  pause: "pause",
};

const MODIFIER_EVENT_KEYS = new Set(["control", "alt", "shift", "meta", "os", "altgraph"]);
const MODIFIER_LABELS: Record<string, string> = {
  alt: "Alt",
  ctrl: "Ctrl",
  shift: "Shift",
  win: "Win",
};

function isFunctionKey(token: string): boolean {
  return /^f([1-9]|1[0-9]|2[0-4])$/.test(token);
}

export function normalizeHotkey(spec: string): string | null {
  const parts = spec
    .split("+")
    .map((part) => part.trim().toLowerCase())
    .filter((part) => part.length > 0);
  if (parts.length === 0) {
    return null;
  }
  const mods = new Set<string>();
  let key: string | null = null;
  for (const part of parts) {
    if (part === "ctrl" || part === "control") {
      mods.add("ctrl");
    } else if (part === "alt" || part === "shift" || part === "win") {
      mods.add(part);
    } else if (HOTKEY_SPECIAL_TOKENS[part]) {
      key = HOTKEY_SPECIAL_TOKENS[part];
    } else if (isFunctionKey(part)) {
      key = part;
    } else if (/^[a-z0-9]$/.test(part)) {
      key = part;
    } else {
      return null;
    }
  }
  if (!key) {
    return null;
  }
  const ordered = CANONICAL_MODIFIER_ORDER.filter((mod) => mods.has(mod));
  return [...ordered, key].join("+");
}

function modifiersFromEvent(event: KeyboardEvent): string[] {
  const active = new Set<string>();
  if (event.altKey) {
    active.add("alt");
  }
  if (event.ctrlKey) {
    active.add("ctrl");
  }
  if (event.shiftKey) {
    active.add("shift");
  }
  if (event.metaKey) {
    active.add("win");
  }
  return CANONICAL_MODIFIER_ORDER.filter((mod) => active.has(mod));
}

function tokenFromEvent(event: KeyboardEvent): string | null {
  const key = event.key;
  if (!key) {
    return null;
  }
  const lower = key.toLowerCase();
  if (EVENT_KEY_TOKENS[lower]) {
    return EVENT_KEY_TOKENS[lower];
  }
  if (isFunctionKey(lower)) {
    return lower;
  }
  if (/^[a-z0-9]$/.test(lower)) {
    return lower;
  }
  return null;
}

function describeCombo(mods: string[], key: string | null): string {
  const parts = mods.map((mod) => MODIFIER_LABELS[mod] ?? mod);
  if (key) {
    parts.push(key.toUpperCase());
  }
  return parts.join(" + ");
}

export interface HotkeyRecorderOptions {
  value: string;
  ariaLabel: string;
  id?: string;
  placeholder?: string;
  onChange?: (value: string) => void;
}

export interface HotkeyRecorder {
  element: HTMLElement;
  input: HTMLInputElement;
  value: () => string;
  setValue: (value: string) => void;
  isRecording: () => boolean;
  cancelRecording: () => void;
  focus: () => void;
}

export function createHotkeyRecorder(options: HotkeyRecorderOptions): HotkeyRecorder {
  const defaultPlaceholder = options.placeholder ?? "Click to record";
  let current = normalizeHotkey(options.value) ?? options.value.trim();
  let recording = false;
  let clearButton: HTMLButtonElement | null = null;

  const status = el("span", {
    class: "hotkey-recorder-status",
    attrs: { "aria-live": "polite" },
  });
  const input = el("input", {
    type: "text",
    id: options.id,
    class: "input hotkey-recorder-input",
    readOnly: true,
    ariaLabel: options.ariaLabel,
    placeholder: defaultPlaceholder,
    attrs: {
      "aria-description": "Click or focus, then press a key combination. Escape cancels.",
    },
  });
  const element = el("div", { class: "hotkey-recorder" });

  function updateClearState(): void {
    if (clearButton) {
      clearButton.disabled = current === "";
    }
  }

  function showRecordedState(): void {
    input.placeholder = defaultPlaceholder;
    input.value = current;
    const invalid = current !== "" && normalizeHotkey(current) === null;
    element.classList.toggle("invalid", invalid);
    updateClearState();
  }

  function stopRecording(): void {
    recording = false;
    element.classList.remove("recording");
    showRecordedState();
  }

  function startRecording(): void {
    if (recording) {
      return;
    }
    recording = true;
    element.classList.remove("invalid");
    element.classList.add("recording");
    input.value = "";
    input.placeholder = "Press keys...";
    status.textContent = "Recording. Hold modifiers and press a key. Esc cancels.";
    updateClearState();
  }

  function cancelRecording(): void {
    if (!recording) {
      return;
    }
    stopRecording();
    status.textContent = "Recording cancelled. Hotkey unchanged.";
  }

  function setValue(value: string): void {
    const trimmed = value.trim();
    current = normalizeHotkey(trimmed) ?? trimmed;
    showRecordedState();
    status.textContent =
      current !== "" && normalizeHotkey(current) === null ? "Unsupported hotkey format." : "";
    options.onChange?.(current);
  }

  clearButton = iconButton(
    "x",
    "Clear hotkey",
    () => {
      stopRecording();
      setValue("");
    },
    { size: 12, class: "icon-btn-sm icon-btn-ghost" },
  );
  const row = el("div", { class: "hotkey-recorder-row" }, input, clearButton);
  element.appendChild(row);
  element.appendChild(status);

  input.addEventListener("focus", () => {
    startRecording();
  });
  input.addEventListener("blur", () => {
    if (recording) {
      stopRecording();
      status.textContent = "";
    }
  });
  input.addEventListener("click", () => {
    if (!recording) {
      startRecording();
    }
  });
  input.addEventListener("keydown", (event) => {
    if (!recording) {
      if (event.key === "Enter" || event.key === " " || event.key === "F2") {
        event.preventDefault();
        event.stopPropagation();
        startRecording();
      }
      return;
    }
    event.preventDefault();
    event.stopPropagation();
    if (event.key === "Escape") {
      cancelRecording();
      return;
    }
    const mods = modifiersFromEvent(event);
    const keyLower = event.key.toLowerCase();
    if (MODIFIER_EVENT_KEYS.has(keyLower)) {
      status.textContent =
        mods.length > 0
          ? `Recording: ${describeCombo(mods, null)} + ...`
          : "Recording. Hold modifiers and press a key. Esc cancels.";
      return;
    }
    const token = tokenFromEvent(event);
    if (!token) {
      status.textContent = "Unsupported key. Use letters, digits, F1-F24, or a named key.";
      return;
    }
    const combo = [...mods, token].join("+");
    current = combo;
    recording = false;
    element.classList.remove("recording");
    element.classList.remove("invalid");
    input.placeholder = defaultPlaceholder;
    input.value = combo;
    status.textContent = "";
    updateClearState();
    options.onChange?.(combo);
  });

  showRecordedState();
  if (current !== "" && normalizeHotkey(current) === null) {
    status.textContent = "Unsupported hotkey format.";
  }

  return {
    element,
    input,
    value: () => current,
    setValue,
    isRecording: () => recording,
    cancelRecording,
    focus: () => input.focus(),
  };
}

export function openAdvancedTriggerDialog(
  macro: Macro,
  profileName: string,
): Promise<Macro | null> {
  return new Promise((resolve) => {
    let result: Macro | null = null;
    const trigger = macro.trigger;
    const extras = [...trigger.template_paths];
    let selectedExtra = -1;

    const errorNode = el("div", { class: "modal-error hidden" });
    const modes = triggerModesFromStore(state.triggerModes);
    const modeSelect = selectControl(
      modes.map((item) => ({ value: item.key, label: item.label })),
      trigger.mode,
      () => undefined,
      { ariaLabel: "Trigger mode" },
    );
    const matchSelect = selectControl(
      [
        { value: "any", label: "any" },
        { value: "all", label: "all" },
      ],
      trigger.match_mode === "all" ? "all" : "any",
      () => undefined,
      { ariaLabel: "Match mode (multiple templates)" },
    );
    const regexCheck = checkbox(
      "Treat text trigger as regex",
      Boolean(trigger.regex),
      () => undefined,
    );
    const fireOnceCheck = checkbox(
      "Fire once, then stop",
      Boolean(trigger.fire_once),
      () => undefined,
    );
    const extraList = el("div", {
      class: "dialog-list sub-actions-list",
      role: "listbox",
      ariaLabel: "Extra template images",
    });
    const maxCyclesInput = el("input", {
      type: "number",
      class: "input",
      min: 0,
      step: 1,
      value: String(trigger.max_cycles),
      ariaLabel: "Max cycles (0 = unlimited)",
    });
    const stopMinutesInput = el("input", {
      type: "number",
      class: "input",
      min: 0,
      step: 0.1,
      value: String(Math.round((trigger.stop_after_seconds / 60) * 100) / 100),
      ariaLabel: "Stop after minutes (0 = off)",
    });
    const actionDelayInput = el("input", {
      type: "number",
      class: "input",
      min: 0,
      step: 0.05,
      value: String(trigger.action_delay),
      ariaLabel: "Delay between actions (sec)",
    });
    const hotkeyRecorder = createHotkeyRecorder({
      value: macro.hotkey,
      ariaLabel: "Macro hotkey",
      id: "advanced-macro-hotkey",
      placeholder: "ctrl+shift+f8",
    });

    const renderExtras = () => {
      if (extras.length === 0) {
        setChildren(
          extraList,
          el("div", { class: "empty-state", text: "No extra template images." }),
        );
        return;
      }
      setChildren(
        extraList,
        ...extras.map((path, index) =>
          el(
            "div",
            {
              class: ["dialog-list-row", "clickable", index === selectedExtra ? "selected" : ""]
                .filter(Boolean)
                .join(" "),
              role: "option",
              ariaSelected: index === selectedExtra,
              title: path,
              on: {
                click: () => {
                  selectedExtra = index;
                  renderExtras();
                },
              },
            },
            el("span", { class: "grow", text: path }),
          ),
        ),
      );
    };

    const showError = (message: string) => {
      errorNode.textContent = message;
      errorNode.classList.remove("hidden");
    };

    const addImages = async () => {
      let selected: string | string[] | null;
      try {
        selected = await open({
          title: "Add template images",
          multiple: true,
          directory: false,
          filters: [
            { name: "Images", extensions: ["png", "jpg", "jpeg", "bmp"] },
            { name: "All files", extensions: ["*"] },
          ],
        });
      } catch (error) {
        showError(errorMessage(error));
        return;
      }
      if (!selected) {
        return;
      }
      const paths = Array.isArray(selected) ? selected : [selected];
      for (const sourcePath of paths) {
        try {
          const rel = await api.addTemplateImage(profileName, sourcePath);
          if (rel && !extras.includes(rel)) {
            extras.push(rel);
          }
        } catch {
          // Skip unreadable images, matching the Python dialog.
        }
      }
      renderExtras();
    };

    const captureRegion = async () => {
      try {
        const capture = await api.pickRegionInteractive(profileName, macro.name, "extra_template");
        if (capture && capture.path && !extras.includes(capture.path)) {
          extras.push(capture.path);
          renderExtras();
        }
      } catch (error) {
        showError(errorMessage(error));
      }
    };

    const removeSelected = () => {
      if (selectedExtra < 0 || selectedExtra >= extras.length) {
        return;
      }
      extras.splice(selectedExtra, 1);
      selectedExtra = -1;
      renderExtras();
    };

    const handle = openModal({
      title: `Advanced Trigger - ${macro.name}`,
      size: "lg",
      body: [
        el(
          "div",
          { class: "dialog-form" },
          field("Trigger mode:", wrapSelect(modeSelect)),
          field("Match mode (multiple templates):", wrapSelect(matchSelect)),
          regexCheck,
          fireOnceCheck,
          el(
            "div",
            { class: "field" },
            el("span", { class: "field-label", text: "Extra template images:" }),
            extraList,
            el(
              "div",
              { class: "sub-actions-row" },
              button(
                "Add Image File...",
                () => {
                  void addImages();
                },
                { iconName: "plus", class: "btn-sm" },
              ),
              button(
                "Capture Region...",
                () => {
                  void captureRegion();
                },
                { iconName: "camera", class: "btn-sm" },
              ),
              button(
                "Remove Selected",
                removeSelected,
                { iconName: "trash", class: "btn-sm", disabled: selectedExtra < 0 },
              ),
            ),
          ),
          el(
            "div",
            { class: "dialog-grid" },
            field("Max cycles (0 = unlimited):", maxCyclesInput),
            field("Stop after minutes (0 = off):", stopMinutesInput),
            field("Delay between actions (sec):", actionDelayInput),
            field("Macro hotkey (e.g. ctrl+shift+f8):", hotkeyRecorder.element, {
              labelFor: "advanced-macro-hotkey",
            }),
          ),
          errorNode,
        ),
      ],
      footer: null,
      onClose: () => resolve(result),
      onEnter: () => {
        void apply();
      },
    });

    const apply = async () => {
      errorNode.classList.add("hidden");
      const maxCycles = parseNumber(maxCyclesInput.value || "0");
      const stopMinutes = parseNumber(stopMinutesInput.value || "0");
      const actionDelay = parseNumber(actionDelayInput.value || "0");
      if (maxCycles === null || stopMinutes === null || actionDelay === null) {
        showError("Max cycles, stop minutes and action delay must be numbers.");
        return;
      }
      const rawHotkey = hotkeyRecorder.value().trim();
      const normalizedHotkey = rawHotkey ? normalizeHotkey(rawHotkey) : "";
      if (rawHotkey && normalizedHotkey === null) {
        showError("Invalid hotkey. Use combinations like ctrl+shift+f8.");
        return;
      }
      const hotkey = normalizedHotkey ?? "";
      if (hotkey) {
        try {
          const valid = await api.validateHotkey(hotkey);
          if (!valid) {
            showError("Invalid hotkey. Use combinations like ctrl+shift+f8.");
            return;
          }
        } catch {
          // Validation is best effort when the backend is a scaffold stub.
        }
      }
      const patch: AdvancedTriggerPatch = {
        mode: modeSelect.value,
        match_mode: matchSelect.value,
        regex: Boolean(regexCheck.querySelector<HTMLInputElement>("input")?.checked),
        fire_once: Boolean(fireOnceCheck.querySelector<HTMLInputElement>("input")?.checked),
        template_paths: [...extras],
        max_cycles: Math.max(0, Math.round(maxCycles)),
        stop_after_seconds: Math.max(0, stopMinutes * 60),
        action_delay: Math.max(0, actionDelay),
        hotkey,
      };
      try {
        const updated = await api.updateMacroAdvanced(profileName, macro.name, patch);
        result = updated;
        handle.close();
      } catch (error) {
        showError(errorMessage(error));
      }
    };

    handle.setFooter([
      button(
        "Apply",
        () => {
          void apply();
        },
        { variant: "primary", iconName: "check" },
      ),
      button(
        "Cancel",
        () => {
          handle.close();
        },
        { variant: "ghost", iconName: "x" },
      ),
    ]);
    renderExtras();
  });
}
