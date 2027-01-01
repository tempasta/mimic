// Overlay window controller for region, point, window and visualizer modes.

import { listen } from "@tauri-apps/api/event";
import "../styles/tokens.css";
import "../styles/base.css";
import "./overlay.css";
import { el } from "../lib/dom";
import { applyTheme, resolveColorToken } from "../theme";
import * as api from "../api";
import { DEFAULT_THEME, EVENTS } from "../types";
import type { OverlayPayload, ThemeDefinition, VisualizerFrames } from "../types";

type OverlayMode = "region" | "point" | "window" | "visualizer";

const params = new URLSearchParams(window.location.search);
const rawMode = params.get("mode") ?? "region";
const mode: OverlayMode = ["region", "point", "window", "visualizer"].includes(rawMode)
  ? (rawMode as OverlayMode)
  : "region";
const rawRequestId = params.get("request_id") ?? params.get("requestId");
const requestId = Number(rawRequestId ?? "0");
const originX = Number(params.get("origin_x") ?? "0") || 0;
const originY = Number(params.get("origin_y") ?? "0") || 0;
const root = document.getElementById("overlay-root") ?? document.body.appendChild(el("div", { id: "overlay-root" }));

let submitted = false;

function toScreenPoint(clientX: number, clientY: number): { x: number; y: number } {
  const dpr = window.devicePixelRatio || 1;
  return {
    x: Math.round(originX + clientX * dpr),
    y: Math.round(originY + clientY * dpr),
  };
}

async function submit(payload: OverlayPayload): Promise<void> {
  if (submitted) {
    return;
  }
  submitted = true;
  try {
    await api.submitOverlayResult(Number.isFinite(requestId) ? requestId : 0, payload);
  } catch {
    submitted = false;
  }
}

function cancel(kind: string): void {
  void submit({ kind, x: 0, y: 0, width: null, height: null, cancelled: true });
}

function installEscape(kind: string): void {
  window.addEventListener("keydown", (event) => {
    if (event.key === "Escape") {
      event.preventDefault();
      cancel(kind);
    }
  });
}

function mountRegion(): void {
  document.body.classList.add("overlay-picker-mode");
  const background = el("img", {
    class: "overlay-background",
    attrs: { alt: "", draggable: "false" },
  });
  const dim = el("div", { class: "overlay-dim" });
  const picker = el("div", { class: "overlay-picker" });
  const selection = el("div", { class: "overlay-selection hidden" });
  const label = el("div", { class: "overlay-selection-label", text: "" });
  selection.appendChild(label);
  const hint = el("div", {
    class: "overlay-hint",
    text: "Drag to select a region. Press Esc to cancel.",
  });
  root.replaceChildren(background, dim, picker, selection, hint);
  installEscape("region");
  void api
    .getOverlayBackground(Number.isFinite(requestId) ? requestId : 0)
    .then((dataUrl) => {
      if (dataUrl) {
        background.src = dataUrl;
      }
    })
    .catch(() => undefined);

  let startX = 0;
  let startY = 0;
  let dragging = false;

  const rectFrom = (event: MouseEvent) => {
    const x = Math.min(startX, event.clientX);
    const y = Math.min(startY, event.clientY);
    const width = Math.abs(event.clientX - startX);
    const height = Math.abs(event.clientY - startY);
    return { x, y, width, height };
  };

  picker.addEventListener("mousedown", (event) => {
    if (event.button !== 0) {
      return;
    }
    dragging = true;
    startX = event.clientX;
    startY = event.clientY;
    selection.classList.remove("hidden");
    selection.style.setProperty("left", `${startX}px`);
    selection.style.setProperty("top", `${startY}px`);
    selection.style.setProperty("width", "0px");
    selection.style.setProperty("height", "0px");
    label.textContent = "0 x 0";
  });
  picker.addEventListener("mousemove", (event) => {
    if (!dragging) {
      return;
    }
    const rect = rectFrom(event);
    selection.style.setProperty("left", `${rect.x}px`);
    selection.style.setProperty("top", `${rect.y}px`);
    selection.style.setProperty("width", `${rect.width}px`);
    selection.style.setProperty("height", `${rect.height}px`);
    label.textContent = `${Math.round(rect.width)} x ${Math.round(rect.height)}`;
  });
  picker.addEventListener("mouseup", (event) => {
    if (!dragging || event.button !== 0) {
      return;
    }
    dragging = false;
    const rect = rectFrom(event);
    if (rect.width < 2 || rect.height < 2) {
      selection.classList.add("hidden");
      return;
    }
    const screen = toScreenPoint(rect.x, rect.y);
    const dpr = window.devicePixelRatio || 1;
    void submit({
      kind: "region",
      x: screen.x,
      y: screen.y,
      width: Math.max(1, Math.round(rect.width * dpr)),
      height: Math.max(1, Math.round(rect.height * dpr)),
      cancelled: false,
    });
  });
}

