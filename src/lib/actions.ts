// Action metadata lookups and summary strings (mirrors src-tauri/src/models/action.rs).

import { ACTION_INFO, type Action, type ActionParams, type ActionTypeInfo, type JsonValue, type LabeledKey } from "../types";
import { INPUT_METHODS, TRIGGER_MODES } from "../types";

let catalog: ActionTypeInfo[] = ACTION_INFO;

export function setActionCatalog(infos: ActionTypeInfo[]): void {
  if (infos.length > 0) {
    catalog = infos;
  }
}

export function getActionCatalog(): ActionTypeInfo[] {
  return catalog;
}

export function actionInfo(actionType: string): ActionTypeInfo | undefined {
  return catalog.find((info) => info.action_type === actionType);
}

export function actionLabel(actionType: string): string {
  return actionInfo(actionType)?.label ?? actionType;
}

export function actionIconName(actionType: string): string {
  return actionInfo(actionType)?.icon_name ?? "dot";
}

export function actionColorToken(actionType: string): string {
  return actionInfo(actionType)?.color_token ?? "--text-muted";
}

export function actionTypeKeys(): string[] {
  return catalog.map((info) => info.action_type);
}

export function triggerModeLabel(mode: string): string {
  return TRIGGER_MODES.find((item) => item.key === mode)?.label ?? mode;
}

export function inputMethodLabel(method: string): string {
  return INPUT_METHODS.find((item) => item.key === method)?.label ?? method;
}

export function triggerModesFromStore(modes: LabeledKey[]): LabeledKey[] {
  return modes.length > 0 ? modes : TRIGGER_MODES;
}

export function inputMethodsFromStore(methods: LabeledKey[]): LabeledKey[] {
  return methods.length > 0 ? methods : INPUT_METHODS;
}

function getStr(params: ActionParams, key: string, fallback: string): string {
  const value = params[key];
  if (value === undefined || value === null) {
    return fallback;
  }
  if (typeof value === "string") {
    return value;
  }
  return valueToString(value);
}

function getDisplay(params: ActionParams, key: string): string {
  const value = params[key];
  if (value === undefined || value === null) {
    return "None";
  }
  if (typeof value === "string") {
    return value;
  }
  return valueToString(value);
}

function getBool(params: ActionParams, key: string): boolean {
  return params[key] === true;
}

function valueToString(value: JsonValue): string {
  if (typeof value === "string") {
    return value;
  }
  if (typeof value === "number" || typeof value === "boolean") {
    return String(value);
  }
  if (value === null) {
    return "null";
  }
  try {
    return JSON.stringify(value);
  } catch {
    return String(value);
  }
}

function numberOr(params: ActionParams, key: string, fallback: string): string {
  const value = params[key];
  if (value === undefined || value === null) {
    return fallback;
  }
  return valueToString(value);
}

function branchLen(params: ActionParams, key: string): number {
  const value = params[key];
  return Array.isArray(value) ? value.length : 0;
}

