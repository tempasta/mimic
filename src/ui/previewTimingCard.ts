// Template Preview & Timing card: template image, size, filename, timing
// fields and the Advanced Trigger button.

import { button, cardTitle, checkbox, el } from "../lib/dom";
import { basename, clamp, parseNumber } from "../lib/format";
import { markMacroEdited } from "../lib/macroEdit";
import { currentMacro, subscribe } from "../state";
import {
  clearTriggerImageFlow,
  openAdvancedTriggerFlow,
  pickRegionFlow,
} from "../appOps";
import { invokeCmd } from "../api";
import { convertFileSrc } from "@tauri-apps/api/core";

let previewUrl = "";
let previewPath = "";

export function setTemplatePreviewDataUrl(path: string, dataUrl: string): void {
  if (path) {
    previewPath = path;
    previewUrl = dataUrl;
  }
}

async function loadTemplatePreview(path: string): Promise<string | null> {
  if (!path) {
    return null;
  }
  if (previewPath === path && previewUrl) {
    return previewUrl;
  }
  // The asset protocol may be unavailable in a plain scaffold build; ask the
  // backend for the bytes defensively when such a command exists.
  try {
    const data = await invokeCmd<string | null>("read_template_preview", { path });
    if (typeof data === "string" && data.length > 0) {
      previewPath = path;
      previewUrl = data;
      return data;
    }
  } catch {
    // Fall through to the asset URL attempt below.
  }
  try {
    const url = convertFileSrc(path);
    previewPath = path;
    previewUrl = url;
    return url;
  } catch {
    return null;
  }
}

