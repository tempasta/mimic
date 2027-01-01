// Test Match preview: status, confidence, match center, error and images.

import { button, el } from "../../lib/dom";
import type { MatchResult } from "../../types";
import { openModal } from "./modal";

function imageColumn(label: string, base64: string | null): HTMLElement | null {
  if (!base64) {
    return null;
  }
  const src = base64.startsWith("data:") ? base64 : `data:image/png;base64,${base64}`;
  const img = el("img", { attrs: { alt: label } });
  img.src = src;
  return el(
    "div",
    { class: "dialog-preview-col" },
    el("span", { class: "dialog-preview-label", text: label }),
    img,
  );
}

export function openMatchPreviewDialog(title: string, result: MatchResult): void {
  const found = Boolean(result.found);
  const confidence = Math.round((Number(result.confidence) || 0) * 100);
  const status = found ? "MATCH" : "NO MATCH";
  const body: Array<Node | null> = [
    el("div", {
      class: `dialog-status-line ${found ? "ok" : "err"}`,
      text: `${status}   confidence ${confidence}%`,
    }),
  ];
  if (result.position) {
    body.push(
      el("div", {
        class: "modal-message",
        text: `Match center: [${result.position[0]}, ${result.position[1]}]`,
      }),
    );
  }
  if (result.error) {
    body.push(el("div", { class: "modal-warning", text: result.error }));
  }
  const templateCol = imageColumn("Template", result.template_png_base64);
  const cropCol = imageColumn("Screen crop", result.crop_png_base64);
  if (templateCol || cropCol) {
    body.push(
      el(
        "div",
        { class: "dialog-preview-grid" },
        templateCol,
        cropCol,
      ),
    );
  } else {
    body.push(
      el("div", {
        class: "empty-state",
        text: "No image preview available for this trigger.",
      }),
    );
  }
  const handle = openModal({
    title,
    size: "lg",
    body: body.filter((node): node is Node => Boolean(node)),
    footer: null,
    onEnter: () => handle.close(),
  });
  handle.setFooter(
    button("Close", () => handle.close(), { variant: "ghost", iconName: "x" }),
  );
}
