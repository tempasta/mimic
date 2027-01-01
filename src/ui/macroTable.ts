// Macro queue table: Enable, State, Macro Name, Hotkey, Last Run, Mode.

import { el, setChildren } from "../lib/dom";
import { icon } from "../icons";
import { triggerModeLabel } from "../lib/actions";
import { fmtLast } from "../lib/format";
import { activeProfile, activeProfileName, state, subscribe, workerFor } from "../state";
import type { Macro } from "../types";
import {
  commitMacroRename,
  deleteMacroFlow,
  duplicateMacroFlow,
  reorderMacrosFlow,
  runOnceFlow,
  selectMacroFlow,
  startMacroFlow,
  stopMacroFlow,
  toggleMacroEnabled,
  toggleMacroFlow,
} from "../appOps";
import { contextMenuPoint, openContextMenu } from "./contextMenu";
import { showPrompt } from "./dialogs/confirmDialog";

const STATE_LABELS: Record<string, string> = {
  off: "OFF",
  on: "ON",
  run: "RUN",
  cd: "CD",
};

interface ColumnDef {
  key: string;
  label: string;
  title: string;
  defaultWidth: number;
  minWidth: number;
  maxWidth: number;
  center: boolean;
}

const COLUMNS: ColumnDef[] = [
  {
    key: "enable",
    label: "Enable",
    title: "Enable or disable this macro",
    defaultWidth: 44,
    minWidth: 36,
    maxWidth: 120,
    center: true,
  },
  {
    key: "state",
    label: "State",
    title: "Runner state: ON = active, OFF = stopped, RUN = running, CD = cooldown",
    defaultWidth: 48,
    minWidth: 40,
    maxWidth: 120,
    center: true,
  },
  {
    key: "name",
    label: "Macro Name",
    title: "Macro name",
    defaultWidth: 150,
    minWidth: 80,
    maxWidth: 480,
    center: false,
  },
  {
    key: "hotkey",
    label: "Hotkey",
    title: "Hotkey that starts or stops this macro",
    defaultWidth: 58,
    minWidth: 44,
    maxWidth: 180,
    center: true,
  },
  {
    key: "last",
    label: "Last Run",
    title: "Time since the last run",
    defaultWidth: 78,
    minWidth: 68,
    maxWidth: 180,
    center: true,
  },
  {
    key: "mode",
    label: "Mode",
    title: "Trigger mode",
    defaultWidth: 64,
    minWidth: 48,
    maxWidth: 180,
    center: false,
  },
];

const STORAGE_KEY = "mimic.macroTableColumns";

type ColumnWidths = Record<string, number>;

function clampWidth(column: ColumnDef, value: number): number {
  return Math.round(Math.min(column.maxWidth, Math.max(column.minWidth, value)));
}

function loadColumnWidths(): ColumnWidths {
  const widths: ColumnWidths = {};
  for (const column of COLUMNS) {
    widths[column.key] = column.defaultWidth;
  }
  try {
    const raw = window.localStorage.getItem(STORAGE_KEY);
    if (raw) {
      const parsed: unknown = JSON.parse(raw);
      if (parsed && typeof parsed === "object") {
        const stored = parsed as Record<string, unknown>;
        for (const column of COLUMNS) {
          const value = stored[column.key];
          if (typeof value === "number" && Number.isFinite(value)) {
            widths[column.key] = clampWidth(column, value);
          }
        }
      }
    }
  } catch {
    // Storage can be unavailable in restricted webview contexts.
  }
  return widths;
}

let columnWidths = loadColumnWidths();

function saveColumnWidths(): void {
  try {
    window.localStorage.setItem(STORAGE_KEY, JSON.stringify(columnWidths));
  } catch {
    // Ignore storage failures.
  }
}

function applyColumnTemplate(table: HTMLElement): void {
  const template = COLUMNS.map((column) => `${columnWidths[column.key]}px`).join(" ");
  table.style.setProperty("--macro-cols", template);
}

