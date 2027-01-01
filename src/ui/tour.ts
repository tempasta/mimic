// First-launch guided tour. Highlights key UI areas step by step and ends by
// pointing to the Help toolbar button. Completion is stored in localStorage.

import { button, el, setChildren } from "../lib/dom";
import { icon } from "../icons";
import { hasOpenModal } from "./dialogs/modal";

const TOUR_STORAGE_KEY = "mimic.tourCompleted";

interface TourStep {
  selector: string;
  title: string;
  body: string;
}

const TOUR_STEPS: TourStep[] = [
  {
    selector: ".macro-table-host",
    title: "Macro list",
    body: "Macros live here. Click a row to edit it, use the Enable checkbox to arm it, or drag rows to reorder. Right-click a row for quick actions such as Start, Run Once, Rename, Duplicate and Delete.",
  },
  {
    selector: ".macro-header",
    title: "Macro controls",
    body: "Select a macro to change its name and Trigger Type here. Use Start Macro, Stop Macro or Run Once to control the selected macro.",
  },
  {
    selector: ".detection-card-host",
    title: "Detection & Target",
    body: "Choose what Mimic scans, how input is sent to the target, the confidence or text fields for the current trigger type, and Cooldown and Loop delay. Use Test Match to verify detection before starting a macro.",
  },
  {
    selector: ".preview-card-host",
    title: "Template Preview & Timing",
    body: "Capture or clear the template region, toggle Loop continuously, and open Advanced Trigger for extra templates, match mode, fire once, stop limits and the macro hotkey.",
  },
  {
    selector: ".actions-panel-host",
    title: "Actions",
    body: "Build the steps a macro runs after the trigger fires. Use the toolbar or right-click an action row to edit, duplicate, move, copy, paste or delete steps.",
  },
  {
    selector: ".console-dock",
    title: "Console",
    body: "Watch live logs here. Filter by level, search with Find, save the log to a file or clear the console. Collapse it with the Console header.",
  },
  {
    selector: ".titlebar-actions",
    title: "Toolbar",
    body: "Open App Settings, Run Stats, Health Check and the Scan Visualizer from the toolbar. Window controls stay at the far right.",
  },
  {
    selector: '[data-tour="help-button"]',
    title: "Help and guides",
    body: "Click Help any time for this guided tour and detailed guides on input methods, visual detection, triggers, hotkeys, actions, settings and troubleshooting.",
  },
];

let activeCleanup: (() => void) | null = null;

function readCompleted(): boolean {
  try {
    return window.localStorage.getItem(TOUR_STORAGE_KEY) === "1";
  } catch {
    return false;
  }
}

function markCompleted(): void {
  try {
    window.localStorage.setItem(TOUR_STORAGE_KEY, "1");
  } catch {
    // Storage can be unavailable in restricted webview contexts.
  }
}

export function isTourCompleted(): boolean {
  return readCompleted();
}