function mountPointOrWindow(kind: "point" | "window"): void {
  document.body.classList.add("overlay-picker-mode");
  const dim = el("div", { class: "overlay-dim" });
  const picker = el("div", { class: "overlay-picker" });
  const lineV = el("div", { class: "overlay-crosshair-v" });
  const lineH = el("div", { class: "overlay-crosshair-h" });
  const cursorLabel = el("div", { class: "overlay-cursor-label hidden" });
  const hint = el("div", {
    class: "overlay-hint",
    text:
      kind === "point"
        ? "Click to pick a position. Press Esc to cancel."
        : "Click a window to use it as the scan target. Press Esc to cancel.",
  });
  root.replaceChildren(dim, lineV, lineH, cursorLabel, picker, hint);
  installEscape(kind);

  picker.addEventListener("mousemove", (event) => {
    lineV.style.setProperty("left", `${event.clientX}px`);
    lineH.style.setProperty("top", `${event.clientY}px`);
    cursorLabel.classList.remove("hidden");
    cursorLabel.textContent = `${Math.round(event.clientX)}, ${Math.round(event.clientY)}`;
    cursorLabel.style.setProperty("left", `${event.clientX + 14}px`);
    cursorLabel.style.setProperty("top", `${event.clientY + 14}px`);
  });
  picker.addEventListener("mouseleave", () => {
    cursorLabel.classList.add("hidden");
  });
  picker.addEventListener("click", (event) => {
    if (event.button !== 0) {
      return;
    }
    const screen = toScreenPoint(event.clientX, event.clientY);
    void submit({
      kind,
      x: screen.x,
      y: screen.y,
      width: null,
      height: null,
      cancelled: false,
    });
  });
}

function mountVisualizer(): void {
  document.body.classList.add("overlay-visualizer-mode");
  const canvas = el("canvas", { class: "overlay-visualizer" });
  root.replaceChildren(canvas);
  const context = canvas.getContext("2d");

  const resize = () => {
    const dpr = window.devicePixelRatio || 1;
    canvas.width = Math.max(1, Math.round(window.innerWidth * dpr));
    canvas.height = Math.max(1, Math.round(window.innerHeight * dpr));
    canvas.style.width = `${window.innerWidth}px`;
    canvas.style.height = `${window.innerHeight}px`;
    if (context) {
      context.setTransform(dpr, 0, 0, dpr, 0, 0);
    }
  };
  window.addEventListener("resize", resize);
  resize();

  let latest: VisualizerFrames = { enabled: true, frames: [] };

  const draw = () => {
    if (!context) {
      return;
    }
    context.clearRect(0, 0, window.innerWidth, window.innerHeight);
    if (!latest.enabled) {
      return;
    }
    context.font = "12px Consolas, monospace";
    context.textBaseline = "top";
    const dpr = window.devicePixelRatio || 1;
    for (const frame of latest.frames) {
      const color = resolveColorToken(frame.color_token);
      const [rx, ry, rw, rh] = frame.rect;
      const x = (rx - originX) / dpr;
      const y = (ry - originY) / dpr;
      const width = Math.max(0, rw / dpr);
      const height = Math.max(0, rh / dpr);
      context.save();
      context.strokeStyle = color;
      context.fillStyle = color;
      context.lineWidth = Math.max(1, frame.line_width || 1);
      context.setLineDash(frame.dashed ? [6, 4] : []);
      context.strokeRect(x + 0.5, y + 0.5, width, height);
      context.setLineDash([]);
      const badge = frame.state === "cd" && frame.cooldown > 0
        ? `CD ${Math.ceil(frame.cooldown)}s`
        : frame.state.toUpperCase();
      const text = `[${badge}] ${frame.label}${frame.detail ? ` - ${frame.detail}` : ""}`;
      const metrics = context.measureText(text);
      const labelY = y > 20 ? y - 18 : y + 2;
      context.fillStyle = resolveColorToken("--bg-elevated");
      context.fillRect(x, labelY, metrics.width + 10, 16);
      context.strokeStyle = color;
      context.strokeRect(x + 0.5, labelY + 0.5, metrics.width + 9, 15);
      context.fillStyle = color;
      context.fillText(text, x + 5, labelY + 2);
      context.restore();
    }
  };

  void listen<VisualizerFrames>(EVENTS.visualizerFrames, (event) => {
    latest = event.payload;
    draw();
  }).catch(() => undefined);
  void listen<ThemeDefinition>(EVENTS.themeChanged, (event) => {
    applyTheme(event.payload);
    draw();
  }).catch(() => undefined);
  void api
    .getActiveTheme()
    .then((theme) => {
      applyTheme(theme);
      draw();
    })
    .catch(() => {
      applyTheme(DEFAULT_THEME);
    });
  window.addEventListener("resize", draw);
}

if (mode === "visualizer") {
  mountVisualizer();
} else {
  void api
    .getActiveTheme()
    .then((theme) => applyTheme(theme))
    .catch(() => applyTheme(DEFAULT_THEME));
  if (mode === "region") {
    mountRegion();
  } else {
    mountPointOrWindow(mode);
  }
}