export function mountPreviewTimingCard(container: HTMLElement): void {
  let updating = false;
  let boundMacroName = "";
  let previewRequest = 0;
  let previewForPath = "";

  const previewBox = el("div", { class: "preview-box empty", text: "No image saved" });
  const previewImg = el("img", { class: "hidden" });
  previewImg.alt = "Template preview";
  previewBox.appendChild(previewImg);
  const previewName = el("div", { class: "preview-filename", text: "" });
  const previewSize = el("div", { class: "preview-size", text: "" });
  const previewMeta = el("div", { class: "preview-meta" }, previewName, previewSize);
  const previewRow = el("div", { class: "preview-row" }, previewBox, previewMeta);

  const regionBtn = button(
    "Save Region",
    () => {
      void pickRegionFlow("trigger");
    },
    { iconName: "camera", class: "btn-sm" },
  );
  regionBtn.title = "Drag to capture a region; the crop becomes the template image";
  const clearBtn = button(
    "Clear",
    () => {
      void clearTriggerImageFlow();
    },
    { iconName: "eraser", class: "btn-sm" },
  );
  clearBtn.title = "Remove the saved region and template image";
  const wholeScreen = checkbox(
    "Scan entire target",
    false,
    (checked) => {
      if (updating) {
        return;
      }
      const macro = currentMacro();
      if (!macro) {
        return;
      }
      macro.trigger.scan_whole_screen = checked;
      markMacroEdited(["macro", "table"]);
    },
    { title: "Ignore the saved region and scan the entire target" },
  );
  const confInput = el("input", {
    type: "number",
    class: "input input-sm conf-input",
    min: 0,
    max: 100,
    step: 1,
    ariaLabel: "Confidence (%)",
    title: "Match threshold as a percentage (higher = stricter)",
    on: {
      change: () => {
        if (updating) {
          return;
        }
        const macro = currentMacro();
        if (!macro) {
          return;
        }
        const parsed = parseNumber(confInput.value);
        if (parsed === null) {
          sync();
          return;
        }
        const pct = clamp(parsed, 0, 100);
        macro.trigger.confidence = pct / 100;
        confInput.value = String(Math.round(pct));
        markMacroEdited(["macro", "table"]);
      },
    },
  });
  const confField = el(
    "div",
    { class: "field field-inline" },
    el("span", { class: "field-label", text: "Confidence (%):" }),
    el(
      "div",
      { class: "field-control" },
      confInput,
      el("span", { class: "field-hint", text: "%" }),
    ),
  );
  const regionRow = el(
    "div",
    { class: "row-wrap region-controls" },
    regionBtn,
    clearBtn,
    wholeScreen,
    confField,
  );

  const cooldownInput = el("input", {
    type: "number",
    class: "input input-sm",
    min: 0,
    step: 0.1,
    ariaLabel: "Cooldown (s)",
    title: "Minimum time between two successful runs",
    on: {
      change: () => {
        if (updating) {
          return;
        }
        const macro = currentMacro();
        if (!macro) {
          return;
        }
        const parsed = parseNumber(cooldownInput.value);
        if (parsed === null) {
          sync();
          return;
        }
        macro.trigger.cooldown_seconds = Math.max(0, parsed);
        markMacroEdited(["macro", "table"]);
      },
    },
  });
  const loopDelayInput = el("input", {
    type: "number",
    class: "input input-sm",
    min: 0,
    step: 0.1,
    ariaLabel: "Loop delay (s)",
    title: "Pause between scan loops of the macro",
    on: {
      change: () => {
        if (updating) {
          return;
        }
        const macro = currentMacro();
        if (!macro) {
          return;
        }
        const parsed = parseNumber(loopDelayInput.value);
        if (parsed === null) {
          sync();
          return;
        }
        macro.trigger.loop_delay = Math.max(0, parsed);
        markMacroEdited(["macro", "table"]);
      },
    },
  });
  const loopCheck = checkbox(
    "Loop continuously",
    true,
    (checked) => {
      if (updating) {
        return;
      }
      const macro = currentMacro();
      if (!macro) {
        return;
      }
      macro.trigger.loop_enabled = checked;
      markMacroEdited(["macro", "table"]);
    },
    { title: "Keep re-checking the trigger instead of firing once" },
  );
  const advancedBtn = button(
    "Advanced Trigger...",
    () => {
      void openAdvancedTriggerFlow();
    },
    { iconName: "wrench", class: "btn-sm" },
  );
  advancedBtn.title = "Multiple templates, regex, fire-once, hotkey, stop conditions";

  container.classList.add("card");
  container.replaceChildren(
    cardTitle("Template Preview & Timing"),
    previewRow,
    regionRow,
    el(
      "div",
      { class: "timing-row" },
      el(
        "div",
        { class: "field" },
        el("span", { class: "field-label", text: "Cooldown (s):" }),
        el("div", { class: "field-control" }, cooldownInput),
      ),
      el(
        "div",
        { class: "field" },
        el("span", { class: "field-label", text: "Loop delay (s):" }),
        el("div", { class: "field-control" }, loopDelayInput),
      ),
      loopCheck,
    ),
    el("div", { class: "row" }, el("div", { class: "spacer" }), advancedBtn),
  );

  const showPreview = async (path: string, hasMacro: boolean) => {
    previewRequest += 1;
    const request = previewRequest;
    if (!path) {
      previewImg.classList.add("hidden");
      previewImg.removeAttribute("src");
      previewBox.classList.add("empty");
      previewBox.replaceChildren(previewImg, document.createTextNode("No image saved"));
      previewName.textContent = hasMacro ? "No image saved" : "";
      previewSize.textContent = "";
      previewForPath = "";
      return;
    }
    previewForPath = path;
    previewName.textContent = basename(path);
    previewSize.textContent = "";
    const url = await loadTemplatePreview(path);
    if (request !== previewRequest) {
      return;
    }
    if (!url) {
      previewImg.classList.add("hidden");
      previewBox.classList.add("empty");
      previewBox.replaceChildren(previewImg, document.createTextNode("Preview unavailable"));
      previewSize.textContent = "";
      return;
    }
    previewImg.onload = () => {
      if (request !== previewRequest) {
        return;
      }
      previewBox.classList.remove("empty");
      previewBox.replaceChildren(previewImg);
      previewImg.classList.remove("hidden");
      previewSize.textContent = `${previewImg.naturalWidth}x${previewImg.naturalHeight}px`;
    };
    previewImg.onerror = () => {
      if (request !== previewRequest) {
        return;
      }
      previewImg.classList.add("hidden");
      previewBox.classList.add("empty");
      previewBox.replaceChildren(previewImg, document.createTextNode("Preview unavailable"));
      previewSize.textContent = "";
    };
    previewImg.src = url;
  };

  const sync = () => {
    const macro = currentMacro();
    updating = true;
    try {
      if (!macro) {
        boundMacroName = "";
        regionBtn.disabled = true;
        clearBtn.disabled = true;
        regionRow.classList.add("hidden");
        wholeScreen.classList.add("hidden");
        confField.classList.add("hidden");
        cooldownInput.disabled = true;
        loopDelayInput.disabled = true;
        advancedBtn.disabled = true;
        void showPreview("", false);
        return;
      }
      cooldownInput.disabled = false;
      loopDelayInput.disabled = false;
      advancedBtn.disabled = false;
      if (document.activeElement !== cooldownInput) {
        cooldownInput.value = String(macro.trigger.cooldown_seconds);
      }
      if (document.activeElement !== loopDelayInput) {
        loopDelayInput.value = String(macro.trigger.loop_delay);
      }
      const box = loopCheck.querySelector<HTMLInputElement>("input");
      if (box && document.activeElement !== box) {
        box.checked = macro.trigger.loop_enabled;
      }
      const path = macro.trigger.template_path || "";
      const mode = macro.trigger.mode;
      const imageMode = mode === "image" || mode === "image_absent";
      const textMode = mode === "text" || mode === "text_absent";
      previewRow.classList.toggle("hidden", !imageMode);
      regionRow.classList.toggle("hidden", !(imageMode || textMode));
      regionBtn.classList.toggle("hidden", !(imageMode || textMode));
      regionBtn.disabled = !(imageMode || textMode);
      const regionLabel = regionBtn.querySelector(".btn-label");
      if (regionLabel) {
        regionLabel.textContent = imageMode ? "Save Region" : "Scan Region";
      }
      clearBtn.classList.toggle("hidden", !(imageMode || textMode));
      clearBtn.disabled = !(imageMode || textMode);
      wholeScreen.classList.toggle("hidden", !imageMode);
      confField.classList.toggle("hidden", !imageMode);
      const wholeBox = wholeScreen.querySelector<HTMLInputElement>("input");
      if (wholeBox && document.activeElement !== wholeBox) {
        wholeBox.checked = macro.trigger.scan_whole_screen;
      }
      if (document.activeElement !== confInput) {
        confInput.value = String(Math.round(macro.trigger.confidence * 100));
      }
      if (path !== previewForPath || boundMacroName !== macro.name) {
        void showPreview(path, true);
      }
      boundMacroName = macro.name;
    } finally {
      updating = false;
    }
  };

  sync();
  subscribe(["macro", "table", "target", "settings", "theme"], sync);
}
