// Window picker: filter, refresh, pick on screen, process-name checkbox.

import { button, checkbox, el, setChildren } from "../../lib/dom";
import * as api from "../../api";
import { errorMessage } from "../../api";
import type { WindowInfo } from "../../types";
import { openModal } from "./modal";

export function openWindowPickerDialog(): Promise<string | null> {
  return new Promise((resolve) => {
    let result: string | null = null;
    let rows: WindowInfo[] = [];
    let selectedIndex = -1;

    const errorNode = el("div", { class: "modal-error hidden" });
    const filterInput = el("input", {
      type: "text",
      class: "input",
      placeholder: "Filter by title or process",
      ariaLabel: "Filter",
    });
    const list = el("div", {
      class: "dialog-list",
      role: "listbox",
      ariaLabel: "Windows",
      attrs: { style: "min-height: 220px; max-height: 300px;" },
    });
    const processCheck = checkbox(
      "Target by process name (auto-detect the window later)",
      false,
      () => undefined,
    );
    const useProcess = () =>
      Boolean(processCheck.querySelector<HTMLInputElement>("input")?.checked);

    const filtered = () => {
      const query = filterInput.value.trim().toLowerCase();
      if (!query) {
        return rows;
      }
      return rows.filter(
        (row) =>
          row.title.toLowerCase().includes(query) ||
          (row.process || "").toLowerCase().includes(query),
      );
    };

    const render = () => {
      const items = filtered();
      if (items.length === 0) {
        setChildren(
          list,
          el("div", { class: "empty-state", text: rows.length === 0 ? "No windows found." : "No matching windows." }),
        );
        return;
      }
      setChildren(
        list,
        ...items.map((row, index) =>
          el(
            "div",
            {
              class: ["dialog-list-row", "clickable", index === selectedIndex ? "selected" : ""]
                .filter(Boolean)
                .join(" "),
              role: "option",
              ariaSelected: index === selectedIndex,
              on: {
                click: () => {
                  selectedIndex = index;
                  render();
                },
                dblclick: () => {
                  selectedIndex = index;
                  choose();
                },
              },
            },
            el("span", { class: "grow", text: row.title }),
            el("span", { class: "muted", text: `[${row.process || "unknown"}]` }),
          ),
        ),
      );
    };

    const load = async () => {
      errorNode.classList.add("hidden");
      try {
        rows = await api.listWindowsDetailed();
        selectedIndex = -1;
        render();
      } catch (error) {
        errorNode.textContent = errorMessage(error);
        errorNode.classList.remove("hidden");
        rows = [];
        render();
      }
    };

    const finish = (value: string) => {
      result = value;
      handle.close();
    };

    const choose = () => {
      const items = filtered();
      const row = items[selectedIndex];
      if (!row) {
        errorNode.textContent = "Select a window first.";
        errorNode.classList.remove("hidden");
        return;
      }
      if (useProcess() && row.process) {
        finish(`proc:${row.process}`);
      } else {
        finish(row.title);
      }
    };

    const pickOnScreen = async () => {
      errorNode.classList.add("hidden");
      try {
        const picked = await api.pickWindowInteractive();
        if (!picked) {
          errorNode.textContent = "No window found at that point.";
          errorNode.classList.remove("hidden");
          return;
        }
        finish(picked);
      } catch (error) {
        errorNode.textContent = errorMessage(error);
        errorNode.classList.remove("hidden");
      }
    };

    filterInput.addEventListener("input", () => {
      selectedIndex = -1;
      render();
    });

    const handle = openModal({
      title: "Pick Target Window",
      size: "lg",
      body: [
        el(
          "div",
          { class: "row" },
          el("span", { class: "field-label", text: "Filter:" }),
          el("div", { class: "grow" }, filterInput),
          button(
            "Refresh",
            () => {
              void load();
            },
            { iconName: "refresh-cw", class: "btn-sm" },
          ),
          button(
            "Pick on Screen",
            () => {
              void pickOnScreen();
            },
            { iconName: "crosshair", class: "btn-sm" },
          ),
        ),
        processCheck,
        list,
        errorNode,
      ],
      footer: null,
      onClose: () => resolve(result),
    });

    handle.setFooter([
      button("Use Selected", choose, { variant: "primary", iconName: "check" }),
      button(
        "Cancel",
        () => {
          handle.close();
        },
        { variant: "ghost", iconName: "x" },
      ),
    ]);
    void load();
  });
}