export function startTour(): void {
  if (activeCleanup) {
    return;
  }
  const previousFocus = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  const root = el("div", { id: "tour-root", class: "tour-root" });
  const blocker = el("div", { class: "tour-blocker" });
  const spotlight = el("div", { class: "tour-spotlight" });
  const card = el("div", {
    class: "tour-card",
    role: "dialog",
    ariaLabel: "Guided tour",
    attrs: { "aria-modal": "true", "aria-labelledby": "tour-title" },
    tabIndex: -1,
  });
  root.appendChild(blocker);
  root.appendChild(spotlight);
  root.appendChild(card);
  document.body.appendChild(root);

  let index = 0;

  const finish = () => {
    if (!activeCleanup) {
      return;
    }
    markCompleted();
    activeCleanup();
  };

  const updateLayout = () => {
    const step = TOUR_STEPS[index];
    const target = step ? document.querySelector<HTMLElement>(step.selector) : null;
    const margin = 12;
    const pad = 4;
    const viewportWidth = window.innerWidth;
    const viewportHeight = window.innerHeight;
    const targetRect = target ? target.getBoundingClientRect() : null;
    const hasTarget =
      targetRect !== null &&
      targetRect.width > 0 &&
      targetRect.height > 0 &&
      targetRect.bottom > 0 &&
      targetRect.right > 0 &&
      targetRect.top < viewportHeight &&
      targetRect.left < viewportWidth;

    let rect: { left: number; top: number; right: number; bottom: number } | null = null;
    if (hasTarget && targetRect) {
      const left = Math.max(0, targetRect.left - pad);
      const top = Math.max(0, targetRect.top - pad);
      const right = Math.min(viewportWidth, targetRect.right + pad);
      const bottom = Math.min(viewportHeight, targetRect.bottom + pad);
      rect = { left, top, right, bottom };
      spotlight.style.display = "block";
      spotlight.style.left = `${left}px`;
      spotlight.style.top = `${top}px`;
      spotlight.style.width = `${Math.max(0, right - left)}px`;
      spotlight.style.height = `${Math.max(0, bottom - top)}px`;
    } else {
      spotlight.style.display = "none";
    }

    const cardWidth = card.offsetWidth || 340;
    const cardHeight = card.offsetHeight || 170;
    const clamp = (value: number, min: number, max: number) =>
      Math.min(Math.max(min, value), Math.max(min, max));
    const fits = (left: number, top: number) =>
      left >= margin &&
      top >= margin &&
      left + cardWidth <= viewportWidth - margin &&
      top + cardHeight <= viewportHeight - margin;

    let left = (viewportWidth - cardWidth) / 2;
    let top = (viewportHeight - cardHeight) / 2;
    if (rect) {
      const candidates: Array<[number, number]> = [
        [clamp(rect.left, margin, viewportWidth - cardWidth - margin), rect.bottom + 10],
        [clamp(rect.left, margin, viewportWidth - cardWidth - margin), rect.top - cardHeight - 10],
        [rect.right + 12, clamp(rect.top + 12, margin, viewportHeight - cardHeight - margin)],
        [rect.left - cardWidth - 12, clamp(rect.top + 12, margin, viewportHeight - cardHeight - margin)],
      ];
      const chosen = candidates.find(([candidateLeft, candidateTop]) => fits(candidateLeft, candidateTop));
      if (chosen) {
        left = chosen[0];
        top = chosen[1];
      } else {
        left = clamp(rect.left, margin, viewportWidth - cardWidth - margin);
        top = clamp(rect.bottom + 10, margin, viewportHeight - cardHeight - margin);
      }
    }
    card.style.left = `${Math.round(left)}px`;
    card.style.top = `${Math.round(top)}px`;
  };

  const renderStep = (scrollIntoView: boolean) => {
    const step = TOUR_STEPS[index];
    if (!step) {
      finish();
      return;
    }
    const target = document.querySelector<HTMLElement>(step.selector);
    if (scrollIntoView && target) {
      target.scrollIntoView({ block: "nearest", inline: "nearest" });
    }
    setChildren(
      card,
      el(
        "div",
        { class: "tour-header" },
        el(
          "span",
          { class: "tour-progress" },
          icon("lightbulb", 14),
          el("span", { text: `Step ${index + 1} of ${TOUR_STEPS.length}` }),
        ),
        el(
          "button",
          {
            type: "button",
            class: "tour-close",
            title: "Skip tour",
            ariaLabel: "Skip tour",
            on: { click: finish },
          },
          icon("x", 14),
        ),
      ),
      el("div", { class: "tour-title", id: "tour-title", text: step.title }),
      el("div", { class: "tour-body", text: step.body }),
      el(
        "div",
        { class: "tour-footer" },
        button("Skip Tour", finish, { variant: "ghost", class: "btn-sm" }),
        el("div", { class: "spacer" }),
        button(
          "Back",
          () => {
            if (index > 0) {
              index -= 1;
              renderStep(true);
            }
          },
          { variant: "ghost", class: "btn-sm", disabled: index === 0 },
        ),
        button(
          index === TOUR_STEPS.length - 1 ? "Finish" : "Next",
          () => {
            if (index === TOUR_STEPS.length - 1) {
              finish();
              return;
            }
            index += 1;
            renderStep(true);
          },
          { variant: "primary", class: "btn-sm" },
        ),
      ),
    );
    updateLayout();
    window.requestAnimationFrame(() => {
      if (!activeCleanup) {
        return;
      }
      updateLayout();
      card.focus({ preventScroll: true });
    });
  };

  const onKeyDown = (event: KeyboardEvent) => {
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      finish();
    } else if (event.key === "ArrowRight") {
      event.preventDefault();
      if (index < TOUR_STEPS.length - 1) {
        index += 1;
        renderStep(true);
      } else {
        finish();
      }
    } else if (event.key === "ArrowLeft") {
      event.preventDefault();
      if (index > 0) {
        index -= 1;
        renderStep(true);
      }
    }
  };

  const onCardKeyDown = (event: KeyboardEvent) => {
    if (event.key !== "Tab") {
      return;
    }
    const focusables = Array.from(card.querySelectorAll<HTMLElement>("button:not(:disabled)"));
    if (focusables.length === 0) {
      event.preventDefault();
      return;
    }
    const first = focusables[0];
    const last = focusables[focusables.length - 1];
    const active = document.activeElement;
    if (event.shiftKey) {
      if (active === first || active === card) {
        event.preventDefault();
        last?.focus();
      }
    } else if (active === last) {
      event.preventDefault();
      first?.focus();
    }
  };

  const onScroll = () => updateLayout();
  const onResize = () => updateLayout();
  const layoutTimer = window.setInterval(() => updateLayout(), 250);

  document.addEventListener("keydown", onKeyDown, true);
  card.addEventListener("keydown", onCardKeyDown);
  document.addEventListener("scroll", onScroll, true);
  window.addEventListener("resize", onResize);

  activeCleanup = () => {
    window.clearInterval(layoutTimer);
    document.removeEventListener("keydown", onKeyDown, true);
    card.removeEventListener("keydown", onCardKeyDown);
    document.removeEventListener("scroll", onScroll, true);
    window.removeEventListener("resize", onResize);
    root.remove();
    activeCleanup = null;
    if (
      previousFocus &&
      previousFocus !== document.body &&
      document.contains(previousFocus) &&
      typeof previousFocus.focus === "function"
    ) {
      previousFocus.focus({ preventScroll: true });
    }
  };

  renderStep(false);
}

export function maybeStartTour(): void {
  if (readCompleted()) {
    return;
  }
  window.setTimeout(() => {
    if (readCompleted() || activeCleanup) {
      return;
    }
    if (!hasOpenModal()) {
      startTour();
      return;
    }
    let attempts = 0;
    const timer = window.setInterval(() => {
      if (readCompleted() || activeCleanup) {
        window.clearInterval(timer);
        return;
      }
      if (!hasOpenModal()) {
        window.clearInterval(timer);
        startTour();
        return;
      }
      attempts += 1;
      if (attempts >= 150) {
        window.clearInterval(timer);
      }
    }, 400);
  }, 600);
}
