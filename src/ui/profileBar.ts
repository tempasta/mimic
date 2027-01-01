// Profile selector, profile icon actions and the single Import / Export menu.

import { el, iconButton, selectControl, wrapSelect } from "../lib/dom";
import { icon } from "../icons";
import { activeProfileName, state, subscribe } from "../state";
import {
  cleanUnusedImagesFlow,
  deleteProfileFlow,
  exportMacroFlow,
  exportProfileFlow,
  importBase64Flow,
  importFileFlow,
  newProfileFlow,
  renameProfileFlow,
  switchProfile,
} from "../appOps";

let menuOpen = false;

function closeMenu(): void {
  menuOpen = false;
  document.querySelectorAll(".dropdown-menu").forEach((node) => node.remove());
  document.removeEventListener("mousedown", onOutsideClick, true);
  document.removeEventListener("keydown", onMenuKeydown, true);
}

function onOutsideClick(event: MouseEvent): void {
  const target = event.target as Element | null;
  if (target && target.closest && target.closest(".dropdown")) {
    return;
  }
  closeMenu();
}

function onMenuKeydown(event: KeyboardEvent): void {
  if (event.key === "Escape") {
    closeMenu();
  }
}

export function mountProfileBar(container: HTMLElement): void {
  const render = () => {
    const profiles = state.stateFile.profiles;
    const current = activeProfileName();
    const profileSelect = selectControl(
      profiles.map((profile) => ({ value: profile.name, label: profile.name })),
      current,
      (value) => {
        void switchProfile(value);
      },
      { class: "select-sm", ariaLabel: "Profile", title: "Active profile" },
    );
    profileSelect.setAttribute("data-profile-select", "true");

    const newBtn = iconButton("plus", "New profile", () => {
      void newProfileFlow();
    }, { size: 14, class: "icon-btn-sm", title: "New", ariaLabel: "New profile" });
    const renameBtn = iconButton("pencil", "Rename profile", () => {
      void renameProfileFlow();
    }, { size: 14, class: "icon-btn-sm", title: "Rename", ariaLabel: "Rename profile" });
    const deleteBtn = iconButton("trash", "Delete profile", () => {
      void deleteProfileFlow();
    }, {
      size: 14,
      class: "icon-btn-sm icon-btn-danger",
      title: "Delete",
      ariaLabel: "Delete profile",
      disabled: profiles.length <= 1,
    });

    const dropdown = el("div", { class: "dropdown" });
    const menuButton = el(
      "button",
      {
        type: "button",
        class: "btn btn-sm",
        title: "Import / Export",
        ariaLabel: "Import / Export",
        ariaExpanded: menuOpen,
        on: {
          click: (event) => {
            event.stopPropagation();
            if (menuOpen) {
              closeMenu();
              render();
              return;
            }
            menuOpen = true;
            render();
          },
        },
      },
      icon("arrow-down-up", 14),
      el("span", { class: "btn-label", text: "Import / Export" }),
      icon("chevron-down", 12),
    );
    dropdown.appendChild(menuButton);
    if (menuOpen) {
      const item = (label: string, iconName: string, action: () => void, disabled = false) =>
        el(
          "button",
          {
            type: "button",
            class: "dropdown-item",
            role: "menuitem",
            disabled,
            on: {
              click: (event) => {
                event.stopPropagation();
                closeMenu();
                render();
                action();
              },
            },
          },
          icon(iconName, 14),
          el("span", { text: label }),
        );
      const menu = el(
        "div",
        { class: "dropdown-menu", role: "menu" },
        item("Import Base64", "clipboard-paste", () => {
          void importBase64Flow();
        }),
        item("Import .txt", "file-text", () => {
          void importFileFlow();
        }),
        item("Export Profile", "upload", () => {
          void exportProfileFlow();
        }, profiles.length === 0),
        item("Export Macro", "download", () => {
          void exportMacroFlow();
        }, !current),
        item("Clean Unused Images", "eraser", () => {
          void cleanUnusedImagesFlow();
        }, !current),
      );
      dropdown.appendChild(menu);
      document.addEventListener("mousedown", onOutsideClick, true);
      document.addEventListener("keydown", onMenuKeydown, true);
    }
    container.replaceChildren(
      el(
        "div",
        { class: "profile-bar" },
        wrapSelect(profileSelect),
        newBtn,
        renameBtn,
        deleteBtn,
        dropdown,
      ),
    );
  };
  render();
  subscribe(["sidebar", "table"], render);
}