function startResize(
  event: PointerEvent,
  column: ColumnDef,
  handle: HTMLElement,
  table: HTMLElement,
): void {
  if (event.button !== 0) {
    return;
  }
  event.preventDefault();
  event.stopPropagation();
  const startX = event.clientX;
  const startWidth = columnWidths[column.key] ?? column.defaultWidth;
  handle.setPointerCapture(event.pointerId);
  handle.classList.add("dragging");
  document.body.style.cursor = "col-resize";
  const onMove = (moveEvent: PointerEvent) => {
    const next = clampWidth(column, startWidth + (moveEvent.clientX - startX));
    if (next === columnWidths[column.key]) {
      return;
    }
    columnWidths = { ...columnWidths, [column.key]: next };
    applyColumnTemplate(table);
  };
  const end = (endEvent: PointerEvent) => {
    handle.removeEventListener("pointermove", onMove);
    handle.removeEventListener("pointerup", end);
    handle.removeEventListener("pointercancel", end);
    handle.classList.remove("dragging");
    document.body.style.cursor = "";
    try {
      handle.releasePointerCapture(endEvent.pointerId);
    } catch {
      // Pointer capture may already have been released.
    }
    saveColumnWidths();
  };
  handle.addEventListener("pointermove", onMove);
  handle.addEventListener("pointerup", end);
  handle.addEventListener("pointercancel", end);
}

let signature = "";
let draggingName: string | null = null;
let dropTargetName: string | null = null;

