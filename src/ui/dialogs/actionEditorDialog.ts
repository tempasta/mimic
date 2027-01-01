// Action Editor: all 17 action types, nested condition branches with a depth
// limit of 3, point picker, macro image scan fields and validation errors.

import { button, checkbox, el, field, selectControl, setChildren, wrapSelect } from "../../lib/dom";
import { icon } from "../../icons";
import {
  actionIconName,
  actionLabel,
  actionSummary,
  actionTypeKeys,
  deepClone,
} from "../../lib/actions";
import { basename, parseNumber } from "../../lib/format";
import { clamp } from "../../lib/format";
import * as api from "../../api";
import { errorMessage } from "../../api";
import type { Action, ActionParams, JsonValue } from "../../types";
import { MAX_CONDITION_DEPTH } from "../../types";
import { openModal } from "./modal";

export interface ActionEditorOptions {
  defaultXy?: [number, number];
  existingAction?: Action;
  macroTemplatePath?: string;
  windowOrigin?: [number, number] | null;
  depth?: number;
}

type ParseKind = "int-null" | "int" | "pct" | "pct-default" | "float" | "string";

const FIELD_KINDS: Record<string, ParseKind> = {
  x: "int-null",
  y: "int-null",
  clicks: "int",
  offset_x: "int",
  offset_y: "int",
  width: "int",
  height: "int",
  amount: "int",
  scan_confidence: "pct",
  confidence: "pct-default",
  duration: "float",
  interval: "float",
  seconds: "float",
  wait_after: "float",
  retry_timeout: "float",
  retry_interval: "float",
  random_min: "float",
  random_max: "float",
  key: "string",
  text: "string",
  window: "string",
  command: "string",
  url: "string",
  var: "string",
  value: "string",
  target_text: "string",
  template_path: "string",
  username: "string",
  embed_title: "string",
  embed_description: "string",
  embed_color: "string",
};

const TYPE_KEYS: Record<string, string[]> = {
  mouse_click: [
    "x",
    "y",
    "button",
    "clicks",
    "use_macro_image",
    "scan_confidence",
    "offset_x",
    "offset_y",
    "retry_timeout",
    "retry_interval",
    "wait_after",
  ],
  mouse_move: [
    "x",
    "y",
    "duration",
    "use_macro_image",
    "scan_confidence",
    "offset_x",
    "offset_y",
    "retry_timeout",
    "retry_interval",
    "wait_after",
  ],
  mouse_down: [
    "x",
    "y",
    "button",
    "use_macro_image",
    "scan_confidence",
    "offset_x",
    "offset_y",
    "retry_timeout",
    "retry_interval",
    "wait_after",
  ],
  mouse_up: [
    "x",
    "y",
    "button",
    "use_macro_image",
    "scan_confidence",
    "offset_x",
    "offset_y",
    "retry_timeout",
    "retry_interval",
    "wait_after",
  ],
  key_press: ["key", "wait_after"],
  key_write: ["text", "interval", "wait_after"],
  wait: ["seconds", "random", "random_min", "random_max"],
  scroll: ["x", "y", "amount", "wait_after"],
  window_move: ["window", "x", "y", "wait_after"],
  window_resize: ["window", "width", "height", "wait_after"],
  window_activate: ["window", "wait_after"],
  run_command: ["command", "wait", "show_window", "wait_after"],
  open_url: ["url", "wait_after"],
  condition: [
    "check",
    "confidence",
    "target_text",
    "template_path",
    "then",
    "else",
  ],
  set_variable: ["var", "value"],
  capture_text: ["var", "confidence"],
  webhook: [
    "url",
    "content",
    "username",
    "embed_title",
    "embed_description",
    "embed_color",
    "wait_after",
  ],
};

const ALL_MANAGED_KEYS = new Set<string>(
  Object.values(TYPE_KEYS).reduce<string[]>((acc, keys) => acc.concat(keys), []),
);

function formatNumber(value: JsonValue | undefined, fallback: string): string {
  if (value === undefined || value === null) {
    return fallback;
  }
  if (typeof value === "number") {
    return String(value);
  }
  if (typeof value === "string") {
    return value;
  }
  return fallback;
}