export function actionSummary(action: Action): string {
  const p = action.params;
  let base: string;
  switch (action.type) {
    case "mouse_move":
      base = `Move to (${getDisplay(p, "x")}, ${getDisplay(p, "y")}) over ${numberOr(p, "duration", "0.1")}s`;
      break;
    case "mouse_click":
      base = `Click ${getStr(p, "button", "left")} x${numberOr(p, "clicks", "1")} at (${getDisplay(p, "x")}, ${getDisplay(p, "y")})`;
      break;
    case "mouse_down":
      base = `Hold ${getStr(p, "button", "left")} button at (${getDisplay(p, "x")}, ${getDisplay(p, "y")})`;
      break;
    case "mouse_up":
      base = `Release ${getStr(p, "button", "left")} button at (${getDisplay(p, "x")}, ${getDisplay(p, "y")})`;
      break;
    case "scroll": {
      const hasPos = typeof p.x === "number" && typeof p.y === "number";
      const pos = hasPos ? `(${getDisplay(p, "x")}, ${getDisplay(p, "y")})` : "current cursor";
      base = `Scroll ${numberOr(p, "amount", "-3")} notches at ${pos}`;
      break;
    }
    case "key_press":
      base = `Press key '${getDisplay(p, "key")}'`;
      break;
    case "key_write": {
      const text = getStr(p, "text", "");
      const truncated = text.slice(0, 25);
      const suffix = text.length > 25 ? "..." : "";
      base = `Type text "${truncated}${suffix}"`;
      break;
    }
    case "wait": {
      if (getBool(p, "random")) {
        base = `Wait random ${numberOr(p, "random_min", "0.1")}-${numberOr(p, "random_max", "1.0")}s`;
      } else {
        base = `Wait ${numberOr(p, "seconds", "1.0")}s`;
      }
      break;
    }
    case "window_move":
      base = `Move window '${getStr(p, "window", "") || "macro target"}' to (${numberOr(p, "x", "0")}, ${numberOr(p, "y", "0")})`;
      break;
    case "window_resize":
      base = `Resize window '${getStr(p, "window", "") || "macro target"}' to ${numberOr(p, "width", "0")}x${numberOr(p, "height", "0")}`;
      break;
    case "window_activate":
      base = `Activate window '${getStr(p, "window", "") || "macro target"}'`;
      break;
    case "run_command": {
      const command = getStr(p, "command", "");
      const truncated = command.slice(0, 40);
      const suffix = command.length > 40 ? "..." : "";
      base = `Run command "${truncated}${suffix}"`;
      break;
    }
    case "open_url":
      base = `Open URL ${getStr(p, "url", "")}`;
      break;
    case "condition": {
      const check = getStr(p, "check", "") === "text" ? "text" : "image";
      const thenN = branchLen(p, "then");
      const elseN = branchLen(p, "else");
      const steps = `${thenN} step${thenN === 1 ? "" : "s"}`;
      let text = `If ${check} found \u2192 ${steps}`;
      if (elseN > 0) {
        text += ` (else ${elseN})`;
      }
      base = text;
      break;
    }
    case "set_variable":
      base = `Set '${getStr(p, "var", "")}' = ${getStr(p, "value", "")}`;
      break;
    case "capture_text":
      base = `Capture text into '${getStr(p, "var", "")}'`;
      break;
    case "webhook": {
      let text = "Send Discord webhook";
      const content = getStr(p, "content", "");
      if (content) {
        const truncated = content.slice(0, 25);
        const suffix = content.length > 25 ? "..." : "";
        text += ` "${truncated}${suffix}"`;
      }
      const username = getStr(p, "username", "").trim();
      if (username) {
        text += ` as ${username}`;
      }
      base = text;
      break;
    }
    default:
      base = `${action.type}: ${valueToString(p)}`;
      break;
  }

  if (
    getBool(p, "use_macro_image") &&
    ["mouse_click", "mouse_move", "mouse_down", "mouse_up"].includes(action.type)
  ) {
    base += " [on macro image]";
  }
  const waitAfter = p.wait_after;
  let waitTruthy = false;
  if (typeof waitAfter === "number") {
    waitTruthy = waitAfter !== 0;
  } else if (typeof waitAfter === "boolean") {
    waitTruthy = waitAfter;
  } else if (typeof waitAfter === "string") {
    waitTruthy = waitAfter !== "" && waitAfter !== "0";
  }
  if (waitTruthy) {
    base += ` + wait ${valueToString(waitAfter as JsonValue)}s`;
  }
  return base;
}

export function deepClone<T>(value: T): T {
  return JSON.parse(JSON.stringify(value)) as T;
}

export function isTruthyFlag(value: JsonValue | undefined): boolean {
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

export function paramsRecord(value: JsonValue | undefined): ActionParams {
  if (value && typeof value === "object" && !Array.isArray(value)) {
    return value as ActionParams;
  }
  return {};
}
