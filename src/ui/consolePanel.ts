// Docked collapsible console with client-side level filter and find box.

import { button, el, selectControl, setChildren, wrapSelect } from "../lib/dom";
import { icon } from "../icons";
import { clearLogFlow, saveLogFlow } from "../appOps";
import { setConsoleState, state, subscribe } from "../state";
import type { LogEntry, LogLevel } from "../types";

const LEVEL_OPTIONS: Array<{ value: string; label: string }> = [
  { value: "all", label: "All" },
  { value: "info", label: "Info" },
  { value: "success", label: "Success" },
  { value: "warning", label: "Warning" },
  { value: "error", label: "Error" },
];

function glyphFor(level: LogLevel): string {
  switch (level) {
    case "success":
      return "check-circle";
    case "warning":
      return "alert-triangle";
    case "error":
      return "x-circle";
    default:
      return "info";
  }
}

function visibleLogs(): LogEntry[] {
  const query = state.consoleQuery.trim().toLowerCase();
  const level = state.consoleLevel;
  return state.logs.filter((entry) => {
    if (level !== "all" && entry.level !== level) {
      return false;
    }
    if (!query) {
      return true;
    }
    const haystack = `${entry.message} ${entry.macro_name ?? ""}`.toLowerCase();
    return haystack.includes(query);
  });
}

export function mountConsolePanel(container: HTMLElement): void {
  const output = el("div", {
    class: "log-output selectable",
    role: "log",
    ariaLabel: "Console output",
  });
  let lastRenderedKey = "";
  let atBottom = true;

  const levelSelect = selectControl(
    LEVEL_OPTIONS,
    state.consoleLevel,
    (value) => {
      setConsoleState({ consoleLevel: value as typeof state.consoleLevel });
    },
    { class: "select-sm", ariaLabel: "Log level filter", title: "Log level filter" },
  );
  const findInput = el("input", {
    type: "search",
    class: "input input-sm find-input",
    placeholder: "Find...",
    ariaLabel: "Find in console",
    title: "Find in console",
    value: state.consoleQuery,
    on: {
      input: () => {
        setConsoleState({ consoleQuery: findInput.value });
      },
    },
  });
  const saveBtn = button(
    "Save Log...",
    () => {
      void saveLogFlow();
    },
    { iconName: "save", class: "btn-sm" },
  );
  const clearBtn = button(
    "Clear",
    () => {
      void clearLogFlow();
    },
    { iconName: "eraser", class: "btn-sm" },
  );
  const toggleBtn = el(
    "button",
    {
      type: "button",
      class: "console-toggle",
      ariaLabel: "Toggle console",
      title: "Toggle console",
      on: {
        click: () => {
          setConsoleState({ consoleOpen: !state.consoleOpen });
        },
      },
    },
    icon(state.consoleOpen ? "chevron-down" : "chevron-right", 14),
    el("span", { text: "Console" }),
  );
  const countLabel = el("span", { class: "muted", text: "" });
  const header = el(
    "div",
    { class: "console-header" },
    toggleBtn,
    countLabel,
    el("div", { class: "spacer" }),
    wrapSelect(levelSelect),
    findInput,
    saveBtn,
    clearBtn,
  );
  const body = el("div", { class: "console-body" }, output);

  output.addEventListener("scroll", () => {
    atBottom = output.scrollTop + output.clientHeight >= output.scrollHeight - 8;
  });

  container.replaceChildren(header, body);

  const renderLogs = (force: boolean) => {
    const entries = visibleLogs();
    const key = `${entries.length}:${entries[entries.length - 1]?.seq ?? 0}:${state.consoleQuery}:${state.consoleLevel}:${state.logs.length}`;
    countLabel.textContent = `${entries.length} / ${state.logs.length}`;
    if (!force && key === lastRenderedKey) {
      return;
    }
    lastRenderedKey = key;
    if (entries.length === 0) {
      setChildren(
        output,
        el("div", {
          class: "log-empty",
          text: state.logs.length === 0 ? "No log entries yet." : "No matching log entries.",
        }),
      );
      return;
    }
    const fragment = document.createDocumentFragment();
    for (const entry of entries) {
      const line = el(
        "div",
        { class: `log-line level-${entry.level}` },
        el("span", { class: "log-glyph" }, icon(glyphFor(entry.level), 13)),
        el("span", { class: "log-time", text: entry.timestamp }),
        entry.macro_name
          ? el("span", { class: "log-macro", text: `[${entry.macro_name}]` })
          : null,
        el("span", { class: "log-body", text: entry.message }),
      );
      fragment.appendChild(line);
    }
    output.replaceChildren(fragment);
    if (atBottom || force) {
      output.scrollTop = output.scrollHeight;
    }
  };

  const renderChrome = () => {
    container.classList.toggle("collapsed", !state.consoleOpen);
    const toggleIcon = toggleBtn.querySelector("svg");
    if (toggleIcon) {
      toggleIcon.replaceWith(icon(state.consoleOpen ? "chevron-down" : "chevron-right", 14));
    }
    if (levelSelect.value !== state.consoleLevel) {
      levelSelect.value = state.consoleLevel;
    }
    if (findInput.value !== state.consoleQuery && document.activeElement !== findInput) {
      findInput.value = state.consoleQuery;
    }
  };

  renderChrome();
  renderLogs(true);
  subscribe("console", () => {
    renderChrome();
    renderLogs(false);
  });
}