function confidenceText(params: ActionParams): string {
  const value = params.confidence;
  if (typeof value === "number" && Number.isFinite(value)) {
    return String(Math.round(value * 100));
  }
  const parsed = parseNumber(String(value ?? ""));
  if (parsed !== null) {
    return String(Math.round(parsed * 100));
  }
  return "85";
}

function truthy(value: JsonValue | undefined): boolean {
  if (typeof value === "boolean") {
    return value;
  }
  if (typeof value === "number") {
    return value !== 0;
  }
  if (typeof value === "string") {
    return ["1", "true", "yes"].includes(value.toLowerCase());
  }
  return false;
}

function subActions(value: JsonValue | undefined): Action[] {
  if (!Array.isArray(value)) {
    return [];
  }
  const result: Action[] = [];
  for (const item of value) {
    if (item && typeof item === "object" && !Array.isArray(item)) {
      const record = item as Record<string, JsonValue>;
      const type = typeof record.type === "string" ? record.type : "";
      if (!type) {
        continue;
      }
      const params =
        record.params && typeof record.params === "object" && !Array.isArray(record.params)
          ? (record.params as ActionParams)
          : {};
      result.push({ type, params: deepClone(params) });
    }
  }
  return result;
}

export function openActionEditorDialog(options: ActionEditorOptions): Promise<Action | null> {
  return new Promise((resolve) => {
    let result: Action | null = null;
    const depth = Math.max(0, Math.floor(options.depth ?? 0));
    const existing = options.existingAction;
    const initialType = existing?.type ?? "mouse_click";
    const defaultDx = String(options.defaultXy?.[0] ?? 500);
    const defaultDy = String(options.defaultXy?.[1] ?? 500);
    const macroImageLabel = options.macroTemplatePath
      ? basename(options.macroTemplatePath)
      : "None set on macro";

    let currentType = initialType;
    let baseParams: ActionParams =
      existing && existing.type === initialType ? deepClone(existing.params) : {};
    let thenActions: Action[] = subActions(baseParams.then);
    let elseActions: Action[] = subActions(baseParams.else);
    const branchSelection: Record<"then" | "else", number> = { then: -1, else: -1 };

    const entries = new Map<string, HTMLInputElement>();
    const combos = new Map<string, HTMLSelectElement>();
    const checks = new Map<string, HTMLLabelElement>();
    const texts = new Map<string, HTMLTextAreaElement>();
    let randomCheck: HTMLLabelElement | null = null;
    let useMacroImageCheck: HTMLLabelElement | null = null;

    const errorNode = el("div", { class: "modal-error hidden" });
    const fieldsHost = el("div", { class: "dialog-form" });
    const typeHint = el("span", { class: "field-hint" });

    const typeKeys = actionTypeKeys();
    const availableTypes = [...typeKeys];
    if (depth >= MAX_CONDITION_DEPTH) {
      const index = availableTypes.indexOf("condition");
      if (index >= 0) {
        availableTypes.splice(index, 1);
      }
    }
    if (!availableTypes.includes(initialType)) {
      availableTypes.unshift(initialType);
    }
    const typeSelect = selectControl(
      availableTypes.map((key) => ({ value: key, label: actionLabel(key) })),
      initialType,
      (value) => {
        currentType = value;
        baseParams = {};
        thenActions = [];
        elseActions = [];
        branchSelection.then = -1;
        branchSelection.else = -1;
        buildFields();
      },
      { ariaLabel: "Action Type" },
    );

    const addEntry = (
      label: string,
      key: string,
      value: string,
      extra: { mono?: boolean } = {},
    ) => {
      const input = el("input", {
        type: "text",
        class: ["input", extra.mono ? "input-mono" : ""].filter(Boolean).join(" "),
        value,
        ariaLabel: label.replace(/:$/, ""),
      });
      entries.set(key, input);
      fieldsHost.appendChild(field(label, input));
      return input;
    };

    const addCombo = (label: string, key: string, values: string[], value: string) => {
      const combo = selectControl(
        values.map((item) => ({ value: item, label: item })),
        value,
        () => undefined,
        { ariaLabel: label.replace(/:$/, "") },
      );
      combos.set(key, combo);
      fieldsHost.appendChild(field(label, wrapSelect(combo)));
      return combo;
    };

    const addCheck = (label: string, key: string, checked: boolean) => {
      const node = checkbox(label, checked, () => undefined);
      checks.set(key, node);
      fieldsHost.appendChild(node);
      return node;
    };

    const addText = (label: string, key: string, value: string, rows = 4) => {
      const area = el("textarea", {
        class: "textarea",
        rows,
        value,
        ariaLabel: label.replace(/:$/, ""),
      });
      area.value = value;
      texts.set(key, area);
      fieldsHost.appendChild(field(label, area));
      return area;
    };

    const isChecked = (node: HTMLElement | null): boolean =>
      Boolean(node?.querySelector<HTMLInputElement>("input")?.checked);

    const updateTypeHint = () => {
      setChildren(
        typeHint,
        icon(actionIconName(currentType), 14),
        el("span", { text: actionLabel(currentType) }),
      );
    };

    const pickPosition = async () => {
      errorNode.classList.add("hidden");
      try {
        const point = await api.pickPointInteractive();
        if (!point) {
          return;
        }
        let px = point[0];
        let py = point[1];
        if (options.windowOrigin) {
          px = Math.round(px - options.windowOrigin[0]);
          py = Math.round(py - options.windowOrigin[1]);
        }
        const xInput = entries.get("x");
        const yInput = entries.get("y");
        if (xInput) {
          xInput.value = String(px);
        }
        if (yInput) {
          yInput.value = String(py);
        }
      } catch (error) {
        errorNode.textContent = errorMessage(error);
        errorNode.classList.remove("hidden");
      }
    };

    const renderBranch = (key: "then" | "else") => {
      const actions = key === "then" ? thenActions : elseActions;
      const selected = branchSelection[key];
      const list = el("div", {
        class: "dialog-list sub-actions-list",
        role: "listbox",
        ariaLabel: key === "then" ? "THEN steps" : "ELSE steps",
      });
      if (actions.length === 0) {
        list.appendChild(el("div", { class: "empty-state", text: "No steps." }));
      } else {
        actions.forEach((action, index) => {
          list.appendChild(
            el(
              "div",
              {
                class: ["dialog-list-row", "clickable", index === selected ? "selected" : ""]
                  .filter(Boolean)
                  .join(" "),
                role: "option",
                ariaSelected: index === selected,
                title: actionSummary(action),
                on: {
                  click: () => {
                    branchSelection[key] = index;
                    renderBranch(key);
                  },
                  dblclick: () => {
                    branchSelection[key] = index;
                    void editSubAction(key);
                  },
                },
              },
              el("span", { class: "grow", text: `${index + 1}. ${actionLabel(action.type)}` }),
              el("span", { class: "muted", text: actionSummary(action) }),
            ),
          );
        });
      }
      const buttons = el(
        "div",
        { class: "sub-actions-row" },
        button(
          "Add Step",
          () => {
            void addSubAction(key);
          },
          { iconName: "plus", class: "btn-sm" },
        ),
        button(
          "Edit Step",
          () => {
            void editSubAction(key);
          },
          { iconName: "pencil", class: "btn-sm", disabled: selected < 0 },
        ),
        button(
          "Remove Step",
          () => {
            removeSubAction(key);
          },
          { iconName: "trash", class: "btn-sm", disabled: selected < 0 },
        ),
      );
      const label = key === "then" ? "THEN steps (when found):" : "ELSE steps (when missing):";
      const wrapper = el(
        "div",
        { class: "field", data: { branch: key } },
        el("span", { class: "field-label", text: label }),
        list,
        buttons,
      );
      const previous = fieldsHost.querySelector(`[data-branch="${key}"]`);
      if (previous) {
        previous.replaceWith(wrapper);
      } else {
        fieldsHost.appendChild(wrapper);
      }
    };

    const refreshBranches = () => {
      renderBranch("then");
      renderBranch("else");
    };

    const addSubAction = async (key: "then" | "else") => {
      const sub = await openActionEditorDialog({
        defaultXy: options.defaultXy,
        macroTemplatePath: options.macroTemplatePath,
        windowOrigin: options.windowOrigin,
        depth: depth + 1,
      });
      if (!sub) {
        return;
      }
      const actions = key === "then" ? thenActions : elseActions;
      actions.push(sub);
      branchSelection[key] = actions.length - 1;
      refreshBranches();
    };

    const editSubAction = async (key: "then" | "else") => {
      const actions = key === "then" ? thenActions : elseActions;
      const index = branchSelection[key];
      const target = actions[index];
      if (!target) {
        return;
      }
      const sub = await openActionEditorDialog({
        existingAction: deepClone(target),
        macroTemplatePath: options.macroTemplatePath,
        windowOrigin: options.windowOrigin,
        depth: depth + 1,
      });
      if (!sub) {
        return;
      }
      actions[index] = sub;
      refreshBranches();
    };

    const removeSubAction = (key: "then" | "else") => {
      const actions = key === "then" ? thenActions : elseActions;
      const index = branchSelection[key];
      if (index < 0 || index >= actions.length) {
        return;
      }
      actions.splice(index, 1);
      branchSelection[key] = -1;
      refreshBranches();
    };

    const buildFields = () => {
      entries.clear();
      combos.clear();
      checks.clear();
      texts.clear();
      randomCheck = null;
      useMacroImageCheck = null;
      setChildren(fieldsHost);
      errorNode.classList.add("hidden");
      updateTypeHint();
      const t = currentType;
      const p = baseParams;

      if (t === "mouse_click" || t === "mouse_move" || t === "mouse_down" || t === "mouse_up") {
        const xVal = "x" in p && p.x === null ? "" : formatNumber(p.x, defaultDx);
        const yVal = "y" in p && p.y === null ? "" : formatNumber(p.y, defaultDy);
        addEntry("X (blank = matched pos):", "x", xVal);
        addEntry("Y (blank = matched pos):", "y", yVal);
        fieldsHost.appendChild(
          button(
            "Select Position from Screen",
            () => {
              void pickPosition();
            },
            { iconName: "crosshair", class: "btn-block" },
          ),
        );
        if (t !== "mouse_move") {
          addCombo("Button:", "button", ["left", "right", "middle"], String(p.button ?? "left"));
        }
        if (t === "mouse_click") {
          addEntry("Clicks:", "clicks", formatNumber(p.clicks, "1"));
        } else if (t === "mouse_move") {
          addEntry("Duration (sec):", "duration", formatNumber(p.duration, "0.15"));
        }
        fieldsHost.appendChild(el("div", { class: "divider", role: "separator" }));
        useMacroImageCheck = checkbox(
          "Scan current macro's image on screen",
          Boolean(truthy(p.use_macro_image) || truthy(p.scan_image)),
          () => undefined,
        );
        fieldsHost.appendChild(useMacroImageCheck);
        fieldsHost.appendChild(
          el("div", { class: "field-hint", text: `Macro Image: ${macroImageLabel}` }),
        );
        addEntry(
          "Confidence (%):",
          "scan_confidence",
          (() => {
            const raw = p.scan_confidence;
            const numeric =
              typeof raw === "number" ? raw : raw === undefined || raw === null ? 0.85 : parseNumber(String(raw));
            return String(Math.round((numeric ?? 0.85) * 100));
          })(),
        );
        addEntry("Offset X:", "offset_x", formatNumber(p.offset_x, "0"));
        addEntry("Offset Y:", "offset_y", formatNumber(p.offset_y, "0"));
        addEntry("Retry until found (sec, 0=off):", "retry_timeout", formatNumber(p.retry_timeout, "0"));
        addEntry("Retry interval (sec):", "retry_interval", formatNumber(p.retry_interval, "0.25"));
        addEntry("Wait after action (sec):", "wait_after", formatNumber(p.wait_after, "0"));
      } else if (t === "key_press") {
        addEntry("Key name (e.g. enter, tab, p):", "key", String(p.key ?? "enter"));
        addEntry("Wait after action (sec):", "wait_after", formatNumber(p.wait_after, "0"));
      } else if (t === "key_write") {
        addEntry("Text to type ({var} supported):", "text", String(p.text ?? ""));
        addEntry("Char delay (sec):", "interval", formatNumber(p.interval, "0.02"));
        addEntry("Wait after action (sec):", "wait_after", formatNumber(p.wait_after, "0"));
      } else if (t === "wait") {
        addEntry("Wait seconds:", "seconds", formatNumber(p.seconds, "1.0"));
        randomCheck = checkbox("Random delay", truthy(p.random), () => undefined);
        fieldsHost.appendChild(randomCheck);
        addEntry("Random min (sec):", "random_min", formatNumber(p.random_min, "0.2"));
        addEntry("Random max (sec):", "random_max", formatNumber(p.random_max, "1.2"));
      } else if (t === "scroll") {
        addEntry("X (blank = current cursor):", "x", p.x === null || p.x === undefined ? "" : formatNumber(p.x, ""));
        addEntry("Y (blank = current cursor):", "y", p.y === null || p.y === undefined ? "" : formatNumber(p.y, ""));
        addEntry("Notches (+ up / - down):", "amount", formatNumber(p.amount, "-3"));
        addEntry("Wait after action (sec):", "wait_after", formatNumber(p.wait_after, "0"));
      } else if (t === "window_move" || t === "window_resize" || t === "window_activate") {
        addEntry("Window (blank = macro target):", "window", String(p.window ?? ""));
        if (t === "window_move") {
          addEntry("Screen X:", "x", formatNumber(p.x, "0"));
          addEntry("Screen Y:", "y", formatNumber(p.y, "0"));
        } else if (t === "window_resize") {
          addEntry("Width (px):", "width", formatNumber(p.width, "1280"));
          addEntry("Height (px):", "height", formatNumber(p.height, "720"));
        }
        addEntry("Wait after action (sec):", "wait_after", formatNumber(p.wait_after, "0"));
      } else if (t === "run_command") {
        addEntry("Command:", "command", String(p.command ?? ""));
        addCheck("Wait for it to finish", "wait", truthy(p.wait));
        addCheck("Show a console window", "show_window", truthy(p.show_window));
        addEntry("Wait after action (sec):", "wait_after", formatNumber(p.wait_after, "0"));
      } else if (t === "open_url") {
        addEntry("URL:", "url", String(p.url ?? ""));
        addEntry("Wait after action (sec):", "wait_after", formatNumber(p.wait_after, "0"));
      } else if (t === "condition") {
        addCombo("Check:", "check", ["image", "text"], String(p.check ?? "image"));
        addEntry("Confidence (%):", "confidence", confidenceText(p));
        addEntry("Text to find (check = text):", "target_text", String(p.target_text ?? ""));
        addEntry(
          "Template path (blank = macro image):",
          "template_path",
          String(p.template_path ?? ""),
        );
        renderBranch("then");
        renderBranch("else");
      } else if (t === "set_variable") {
        addEntry("Variable name:", "var", String(p.var ?? ""));
        addEntry("Value (may use {var}):", "value", String(p.value ?? ""));
      } else if (t === "capture_text") {
        addEntry("Variable name:", "var", String(p.var ?? ""));
        addEntry("OCR confidence (%):", "confidence", confidenceText(p));
      } else if (t === "webhook") {
        addEntry("Webhook URL ({var} supported):", "url", String(p.url ?? ""));
        addText("Message content ({var} supported):", "content", String(p.content ?? ""), 4);
        addEntry("Override username (blank = default):", "username", String(p.username ?? ""));
        addEntry("Embed title:", "embed_title", String(p.embed_title ?? ""));
        addText(
          "Embed description ({var} supported):",
          "embed_description",
          String(p.embed_description ?? ""),
          3,
        );
        const colorInput = addEntry(
          "Embed color (hex, blank = default):",
          "embed_color",
          String(p.embed_color ?? ""),
        );
        const swatch = el("span", {
          class: "color-swatch",
          title: "Embed color preview",
        });
        const updateSwatch = () => {
          const value = colorInput.value.trim();
          const match = /^#?([0-9a-fA-F]{6}|[0-9a-fA-F]{3})$/.exec(value);
          if (match) {
            swatch.style.setProperty("background", `#${match[1]}`);
          } else {
            swatch.style.removeProperty("background");
          }
        };
        colorInput.addEventListener("input", updateSwatch);
        updateSwatch();
        fieldsHost.appendChild(
          el("div", { class: "row" }, el("span", { class: "field-hint", text: "Preview:" }), swatch),
        );
        addEntry("Wait after action (sec):", "wait_after", formatNumber(p.wait_after, "0"));
      }
    };

    const save = () => {
      errorNode.classList.add("hidden");
      const t = currentType;
      const owned = new Set(TYPE_KEYS[t] ?? []);
      const params: ActionParams = {};
      // Keep unknown params that the editor does not manage, drop managed keys
      // belonging to other action types, then write the form values.
      for (const [key, value] of Object.entries(baseParams)) {
        if (ALL_MANAGED_KEYS.has(key) && !owned.has(key)) {
          continue;
        }
        params[key] = deepClone(value);
      }
      try {
        for (const [key, input] of entries.entries()) {
          const raw = input.value;
          const trimmed = raw.trim();
          const kind = FIELD_KINDS[key] ?? "string";
          if (kind === "int-null") {
            params[key] = trimmed === "" ? null : parseStrictInt(trimmed);
          } else if (kind === "int") {
            params[key] = trimmed === "" ? 0 : parseStrictInt(trimmed);
          } else if (kind === "pct") {
            params[key] = trimmed === "" ? 0 : clamp(parseStrictFloat(trimmed) / 100, 0, 1);
          } else if (kind === "pct-default") {
            params[key] = trimmed === "" ? 0.85 : clamp(parseStrictFloat(trimmed) / 100, 0, 1);
          } else if (kind === "float") {
            params[key] = trimmed === "" ? 0 : parseStrictFloat(trimmed);
          } else {
            params[key] = raw;
          }
        }
      } catch {
        errorNode.textContent = "Please enter valid numbers for numeric fields.";
        errorNode.classList.remove("hidden");
        return;
      }
      for (const [key, area] of texts.entries()) {
        params[key] = area.value.replace(/\n+$/, "");
      }
      for (const [key, combo] of combos.entries()) {
        params[key] = combo.value;
      }
      for (const [key, check] of checks.entries()) {
        params[key] = isChecked(check) ? "yes" : "no";
      }

      if (t === "wait") {
        if (isChecked(randomCheck)) {
          params.random = true;
        } else {
          delete params.random;
        }
      }
      if (t === "mouse_click" || t === "mouse_move" || t === "mouse_down" || t === "mouse_up") {
        if (isChecked(useMacroImageCheck)) {
          params.use_macro_image = true;
        } else {
          delete params.use_macro_image;
        }
      }
      for (const key of ["wait_after", "retry_timeout"]) {
        const value = params[key];
        if (value === 0 || value === null || value === undefined || value === false) {
          delete params[key];
        }
      }
      if (t === "condition") {
        params.then = deepClone(thenActions) as unknown as JsonValue;
        params.else = deepClone(elseActions) as unknown as JsonValue;
      }
      result = { type: t, params };
      handle.close();
    };

    const handle = openModal({
      title: existing ? "Edit Macro Action" : "Add Macro Action",
      size: "md",
      body: [
        el(
          "div",
          { class: "row" },
          el("span", { class: "field-label", text: "Action Type:" }),
          wrapSelect(typeSelect),
          typeHint,
        ),
        fieldsHost,
        errorNode,
      ],
      footer: null,
      onClose: () => resolve(result),
      onEnter: () => {
        save();
      },
    });
    handle.setFooter([
      button("Save Action", save, { variant: "primary", iconName: "check" }),
      button("Cancel", () => handle.close(), { variant: "ghost", iconName: "x" }),
    ]);
    buildFields();
  });
}

function parseStrictInt(text: string): number {
  const value = Number(text);
  if (!Number.isFinite(value) || !Number.isInteger(value)) {
    throw new Error("not an integer");
  }
  return value;
}

function parseStrictFloat(text: string): number {
  const value = Number(text);
  if (!Number.isFinite(value)) {
    throw new Error("not a number");
  }
  return value;
}
