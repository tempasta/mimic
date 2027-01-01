// Lightweight non-blocking notifications in the bottom-right corner.

import { el } from "../lib/dom";

function toastRoot(): HTMLElement {
  let root = document.getElementById("toast-root");
  if (!root) {
    root = el("div", { id: "toast-root", class: "toast-root" });
    document.body.appendChild(root);
  }
  return root;
}

export function toast(
  message: string,
  level: "info" | "success" | "warning" | "error" = "info",
  timeoutMs = 4000,
): void {
  const node = el("div", {
    class: `toast toast-${level}`,
    text: message,
    role: "status",
    attrs: { "aria-live": "polite" },
  });
  const root = toastRoot();
  root.appendChild(node);
  while (root.childElementCount > 4) {
    root.removeChild(root.firstElementChild as Node);
  }
  window.setTimeout(() => {
    node.remove();
  }, timeoutMs);
}
