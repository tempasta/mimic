// Left sidebar: profile bar, macro micro-toolbar, queue table and footer.

import { button, el, setChildren } from "../lib/dom";
import { icon } from "../icons";
import { activeProfile, state, subscribe } from "../state";
import {
  deleteMacroFlow,
  duplicateMacroFlow,
  newMacroFlow,
  saveAll,
  startAllFlow,
  stopAllFlow,
  togglePauseAllFlow,
} from "../appOps";
import { mountProfileBar } from "./profileBar";
import { mountMacroTable } from "./macroTable";

const HEAD_CELLS = ["On", "State", "Macro Name", "Hotkey", "Last Run", "Mode"];

export function mountSidebar(container: HTMLElement): void {
  const profileHost = el("div", { class: "profile-host" });
  const tableHost = el("div", { class: "macro-table-host" });
  const pauseBtn = button(
    "Pause All",
    () => {
      void togglePauseAllFlow();
    },
    { iconName: "pause", class: "btn-sm" },
  );
  const startAllBtn = button(
    "Start All",
    () => {
      void startAllFlow();
    },
    { iconName: "play", class: "btn-sm btn-success" },
  );
  const stopAllBtn = button(
    "Stop All",
    () => {
      void stopAllFlow();
    },
    { iconName: "square", class: "btn-sm btn-danger" },
  );
  const toolbar = el(
    "div",
    { class: "micro-toolbar" },
    button(
      "New Macro",
      () => {
        void newMacroFlow();
      },
      { iconName: "plus", class: "btn-sm" },
    ),
    button(
      "Duplicate",
      () => {
        void duplicateMacroFlow();
      },
      { iconName: "copy", class: "btn-sm", disabled: !state.selectedMacroName },
    ),
    button(
      "Delete",
      () => {
        void deleteMacroFlow();
      },
      { iconName: "trash", class: "btn-sm", disabled: !state.selectedMacroName },
    ),
    button(
      "Save All",
      () => {
        void saveAll();
      },
      { iconName: "save", class: "btn-sm" },
    ),
  );
  const tableHead = el(
    "div",
    { class: "macro-table-head", role: "row" },
    ...HEAD_CELLS.map((label, index) =>
      el("span", {
        text: label,
        class: index === 0 || index === 1 || index === 3 || index === 4 ? "center" : "",
      }),
    ),
  );
  const footer = el("div", { class: "sidebar-footer" }, startAllBtn, stopAllBtn, pauseBtn);

  container.classList.add("sidebar");
  setChildren(
    container,
    el("div", { class: "sidebar-top" }, profileHost, toolbar),
    el("div", { class: "sidebar-table-wrap" }, tableHead, tableHost),
    footer,
  );

  mountProfileBar(profileHost);
  mountMacroTable(tableHost);

  const syncFooter = () => {
    const macro = activeProfile()?.macros.find((item) => item.name === state.selectedMacroName);
    const duplicateBtn = toolbar.querySelectorAll<HTMLButtonElement>("button")[1];
    const deleteBtn = toolbar.querySelectorAll<HTMLButtonElement>("button")[2];
    if (duplicateBtn) {
      duplicateBtn.disabled = !macro;
    }
    if (deleteBtn) {
      deleteBtn.disabled = !macro;
    }
    const paused = Boolean(state.runner.paused);
    pauseBtn.classList.toggle("btn-warning", paused);
    const label = pauseBtn.querySelector(".btn-label");
    if (label) {
      label.textContent = paused ? "Resume All" : "Pause All";
    }
    const iconHost = pauseBtn.querySelector("svg");
    const nextIcon = paused ? "play" : "pause";
    if (iconHost && iconHost.getAttribute("data-icon-name") !== nextIcon) {
      const replacement = icon(nextIcon, 14);
      replacement.setAttribute("data-icon-name", nextIcon);
      iconHost.replaceWith(replacement);
    }
  };
  syncFooter();
  subscribe(["sidebar", "table", "runner", "macro"], syncFooter);
}
