// Actions panel: toolbar and indexed step list with color-coded types.

import { button, cardTitle, el, iconButton, setChildren } from "../lib/dom";
import { icon } from "../icons";
import { actionColorToken, actionIconName, actionLabel, actionSummary } from "../lib/actions";
import { currentMacro, setSelectedActionIndex, state, subscribe } from "../state";
import {
  addActionFlow,
  copyActionFlow,
  duplicateActionFlow,
  editActionFlow,
  moveActionFlow,
  pasteActionFlow,
  removeActionFlow,
} from "../appOps";
import { contextMenuPoint, openContextMenu } from "./contextMenu";

export function mountActionsPanel(container: HTMLElement): void {
  container.dataset.tour = "actions-panel";
  const list = el("div", {
    class: "actions-list",
    role: "listbox",
    ariaLabel: "Actions",
    tabIndex: 0,
  });

  const render = () => {
    const macro = currentMacro();
    const actions = macro?.actions ?? [];
    const selected = state.selectedActionIndex;
    const hasSelection = selected !== null && selected >= 0 && selected < actions.length;

    const toolbar = el(
      "div",
      { class: "actions-toolbar" },
      button(
        "Add",
        () => {
          void addActionFlow();
        },
        { iconName: "plus", class: "btn-sm", disabled: !macro },
      ),
      button(
        "Edit",
        () => {
          if (selected !== null) {
            void editActionFlow(selected);
          }
        },
        { iconName: "pencil", class: "btn-sm", disabled: !hasSelection },
      ),
      button(
        "Remove",
        () => {
          if (selected !== null) {
            void removeActionFlow(selected);
          }
        },
        { iconName: "trash", class: "btn-sm", disabled: !hasSelection },
      ),
      el("span", { class: "header-sep" }),
      iconButton(
        "arrow-up",
        "Up",
        () => {
          if (selected !== null) {
            void moveActionFlow(selected, -1);
          }
        },
        {
          class: "icon-btn-sm",
          title: "Up",
          ariaLabel: "Move action up",
          disabled: !hasSelection || selected === 0,
        },
      ),
      iconButton(
        "arrow-down",
        "Down",
        () => {
          if (selected !== null) {
            void moveActionFlow(selected, 1);
          }
        },
        {
          class: "icon-btn-sm",
          title: "Down",
          ariaLabel: "Move action down",
          disabled: !hasSelection || selected === actions.length - 1,
        },
      ),
      iconButton(
        "copy",
        "Dup",
        () => {
          if (selected !== null) {
            void duplicateActionFlow(selected);
          }
        },
        {
          class: "icon-btn-sm",
          title: "Dup",
          ariaLabel: "Duplicate action",
          disabled: !hasSelection,
        },
      ),
      iconButton(
        "clipboard",
        "Copy",
        () => {
          if (selected !== null) {
            copyActionFlow(selected);
          }
        },
        {
          class: "icon-btn-sm",
          title: "Copy",
          ariaLabel: "Copy action",
          disabled: !hasSelection,
        },
      ),
      iconButton(
        "clipboard-paste",
        "Paste",
        () => {
          void pasteActionFlow();
        },
        {
          class: "icon-btn-sm",
          title: "Paste",
          ariaLabel: "Paste action",
          disabled: !macro || !state.clipboardAction,
        },
      ),
    );

    setChildren(container, cardTitle("Actions", toolbar), list);
    renderList();
  };

  const renderList = () => {
    const macro = currentMacro();
    const actions = macro?.actions ?? [];
    if (actions.length === 0) {
      setChildren(
        list,
        el(
          "div",
          { class: "empty-state" },
          icon("list", 18),
          el("span", { class: "empty-state-title", text: "No actions yet" }),
          el("span", { text: macro ? "Click Add to create the first step." : "Select a macro first." }),
        ),
      );
      return;
    }
    list.replaceChildren();
    actions.forEach((action, index) => {
      const selected = state.selectedActionIndex === index;
      const token = actionColorToken(action.type);
      const colorValue = token.startsWith("--") ? `var(${token})` : token;
      const row = el(
        "div",
        {
          class: ["action-row", selected ? "selected" : ""].filter(Boolean).join(" "),
          role: "option",
          ariaSelected: selected,
          title: actionSummary(action),
          on: {
            click: () => {
              setSelectedActionIndex(index);
            },
            dblclick: () => {
              void editActionFlow(index);
            },
          },
        },
        el("span", { class: "action-index", text: String(index + 1) }),
        el(
          "span",
          { class: "action-sep", text: "|" },
        ),
        el(
          "span",
          {
            class: "action-type",
            style: { "--action-color": colorValue },
            title: actionLabel(action.type),
          },
          icon(actionIconName(action.type), 14),
          el("span", { text: actionLabel(action.type) }),
        ),
        el("span", { class: "action-sep", text: "|" }),
        el("span", { class: "action-summary", text: actionSummary(action) }),
      );
      row.addEventListener("contextmenu", (event) => {
        event.preventDefault();
        event.stopPropagation();
        const point = contextMenuPoint(event, row);
        setSelectedActionIndex(index);
        openContextMenu({
          x: point.x,
          y: point.y,
          ariaLabel: `Actions for step ${index + 1}`,
          items: [
            {
              label: "Edit Action",
              icon: "pencil",
              action: () => {
                void editActionFlow(index);
              },
            },
            {
              label: "Duplicate",
              icon: "copy",
              action: () => {
                void duplicateActionFlow(index);
              },
            },
            {
              label: "Move Up",
              icon: "arrow-up",
              disabled: index === 0,
              action: () => {
                void moveActionFlow(index, -1);
              },
            },
            {
              label: "Move Down",
              icon: "arrow-down",
              disabled: index === actions.length - 1,
              action: () => {
                void moveActionFlow(index, 1);
              },
            },
            { separator: true },
            {
              label: "Copy",
              icon: "clipboard",
              action: () => {
                copyActionFlow(index);
              },
            },
            {
              label: "Paste After",
              icon: "clipboard-paste",
              disabled: !state.clipboardAction,
              action: () => {
                setSelectedActionIndex(index);
                void pasteActionFlow();
              },
            },
            { separator: true },
            {
              label: "Delete",
              icon: "trash",
              danger: true,
              action: () => {
                void removeActionFlow(index);
              },
            },
          ],
        });
      });
      list.appendChild(row);
    });
  };

  list.addEventListener("keydown", (event) => {
    const macro = currentMacro();
    const actions = macro?.actions ?? [];
    if (event.key === "Delete" && state.selectedActionIndex !== null) {
      event.preventDefault();
      event.stopPropagation();
      void removeActionFlow(state.selectedActionIndex);
      return;
    }
    if (event.key === "Enter" && state.selectedActionIndex !== null) {
      event.preventDefault();
      event.stopPropagation();
      void editActionFlow(state.selectedActionIndex);
      return;
    }
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      if (actions.length === 0) {
        return;
      }
      event.preventDefault();
      const current = state.selectedActionIndex ?? -1;
      const next = Math.min(
        actions.length - 1,
        Math.max(0, event.key === "ArrowDown" ? current + 1 : current - 1),
      );
      setSelectedActionIndex(next);
    }
  });

  render();
  subscribe(["actions", "macro", "table"], render);
}
