// Generic target-aware context menu. One menu is open at a time, positioned at
// the cursor, clamped to the viewport and dismissable with Escape, an outside
// click, scrolling or resizing.

import { el } from "../lib/dom";
import { icon } from "../icons";

export interface ContextMenuItem {
  label?: string;
  icon?: string;
  hint?: string;
  danger?: boolean;
  disabled?: boolean;
  separator?: boolean;
  action?: () => void;
}

export interface ContextMenuOptions {
  x: number;
  y: number;
  items: ContextMenuItem[];
  ariaLabel?: string;
  onClose?: () => void;
}

let activeMenu: HTMLElement | null = null;
let activeCleanup: (() => void) | null = null;

export function closeContextMenu(): void {
  if (activeCleanup) {
    activeCleanup();
  }
}

export function isContextMenuOpen(): boolean {
  return activeMenu !== null;
}

export function contextMenuPoint(event: MouseEvent, fallback: HTMLElement): { x: number; y: number } {
  if (event.clientX === 0 && event.clientY === 0) {
    const rect = fallback.getBoundingClientRect();
    return { x: rect.left + 12, y: rect.top + 12 };
  }
  return { x: event.clientX, y: event.clientY };
}

export function openContextMenu(options: ContextMenuOptions): void {
  closeContextMenu();
  if (options.items.length === 0) {
    return;
  }
  const previousFocus = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  const menu = el("div", {
    class: "context-menu",
    role: "menu",
    ariaLabel: options.ariaLabel ?? "Context menu",
  });
  const buttons: HTMLButtonElement[] = [];

  for (const item of options.items) {
    if (item.separator) {
      menu.appendChild(el("div", { class: "context-menu-sep", role: "separator" }));
      continue;
    }
    const buttonNode = el(
      "button",
      {
        type: "button",
        class: ["context-menu-item", item.danger ? "danger" : ""].filter(Boolean).join(" "),
        role: "menuitem",
        disabled: item.disabled,
        title: item.label,
        on: {
          click: () => {
            if (item.disabled) {
              return;
            }
            closeContextMenu();
            item.action?.();
          },
        },
      },
      el(
        "span",
        { class: "context-menu-icon" },
        item.icon ? icon(item.icon, 14) : null,
      ),
      el("span", { class: "context-menu-label", text: item.label ?? "" }),
      item.hint ? el("span", { class: "context-menu-hint", text: item.hint }) : null,
    );
    if (!item.disabled) {
      buttons.push(buttonNode);
    }
    menu.appendChild(buttonNode);
  }

  const focusItem = (index: number) => {
    if (buttons.length === 0) {
      return;
    }
    const wrapped = ((index % buttons.length) + buttons.length) % buttons.length;
    buttons[wrapped]?.focus();
  };

  menu.addEventListener("keydown", (event) => {
    const current = buttons.indexOf(document.activeElement as HTMLButtonElement);
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      closeContextMenu();
    } else if (event.key === "ArrowDown") {
      event.preventDefault();
      focusItem(current < 0 ? 0 : current + 1);
    } else if (event.key === "ArrowUp") {
      event.preventDefault();
      focusItem(current < 0 ? buttons.length - 1 : current - 1);
    } else if (event.key === "Home") {
      event.preventDefault();
      focusItem(0);
    } else if (event.key === "End") {
      event.preventDefault();
      focusItem(buttons.length - 1);
    } else if (event.key === "Tab") {
      event.preventDefault();
      closeContextMenu();
    }
  });

  document.body.appendChild(menu);
  activeMenu = menu;

  const margin = 8;
  const rect = menu.getBoundingClientRect();
  const maxX = Math.max(margin, window.innerWidth - rect.width - margin);
  const maxY = Math.max(margin, window.innerHeight - rect.height - margin);
  const left = Math.min(Math.max(margin, options.x), maxX);
  const top = Math.min(Math.max(margin, options.y), maxY);
  menu.style.left = `${Math.round(left)}px`;
  menu.style.top = `${Math.round(top)}px`;

  const onPointerDown = (event: PointerEvent) => {
    const target = event.target as Node | null;
    if (target && menu.contains(target)) {
      return;
    }
    closeContextMenu();
  };
  const onScroll = () => closeContextMenu();
  const onResize = () => closeContextMenu();
  const onBlur = () => closeContextMenu();

  document.addEventListener("pointerdown", onPointerDown, true);
  document.addEventListener("scroll", onScroll, true);
  window.addEventListener("resize", onResize);
  window.addEventListener("blur", onBlur);

  activeCleanup = () => {
    if (activeMenu !== menu) {
      return;
    }
    activeMenu = null;
    activeCleanup = null;
    document.removeEventListener("pointerdown", onPointerDown, true);
    document.removeEventListener("scroll", onScroll, true);
    window.removeEventListener("resize", onResize);
    window.removeEventListener("blur", onBlur);
    menu.remove();
    options.onClose?.();
    if (
      previousFocus &&
      previousFocus !== document.body &&
      document.contains(previousFocus) &&
      typeof previousFocus.focus === "function"
    ) {
      previousFocus.focus({ preventScroll: true });
    }
  };

  if (buttons.length > 0) {
    buttons[0]?.focus({ preventScroll: true });
  } else {
    menu.tabIndex = -1;
    menu.focus({ preventScroll: true });
  }
}
