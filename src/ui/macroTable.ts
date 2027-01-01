// Macro queue table: On, State, Macro Name, Hotkey, Last Run, Mode.

import { el, setChildren } from "../lib/dom";
import { icon } from "../icons";
import { triggerModeLabel } from "../lib/actions";
import { fmtLast } from "../lib/format";
import { activeProfile, activeProfileName, state, subscribe, workerFor } from "../state";
import type { Macro } from "../types";
import {
  reorderMacrosFlow,
  selectMacroFlow,
  toggleMacroEnabled,
  toggleMacroFlow,
} from "../appOps";

const STATE_LABELS: Record<string, string> = {
  off: "OFF",
  on: "ON",
  run: "RUN",
  cd: "CD",
};

let signature = "";
let draggingName: string | null = null;
let dropTargetName: string | null = null;

export function mountMacroTable(container: HTMLElement): void {
  const build = () => {
    const profile = activeProfile();
    const macros = profile?.macros ?? [];
    const sig = JSON.stringify(
      macros.map((macro) => [
        macro.name,
        macro.enabled,
        macro.hotkey,
        macro.trigger.mode,
        macro.trigger.cooldown_seconds,
      ]),
    );
    if (sig !== signature) {
      signature = sig;
      renderRows(macros);
    } else {
      updateDynamicCells();
    }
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
