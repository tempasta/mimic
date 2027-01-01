// Advanced Trigger dialog: trigger mode, match mode, regex, fire-once, extra
// templates, max cycles, stop minutes, action delay and macro hotkey.

import { open } from "@tauri-apps/plugin-dialog";
import { button, checkbox, el, field, selectControl, setChildren, wrapSelect } from "../../lib/dom";
import { parseNumber } from "../../lib/format";
import { triggerModesFromStore } from "../../lib/actions";
import { state } from "../../state";
import * as api from "../../api";
import { errorMessage } from "../../api";
import type { AdvancedTriggerPatch, Macro } from "../../types";
import { openModal } from "./modal";

export function openAdvancedTriggerDialog(
  macro: Macro,
  profileName: string,
): Promise<Macro | null> {
  return new Promise((resolve) => {
    let result: Macro | null = null;
    const trigger = macro.trigger;
    const extras = [...trigger.template_paths];
    let selectedExtra = -1;

    const errorNode = el("div", { class: "modal-error hidden" });
    const modes = triggerModesFromStore(state.triggerModes);
    const modeSelect = selectControl(
      modes.map((item) => ({ value: item.key, label: item.label })),
      trigger.mode,
      () => undefined,
      { ariaLabel: "Trigger mode" },
    );
    const matchSelect = selectControl(
      [
        { value: "any", label: "any" },
        { value: "all", label: "all" },
      ],
      trigger.match_mode === "all" ? "all" : "any",
      () => undefined,
      { ariaLabel: "Match mode (multiple templates)" },
    );
    const regexCheck = checkbox(
      "Treat text trigger as regex",
      Boolean(trigger.regex),
      () => undefined,
    );
    const fireOnceCheck = checkbox(
      "Fire once, then stop",
      Boolean(trigger.fire_once),
      () => undefined,
    );
    const extraList = el("div", {
      class: "dialog-list sub-actions-list",
      role: "listbox",
      ariaLabel: "Extra template images",
    });
    const maxCyclesInput = el("input", {
      type: "number",
      class: "input",
      min: 0,
      step: 1,
      value: String(trigger.max_cycles),
      ariaLabel: "Max cycles (0 = unlimited)",
    });
    const stopMinutesInput = el("input", {
      type: "number",
      class: "input",
      min: 0,
      step: 0.1,
      value: String(Math.round((trigger.stop_after_seconds / 60) * 100) / 100),
      ariaLabel: "Stop after minutes (0 = off)",
    });
    const actionDelayInput = el("input", {
      type: "number",
      class: "input",
      min: 0,
      step: 0.05,
      value: String(trigger.action_delay),
      ariaLabel: "Delay between actions (sec)",
    });
    const hotkeyInput = el("input", {
      type: "text",
      class: "input",
      value: macro.hotkey,
      placeholder: "ctrl+shift+f8",
      ariaLabel: "Macro hotkey",
    });

    const renderExtras = () => {
      if (extras.length === 0) {
        setChildren(
          extraList,
          el("div", { class: "empty-state", text: "No extra template images." }),
        );
        return;
      }
      setChildren(
        extraList,
        ...extras.map((path, index) =>
          el(
            "div",
            {
              class: ["dialog-list-row", "clickable", index === selectedExtra ? "selected" : ""]
                .filter(Boolean)
                .join(" "),
              role: "option",
              ariaSelected: index === selectedExtra,
              title: path,
              on: {
                click: () => {
                  selectedExtra = index;
                  renderExtras();
                },
              },
            },
            el("span", { class: "grow", text: path }),
          ),
        ),
      );
    };

    const showError = (message: string) => {
      errorNode.textContent = message;
      errorNode.classList.remove("hidden");
    };

    const addImages = async () => {
      let selected: string | string[] | null;
      try {
        selected = await open({
          title: "Add template images",
          multiple: true,
          directory: false,
          filters: [
            { name: "Images", extensions: ["png", "jpg", "jpeg", "bmp"] },
            { name: "All files", extensions: ["*"] },
          ],
        });
      } catch (error) {
        showError(errorMessage(error));
        return;
      }
      if (!selected) {
        return;
      }
      const paths = Array.isArray(selected) ? selected : [selected];
      for (const sourcePath of paths) {
        try {
          const rel = await api.addTemplateImage(profileName, sourcePath);
          if (rel && !extras.includes(rel)) {
            extras.push(rel);
          }
        } catch {
          // Skip unreadable images, matching the Python dialog.
        }
      }
      renderExtras();
    };

    const captureRegion = async () => {
      try {
        const capture = await api.pickRegionInteractive(profileName, macro.name, "extra_template");
        if (capture && capture.path && !extras.includes(capture.path)) {
          extras.push(capture.path);
          renderExtras();
        }
      } catch (error) {
        showError(errorMessage(error));
      }
    };

    const removeSelected = () => {
      if (selectedExtra < 0 || selectedExtra >= extras.length) {
        return;
      }
      extras.splice(selectedExtra, 1);
      selectedExtra = -1;
      renderExtras();
    };

    const handle = openModal({
      title: `Advanced Trigger - ${macro.name}`,
      size: "lg",
      body: [
        el(
          "div",
          { class: "dialog-form" },
          field("Trigger mode:", wrapSelect(modeSelect)),
          field("Match mode (multiple templates):", wrapSelect(matchSelect)),
          regexCheck,
          fireOnceCheck,
          el(
            "div",
            { class: "field" },
            el("span", { class: "field-label", text: "Extra template images:" }),
            extraList,
            el(
              "div",
              { class: "sub-actions-row" },
              button(
                "Add Image File...",
                () => {
                  void addImages();
                },
                { iconName: "plus", class: "btn-sm" },
              ),
              button(
                "Capture Region...",
                () => {
                  void captureRegion();
                },
                { iconName: "camera", class: "btn-sm" },
              ),
              button(
                "Remove Selected",
                removeSelected,
                { iconName: "trash", class: "btn-sm", disabled: selectedExtra < 0 },
              ),
            ),
          ),
          el(
            "div",
            { class: "dialog-grid" },
            field("Max cycles (0 = unlimited):", maxCyclesInput),
            field("Stop after minutes (0 = off):", stopMinutesInput),
            field("Delay between actions (sec):", actionDelayInput),
            field("Macro hotkey (e.g. ctrl+shift+f8):", hotkeyInput),
          ),
          errorNode,
        ),
      ],
      footer: null,
      onClose: () => resolve(result),
      onEnter: () => {
        void apply();
      },
    });

    const apply = async () => {
      errorNode.classList.add("hidden");
      const maxCycles = parseNumber(maxCyclesInput.value || "0");
      const stopMinutes = parseNumber(stopMinutesInput.value || "0");
      const actionDelay = parseNumber(actionDelayInput.value || "0");
      if (maxCycles === null || stopMinutes === null || actionDelay === null) {
        showError("Max cycles, stop minutes and action delay must be numbers.");
        return;
      }
      const hotkey = hotkeyInput.value.trim();
      if (hotkey) {
        try {
          const valid = await api.validateHotkey(hotkey);
          if (!valid) {
            showError("Invalid hotkey. Use combinations like ctrl+shift+f8.");
            return;
          }
        } catch {
          // Validation is best effort when the backend is a scaffold stub.
        }
      }
      const patch: AdvancedTriggerPatch = {
        mode: modeSelect.value,
        match_mode: matchSelect.value,
        regex: Boolean(regexCheck.querySelector<HTMLInputElement>("input")?.checked),
        fire_once: Boolean(fireOnceCheck.querySelector<HTMLInputElement>("input")?.checked),
        template_paths: [...extras],
        max_cycles: Math.max(0, Math.round(maxCycles)),
        stop_after_seconds: Math.max(0, stopMinutes * 60),
        action_delay: Math.max(0, actionDelay),
        hotkey,
      };
      try {
        const updated = await api.updateMacroAdvanced(profileName, macro.name, patch);
        result = updated;
        handle.close();
      } catch (error) {
        showError(errorMessage(error));
      }
    };

    handle.setFooter([
      button(
        "Apply",
        () => {
          void apply();
        },
        { variant: "primary", iconName: "check" },
      ),
      button(
        "Cancel",
        () => {
          handle.close();
        },
        { variant: "ghost", iconName: "x" },
      ),
    ]);
    renderExtras();
  });
}
