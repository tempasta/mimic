// Custom titlebar with global triggers and window controls.

import { el, setChildren } from "../lib/dom";
import { icon } from "../icons";
import logoUrl from "../../assets/logo.svg";
import { subscribe, state } from "../state";
import {
  minimizeWindow,
  openSettings,
  openStats,
  requestAppClose,
  runHealthCheck,
  toggleMaximizeWindow,
  toggleVisualizer,
} from "../appOps";
import { openHelpDialog } from "./dialogs/helpDialog";

export function mountTitlebar(container: HTMLElement): void {
  const render = () => {
    const visualizerLabel = state.visualizerEnabled
      ? "Hide Scan Visualizer"
      : "Show Scan Visualizer";
    const triggerButton = (
      label: string,
      iconName: string,
      onClick: () => void,
      extra: { active?: boolean; title?: string; disabled?: boolean; tour?: string } = {},
    ) =>
      el(
        "button",
        {
          type: "button",
          class: ["titlebar-btn", extra.active ? "active" : ""].filter(Boolean).join(" "),
          title: extra.title ?? label,
          ariaLabel: label,
          ariaPressed: extra.active,
          disabled: extra.disabled,
          data: extra.tour ? { tour: extra.tour } : undefined,
          on: { click: onClick },
        },
        icon(iconName, 14),
        el("span", { text: label }),
      );
    const winButton = (iconName: string, label: string, onClick: () => void, cls = "") =>
      el(
        "button",
        {
          type: "button",
          class: ["titlebar-win-btn", cls].filter(Boolean).join(" "),
          title: label,
          ariaLabel: label,
          on: { click: onClick },
        },
        icon(iconName, 14),
      );

    setChildren(
      container,
      el(
        "header",
        { class: "titlebar", attrs: { "data-tauri-drag-region": true } },
        el(
          "div",
          { class: "titlebar-brand", attrs: { "data-tauri-drag-region": true } },
          el("img", {
            class: "titlebar-logo",
            attrs: { src: logoUrl, alt: "", draggable: "false" },
          }),
          el("span", {
            text: state.appVersion ? `Mimic v${state.appVersion} (Test Build)` : "Mimic",
            attrs: { "data-tauri-drag-region": true },
          }),
        ),
        el(
          "div",
          { class: "titlebar-actions" },
          triggerButton("App Settings", "settings", openSettings),
          triggerButton("Run Stats", "chart", openStats),
          triggerButton("Health Check", "activity", () => {
            void runHealthCheck();
          }),
          triggerButton(visualizerLabel, state.visualizerEnabled ? "eye-off" : "eye", () => {
            void toggleVisualizer();
          }, {
            active: state.visualizerEnabled,
            title: visualizerLabel,
          }),
          triggerButton("Help", "circle-help", () => {
            openHelpDialog();
          }, {
            title: "Help and guides",
            tour: "help-button",
          }),
        ),
        el("div", { class: "titlebar-spacer", attrs: { "data-tauri-drag-region": true } }),
        el(
          "div",
          { class: "titlebar-window-buttons" },
          winButton("minimize", "Minimize", () => {
            void minimizeWindow();
          }),
          winButton(
            state.maximized ? "restore" : "maximize",
            state.maximized ? "Restore" : "Maximize",
            () => {
              void toggleMaximizeWindow();
            },
          ),
          winButton(
            "x",
            "Close",
            () => {
              void requestAppClose();
            },
            "close",
          ),
        ),
      ),
    );
  };
  render();
  subscribe(["titlebar", "theme", "visualizer"], render);
}
