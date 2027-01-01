// Template Preview & Timing card: template image, size, filename, timing
// fields and the Advanced Trigger button.

import { button, cardTitle, checkbox, el } from "../lib/dom";
import { basename } from "../lib/format";
import { markMacroEdited } from "../lib/macroEdit";
import { currentMacro, subscribe } from "../state";
import { openAdvancedTriggerFlow } from "../appOps";
import { parseNumber } from "../lib/format";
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
      previewRow.classList.toggle("hidden", !imageMode);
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