export function mountMacroTable(container: HTMLElement): void {
  container.dataset.tour = "macro-table";

  const ensureSelected = async (macroName: string): Promise<boolean> => {
    const profile = activeProfile();
    if (!profile?.macros.some((macro) => macro.name === macroName)) {
      return false;
    }
    if (state.selectedMacroName !== macroName) {
      await selectMacroFlow(macroName);
    }
    return true;
  };

  const renameMacroFromMenu = async (macro: Macro) => {
    if (!(await ensureSelected(macro.name))) {
      return;
    }
    const newName = await showPrompt({
      title: "Rename Macro",
      message: `Enter a new name for '${macro.name}':`,
      label: "Macro name",
      value: macro.name,
      confirmLabel: "Rename",
      validate: (value) => {
        if (!value) {
          return "Please enter a macro name.";
        }
        const profile = activeProfile();
        if (
          value !== macro.name &&
          profile?.macros.some((item) => item.name === value)
        ) {
          return `A macro named '${value}' already exists.`;
        }
        return null;
      },
    });
    if (!newName || newName === macro.name) {
      return;
    }
    await commitMacroRename(macro.name, newName);
  };

  const duplicateMacroFromMenu = async (macro: Macro) => {
    if (!(await ensureSelected(macro.name))) {
      return;
    }
    await duplicateMacroFlow();
  };

  const deleteMacroFromMenu = async (macro: Macro) => {
    if (!(await ensureSelected(macro.name))) {
      return;
    }
    await deleteMacroFlow();
  };

  const openMacroMenu = (event: MouseEvent, macro: Macro, row: HTMLElement) => {
    event.preventDefault();
    event.stopPropagation();
    if (!activeProfile()?.macros.some((item) => item.name === macro.name)) {
      return;
    }
    void selectMacroFlow(macro.name);
    const worker = workerFor(activeProfileName(), macro.name);
    const running = Boolean(worker && worker.state !== "off");
    const point = contextMenuPoint(event, row);
    openContextMenu({
      x: point.x,
      y: point.y,
      ariaLabel: `Actions for ${macro.name}`,
      items: [
        {
          label: running ? "Stop Macro" : "Start Macro",
          icon: running ? "square" : "play",
          action: () => {
            void (running ? stopMacroFlow(macro.name) : startMacroFlow(macro.name));
          },
        },
        {
          label: "Run Once",
          icon: "skip-forward",
          action: () => {
            void runOnceFlow(macro.name);
          },
        },
        { separator: true },
        {
          label: macro.enabled ? "Disable Macro" : "Enable Macro",
          icon: macro.enabled ? "x" : "check",
          action: () => {
            void toggleMacroEnabled(macro);
          },
        },
        { separator: true },
        {
          label: "Rename...",
          icon: "pencil",
          action: () => {
            void renameMacroFromMenu(macro);
          },
        },
        {
          label: "Duplicate",
          icon: "copy",
          action: () => {
            void duplicateMacroFromMenu(macro);
          },
        },
        {
          label: "Delete",
          icon: "trash",
          danger: true,
          action: () => {
            void deleteMacroFromMenu(macro);
          },
        },
      ],
    });
  };

  const build = () => {
    const profile = activeProfile();
    const macros = profile?.macros ?? [];
    const sig = JSON.stringify({
      selected: state.selectedMacroName,
      macros: macros.map((macro) => [
        macro.name,
        macro.enabled,
        macro.hotkey,
        macro.trigger.mode,
        macro.trigger.cooldown_seconds,
      ]),
    });
    if (sig !== signature) {
      signature = sig;
      renderRows(macros);
    }
    updateDynamicCells();
  };

  const buildHeader = (table: HTMLElement) => {
    const head = el("div", { class: "macro-table-head", role: "row" });
    for (const column of COLUMNS) {
      const resizer = el("span", {
        class: "macro-col-resizer",
        title: `Drag to resize ${column.label}`,
        attrs: {
          role: "separator",
          "aria-orientation": "vertical",
          "aria-label": `Resize ${column.label} column`,
        },
        on: {
          pointerdown: (event) => {
            startResize(event as PointerEvent, column, resizer, table);
          },
          dblclick: (event) => {
            event.preventDefault();
            event.stopPropagation();
            columnWidths = { ...columnWidths, [column.key]: column.defaultWidth };
            applyColumnTemplate(table);
            saveColumnWidths();
          },
        },
      });
      const cell = el(
        "div",
        {
          class: ["macro-head-cell", column.center ? "center" : ""].filter(Boolean).join(" "),
          title: column.title,
          role: "columnheader",
        },
        el("span", { class: "macro-head-label", text: column.label }),
        resizer,
      );
      head.appendChild(cell);
    }
    table.appendChild(head);
  };

  const renderRows = (macros: Macro[]) => {
    if (macros.length === 0) {
      setChildren(
        container,
        el(
          "div",
          { class: "empty-state" },
          icon("list", 20),
          el("span", { class: "empty-state-title", text: "No macros yet" }),
          el("span", { text: "Create a macro with New Macro to get started." }),
        ),
      );
      return;
    }
    const table = el("div", { class: "macro-table", role: "listbox", ariaLabel: "Macros" });
    applyColumnTemplate(table);
    buildHeader(table);
    for (const macro of macros) {
      table.appendChild(buildRow(macro));
    }
    setChildren(container, table);
  };

  const buildRow = (macro: Macro): HTMLElement => {
    const selected = state.selectedMacroName === macro.name;
    const row = el("div", {
      class: ["macro-row", selected ? "selected" : "", macro.enabled ? "" : "disabled"]
        .filter(Boolean)
        .join(" "),
      role: "option",
      ariaSelected: selected,
      attrs: { draggable: "true" },
      data: { macro: macro.name },
    });
    const onToggle = el(
      "button",
      {
        type: "button",
        class: ["macro-on-toggle", macro.enabled ? "checked" : ""].filter(Boolean).join(" "),
        title: macro.enabled ? "Disable macro" : "Enable macro",
        ariaLabel: `${macro.enabled ? "Disable" : "Enable"} ${macro.name}`,
        ariaPressed: macro.enabled,
        on: {
          click: (event) => {
            event.stopPropagation();
            void toggleMacroEnabled(macro);
          },
        },
      },
      macro.enabled ? icon("check", 12) : null,
    );
    const stateCell = el("span", { class: "macro-cell macro-cell-center macro-state" });
    stateCell.dataset.stateFor = macro.name;
    const lastCell = el("span", { class: "macro-cell macro-cell-center", text: fmtLast(macro.last_run) });
    lastCell.dataset.lastFor = macro.name;

    setChildren(
      row,
      el("span", { class: "macro-cell macro-cell-center" }, onToggle),
      stateCell,
      el("span", { class: "macro-cell", text: macro.name, title: macro.name }),
      el("span", {
        class: "macro-cell macro-cell-center mono",
        text: macro.hotkey || "-",
        title: macro.hotkey,
      }),
      lastCell,
      el("span", {
        class: "macro-cell",
        text: triggerModeLabel(macro.trigger.mode),
        title: triggerModeLabel(macro.trigger.mode),
      }),
    );

    row.addEventListener("click", () => {
      selectMacroFlow(macro.name);
    });
    row.addEventListener("dblclick", (event) => {
      const target = event.target as HTMLElement | null;
      if (target && target.closest(".macro-on-toggle")) {
        return;
      }
      void toggleMacroFlow(macro.name);
    });
    row.addEventListener("contextmenu", (event) => {
      openMacroMenu(event, macro, row);
    });

    row.addEventListener("dragstart", (event) => {
      draggingName = macro.name;
      row.classList.add("dragging");
      event.dataTransfer?.setData("text/plain", macro.name);
      if (event.dataTransfer) {
        event.dataTransfer.effectAllowed = "move";
      }
    });
    row.addEventListener("dragend", () => {
      draggingName = null;
      dropTargetName = null;
      row.classList.remove("dragging");
      document.querySelectorAll(".macro-row.drag-over").forEach((node) => {
        node.classList.remove("drag-over");
      });
    });
    row.addEventListener("dragover", (event) => {
      if (!draggingName || draggingName === macro.name) {
        return;
      }
      event.preventDefault();
      if (dropTargetName !== macro.name) {
        document.querySelectorAll(".macro-row.drag-over").forEach((node) => {
          node.classList.remove("drag-over");
        });
        row.classList.add("drag-over");
        dropTargetName = macro.name;
      }
      if (event.dataTransfer) {
        event.dataTransfer.dropEffect = "move";
      }
    });
    row.addEventListener("dragleave", () => {
      if (dropTargetName === macro.name) {
        row.classList.remove("drag-over");
        dropTargetName = null;
      }
    });
    row.addEventListener("drop", (event) => {
      event.preventDefault();
      const source = draggingName;
      const target = macro.name;
      row.classList.remove("drag-over");
      draggingName = null;
      dropTargetName = null;
      if (!source || source === target) {
        return;
      }
      const profile = activeProfile();
      if (!profile) {
        return;
      }
      const names = profile.macros.map((item) => item.name);
      const from = names.indexOf(source);
      const to = names.indexOf(target);
      if (from < 0 || to < 0) {
        return;
      }
      names.splice(from, 1);
      names.splice(to, 0, source);
      const byName = new Map(profile.macros.map((item) => [item.name, item]));
      profile.macros = names
        .map((name) => byName.get(name))
        .filter((item): item is Macro => Boolean(item));
      signature = "";
      void reorderMacrosFlow(names);
    });
    return row;
  };

  const updateDynamicCells = () => {
    const profileName = activeProfileName();
    const rows = container.querySelectorAll<HTMLElement>(".macro-row");
    for (const row of rows) {
      const name = row.dataset.macro ?? "";
      const selected = state.selectedMacroName === name;
      row.classList.toggle("selected", selected);
      row.setAttribute("aria-selected", String(selected));
      const worker = workerFor(profileName, name);
      const runnerState = worker?.state ?? "off";
      const stateCell = row.querySelector<HTMLElement>(`[data-state-for]`);
      if (stateCell) {
        let label = STATE_LABELS[runnerState] ?? "OFF";
        if (runnerState === "cd" && worker && worker.cooldown_remaining > 0) {
          label = `${Math.ceil(worker.cooldown_remaining)}s`;
        }
        stateCell.textContent = label;
        stateCell.className = `macro-cell macro-cell-center macro-state state-${runnerState}`;
      }
      row.classList.toggle("state-run", runnerState === "run");
      row.classList.toggle("state-on", runnerState === "on");
      row.classList.toggle("state-cd", runnerState === "cd");
      const lastCell = row.querySelector<HTMLElement>(`[data-last-for]`);
      if (lastCell) {
        const macro = activeProfile()?.macros.find((item) => item.name === name);
        const last = worker?.last_run ?? macro?.last_run ?? 0;
        lastCell.textContent = fmtLast(last);
      }
    }
  };

  build();
  subscribe(["table", "runner", "macro"], () => {
    if (draggingName) {
      return;
    }
    build();
  });
}
