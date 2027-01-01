// Modal infrastructure: stacked custom DOM overlays with focus trap, Escape
// cancel and optional Enter confirm. Never uses browser alert/confirm/prompt.

import { el, setChildren, type Child } from "../../lib/dom";
import { icon } from "../../icons";
import { state } from "../../state";

export interface ModalOptions {
  title: string;
  size?: "sm" | "md" | "lg" | "xl";
  body: Child;
  footer?: Child;
  onClose?: () => void;
  onEscape?: () => void;
  onEnter?: () => void;
  closeOnBackdrop?: boolean;
  initialFocus?: HTMLElement | (() => HTMLElement | null) | null;
  showCloseButton?: boolean;
  className?: string;
}

export interface ModalHandle {
  root: HTMLDivElement;
  backdrop: HTMLDivElement;
  body: HTMLDivElement;
  footer: HTMLDivElement;
  close: () => void;
  setBody: (body: Child) => void;
  setFooter: (footer: Child) => void;
  setTitle: (title: string) => void;
  isOpen: () => boolean;
}

interface ModalEntry {
  handle: ModalHandle;
  options: ModalOptions;
  previousFocus: HTMLElement | null;
}

const stack: ModalEntry[] = [];

function modalRoot(): HTMLElement {
  let root = document.getElementById("modal-root");
  if (!root) {
    root = el("div", { id: "modal-root", class: "modal-root" });
    document.body.appendChild(root);
  }
  return root;
}

function focusableWithin(container: HTMLElement): HTMLElement[] {
  const selector = [
    "button:not(:disabled)",
    "input:not(:disabled)",
    "select:not(:disabled)",
    "textarea:not(:disabled)",
    "a[href]",
    "[tabindex]:not([tabindex='-1'])",
  ].join(",");
  return Array.from(container.querySelectorAll<HTMLElement>(selector)).filter(
    (node) => !node.hidden && node.offsetParent !== null,
  );
}

function isTypingTarget(target: EventTarget | null): boolean {
  return (
    target instanceof HTMLTextAreaElement ||
    target instanceof HTMLSelectElement ||
    (target instanceof HTMLInputElement && target.type !== "checkbox" && target.type !== "radio")
  );
}

function topEntry(): ModalEntry | null {
  return stack.length > 0 ? stack[stack.length - 1] : null;
}

document.addEventListener("keydown", (event) => {
  const entry = topEntry();
  if (!entry) {
    return;
  }
  const { options, handle } = entry;
  if (event.key === "Escape") {
    event.preventDefault();
    event.stopPropagation();
    if (options.onEscape) {
      options.onEscape();
    } else {
      handle.close();
    }
    return;
  }
  if (event.key === "Tab") {
    const items = focusableWithin(handle.root);
    if (items.length === 0) {
      event.preventDefault();
      return;
    }
    const first = items[0];
    const last = items[items.length - 1];
    const active = document.activeElement;
    if (event.shiftKey) {
      if (active === first || !handle.root.contains(active)) {
        event.preventDefault();
        last.focus();
      }
    } else if (active === last || !handle.root.contains(active)) {
      event.preventDefault();
      first.focus();
    }
    return;
  }
  if (event.key === "Enter" && options.onEnter && !isTypingTarget(event.target)) {
    const target = event.target;
    if (target instanceof HTMLButtonElement) {
      return;
    }
    event.preventDefault();
    options.onEnter();
  }
});

export function openModal(options: ModalOptions): ModalHandle {
  const previousFocus = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  const titleNode = el("div", { class: "modal-title", text: options.title });
  const bodyNode = el("div", { class: "modal-body" });
  const footerNode = el("div", { class: "modal-footer" });
  const header = el(
    "div",
    { class: "modal-header" },
    titleNode,
    options.showCloseButton === false
      ? null
      : el(
          "button",
          {
            type: "button",
            class: "icon-btn icon-btn-sm icon-btn-ghost",
            title: "Close",
            ariaLabel: "Close dialog",
            on: { click: () => handle.close() },
          },
          icon("x", 14),
        ),
  );
  const modal = el(
    "div",
    {
      class: ["modal", `modal-${options.size ?? "md"}`, options.className ?? ""].filter(Boolean).join(" "),
      role: "dialog",
      attrs: { "aria-modal": "true" },
    },
    header,
    bodyNode,
    footerNode,
  );
  const backdrop = el("div", { class: "modal-backdrop" }, modal);
  let closed = false;

  const handle: ModalHandle = {
    root: modal,
    backdrop,
    body: bodyNode,
    footer: footerNode,
    close: () => {
      if (closed) {
        return;
      }
      closed = true;
      const index = stack.findIndex((entry) => entry.handle === handle);
      if (index >= 0) {
        stack.splice(index, 1);
      }
      backdrop.remove();
      state.modalCount = stack.length;
      options.onClose?.();
      if (previousFocus && document.contains(previousFocus)) {
        previousFocus.focus();
      } else {
        const next = topEntry();
        if (next) {
          focusableWithin(next.handle.root)[0]?.focus();
        }
      }
    },
    setBody: (body) => setChildren(bodyNode, body),
    setFooter: (footer) => {
      setChildren(footerNode, footer);
      footerNode.classList.toggle("hidden", footer === null || footer === undefined || footer === false);
    },
    setTitle: (title) => {
      titleNode.textContent = title;
    },
    isOpen: () => !closed,
  };

  setChildren(bodyNode, options.body);
  setChildren(footerNode, options.footer ?? null);
  footerNode.classList.toggle(
    "hidden",
    options.footer === null || options.footer === undefined || options.footer === false,
  );
  if (options.closeOnBackdrop) {
    backdrop.addEventListener("mousedown", (event) => {
      if (event.target === backdrop) {
        handle.close();
      }
    });
  }

  modalRoot().appendChild(backdrop);
  stack.push({ handle, options, previousFocus });
  state.modalCount = stack.length;

  window.requestAnimationFrame(() => {
    if (closed) {
      return;
    }
    let target: HTMLElement | null = null;
    if (typeof options.initialFocus === "function") {
      target = options.initialFocus();
    } else if (options.initialFocus) {
      target = options.initialFocus;
    }
    if (!target || !document.contains(target)) {
      const items = focusableWithin(modal);
      target =
        items.find((item) => item.classList.contains("input") || item.classList.contains("textarea")) ??
        items[0] ??
        null;
    }
    target?.focus();
  });

  return handle;
}

export function hasOpenModal(): boolean {
  return stack.length > 0;
}
