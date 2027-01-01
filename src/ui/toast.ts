// Bottom-right notification stack. Supports severity colors, icons, titles,
// click-to-dismiss and an optional action button. The string overload keeps the
// original toast(message, level, timeoutMs) call sites working.

import { el } from "../lib/dom";
import { icon } from "../icons";

export type ToastLevel = "info" | "success" | "warning" | "error";

export interface ToastAction {
  label: string;
  icon?: string;
  onClick: () => void;
}

export interface ToastOptions {
  title?: string;
  message?: string;
  level?: ToastLevel;
  severity?: ToastLevel;
  timeoutMs?: number;
  duration?: number;
  action?: ToastAction;
  onClick?: () => void;
}

const LEVEL_TITLES: Record<ToastLevel, string> = {
  info: "Info",
  success: "Success",
  warning: "Warning",
  error: "Error",
};

const LEVEL_ICONS: Record<ToastLevel, string> = {
  info: "info",
  success: "check-circle",
  warning: "alert-triangle",
  error: "x-circle",
};

const DEFAULT_DURATIONS: Record<ToastLevel, number> = {
  info: 4000,
  success: 4000,
  warning: 6000,
  error: 8000,
};

const MAX_VISIBLE = 4;

function toastRoot(): HTMLElement {
  let root = document.getElementById("toast-root");
  if (!root) {
    root = el("div", {
      id: "toast-root",
      class: "toast-root notify-stack",
      attrs: { "aria-live": "polite" },
    });
    document.body.appendChild(root);
  } else if (!root.classList.contains("notify-stack")) {
    root.classList.add("notify-stack");
  }
  return root;
}

function normalizeLevel(level: string | undefined): ToastLevel {
  if (level === "success" || level === "warning" || level === "error" || level === "info") {
    return level;
  }
  return "info";
}

export function toast(message: string, level?: ToastLevel, timeoutMs?: number): void;
export function toast(options: ToastOptions): void;
export function toast(
  input: string | ToastOptions,
  level: ToastLevel = "info",
  timeoutMs?: number,
): void {
  const options: ToastOptions =
    typeof input === "string"
      ? { message: input, level, timeoutMs }
      : input;
  const toastLevel = normalizeLevel(options.level ?? options.severity);
  const message = options.message ?? "";
  const title = options.title ?? LEVEL_TITLES[toastLevel];
  const duration = options.timeoutMs ?? options.duration ?? DEFAULT_DURATIONS[toastLevel];

  const root = toastRoot();
  let closed = false;
  let timer = 0;
  const close = () => {
    if (closed) {
      return;
    }
    closed = true;
    if (timer) {
      window.clearTimeout(timer);
      timer = 0;
    }
    node.remove();
  };

  const actionButton = options.action
    ? el(
        "button",
        {
          type: "button",
          class: "toast-action",
          on: {
            click: (event) => {
              event.stopPropagation();
              close();
              options.action?.onClick();
            },
          },
        },
        options.action.icon ? icon(options.action.icon, 13) : null,
        el("span", { text: options.action.label }),
      )
    : null;

  const node = el(
    "div",
    {
      class: ["toast", `toast-${toastLevel}`].join(" "),
      role: toastLevel === "error" || toastLevel === "warning" ? "alert" : "status",
      tabIndex: 0,
      title: "Click to dismiss",
      data: { level: toastLevel },
      attrs: { "aria-live": toastLevel === "error" ? "assertive" : "polite" },
      on: {
        click: (event) => {
          const target = event.target as HTMLElement | null;
          if (target && target.closest(".toast-action, .toast-close")) {
            return;
          }
          options.onClick?.();
          close();
        },
        keydown: (event) => {
          const keyEvent = event as KeyboardEvent;
          if (keyEvent.key === "Enter" || keyEvent.key === " ") {
            const target = keyEvent.target as HTMLElement | null;
            if (target && target.closest(".toast-action, .toast-close")) {
              return;
            }
            keyEvent.preventDefault();
            close();
          }
        },
      },
    },
    el("span", { class: "toast-icon" }, icon(LEVEL_ICONS[toastLevel], 16)),
    el(
      "div",
      { class: "toast-content" },
      el("div", { class: "toast-title", text: title }),
      message ? el("div", { class: "toast-message", text: message }) : null,
      actionButton ? el("div", { class: "toast-actions" }, actionButton) : null,
    ),
    el(
      "button",
      {
        type: "button",
        class: "toast-close",
        title: "Dismiss",
        ariaLabel: "Dismiss notification",
        on: {
          click: (event) => {
            event.stopPropagation();
            close();
          },
        },
      },
      icon("x", 12),
    ),
  );

  root.appendChild(node);
  while (root.childElementCount > MAX_VISIBLE) {
    root.firstElementChild?.remove();
  }

  if (duration > 0) {
    timer = window.setTimeout(() => {
      close();
    }, duration);
  }
}
