// Import (Base64 paste) and Export (copy / save to file) dialogs.

import { button, el } from "../../lib/dom";
import { copyTextToClipboard, saveTextToFile } from "../../appOps";
import { toast } from "../toast";
import { openModal } from "./modal";

export function openImportDialog(): Promise<string | null> {
  return new Promise((resolve) => {
    let result: string | null = null;
    const errorNode = el("div", { class: "modal-error hidden" });
    const textArea = el("textarea", {
      class: "textarea dialog-textarea",
      rows: 12,
      placeholder: "Paste the exported string here",
      ariaLabel: "Base64 import string",
    });
    const submit = () => {
      const value = textArea.value.trim();
      if (!value) {
        errorNode.textContent = "Paste a Base64 import string first.";
        errorNode.classList.remove("hidden");
        textArea.focus();
        return;
      }
      result = value;
      handle.close();
    };
    const handle = openModal({
      title: "Import Profile / Macro",
      size: "lg",
      body: [
        el("div", {
          class: "modal-message",
          text: "Paste an exported Base64 string (profile or single macro):",
        }),
        textArea,
        errorNode,
      ],
      footer: null,
      initialFocus: textArea,
      onClose: () => resolve(result),
    });
    textArea.addEventListener("keydown", (event) => {
      if (event.key === "Enter" && (event.ctrlKey || event.metaKey)) {
        event.preventDefault();
        submit();
      }
    });
    handle.setFooter([
      button("Cancel", () => handle.close(), { variant: "ghost", iconName: "x" }),
      button("Import", submit, { variant: "primary", iconName: "download" }),
    ]);
  });
}

export function openExportDialog(title: string, encoded: string, name: string): void {
  const textArea = el("textarea", {
    class: "textarea dialog-textarea",
    rows: 16,
    readOnly: true,
    value: encoded,
    ariaLabel: "Export string",
  });
  textArea.value = encoded;
  const statusNode = el("div", { class: "field-hint", text: "" });
  const handle = openModal({
    title,
    size: "xl",
    body: [
      el("div", {
        class: "modal-message",
        text: "Copy this string, or save it to a .txt file. It contains all used images.",
      }),
      textArea,
      statusNode,
    ],
    footer: null,
  });
  handle.setFooter([
    button(
      "Copy to Clipboard",
      () => {
        void copyTextToClipboard(encoded).then((ok) => {
          if (ok) {
            statusNode.textContent = "Copied to clipboard.";
            toast("Copied to clipboard.", "success");
          }
        });
      },
      { iconName: "copy" },
    ),
    button(
      "Save to File...",
      () => {
        void saveTextToFile(name || "mimic-export", encoded).then((ok) => {
          if (ok) {
            statusNode.textContent = "Saved to file.";
            toast("Export saved.", "success");
          }
        });
      },
      { iconName: "download" },
    ),
    el("div", { class: "spacer" }),
    button("Close", () => handle.close(), { variant: "ghost", iconName: "x" }),
  ]);
}
