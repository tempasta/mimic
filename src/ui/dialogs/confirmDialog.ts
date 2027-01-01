// Custom confirm, prompt, message and choice dialogs.

import { button, el } from "../../lib/dom";
import { openModal } from "./modal";

export interface ConfirmOptions {
  title: string;
  message: string;
  confirmLabel?: string;
  cancelLabel?: string;
  danger?: boolean;
}

export function showConfirm(options: ConfirmOptions): Promise<boolean> {
  return new Promise((resolve) => {
    let settled = false;
    const finish = (value: boolean, handle: { close: () => void }) => {
      if (settled) {
        return;
      }
      settled = true;
      resolve(value);
      handle.close();
    };
    const handle = openModal({
      title: options.title,
      size: "sm",
      body: el("div", { class: "modal-message", text: options.message }),
      footer: null,
      onClose: () => {
        if (!settled) {
          settled = true;
          resolve(false);
        }
      },
      onEnter: () => {
        finish(true, handle);
      },
    });
    handle.setFooter(
      [
        button(
          options.cancelLabel ?? "Cancel",
          () => finish(false, handle),
          { variant: "ghost" },
        ),
        button(
          options.confirmLabel ?? "OK",
          () => finish(true, handle),
          { variant: options.danger ? "danger" : "primary" },
        ),
      ],
    );
  });
}

export interface PromptOptions {
  title: string;
  message: string;
  label?: string;
  value?: string;
  placeholder?: string;
  confirmLabel?: string;
  cancelLabel?: string;
  validate?: (value: string) => string | null;
}

export function showPrompt(options: PromptOptions): Promise<string | null> {
  return new Promise((resolve) => {
    let settled = false;
    let errorNode: HTMLDivElement | null = null;
    const input = el("input", {
      type: "text",
      class: "input",
      value: options.value ?? "",
      placeholder: options.placeholder ?? "",
      ariaLabel: options.label ?? options.title,
    });
    const submit = () => {
      const raw = input.value.trim();
      const validation = options.validate ? options.validate(raw) : raw ? null : "Please enter a value.";
      if (validation) {
        if (errorNode) {
          errorNode.textContent = validation;
          errorNode.classList.remove("hidden");
        }
        input.focus();
        return;
      }
      if (settled) {
        return;
      }
      settled = true;
      resolve(raw);
      handle.close();
    };
    errorNode = el("div", { class: "modal-error hidden" });
    const handle = openModal({
      title: options.title,
      size: "sm",
      body: [
        el("div", { class: "modal-message", text: options.message }),
        options.label ? el("label", { class: "field-label", text: options.label }) : null,
        input,
        errorNode,
      ],
      footer: null,
      initialFocus: input,
      onClose: () => {
        if (!settled) {
          settled = true;
          resolve(null);
        }
      },
      onEnter: submit,
    });
    input.addEventListener("keydown", (event) => {
      if (event.key === "Enter") {
        event.preventDefault();
        event.stopPropagation();
        submit();
      }
    });
    handle.setFooter([
      button(options.cancelLabel ?? "Cancel", () => {
        if (!settled) {
          settled = true;
          resolve(null);
        }
        handle.close();
      }, { variant: "ghost" }),
      button(options.confirmLabel ?? "OK", submit, { variant: "primary" }),
    ]);
  });
}

export function showMessage(
  title: string,
  message: string,
  kind: "info" | "error" | "warning" | "success" = "info",
): Promise<void> {
  return new Promise((resolve) => {
    const handle = openModal({
      title,
      size: "sm",
      body: el("div", {
        class: kind === "error" ? "modal-error" : kind === "warning" ? "modal-warning" : "modal-message",
        text: message,
      }),
      footer: null,
      onClose: () => resolve(),
      onEnter: () => handle.close(),
    });
    handle.setFooter(button("OK", () => handle.close(), { variant: "primary" }));
  });
}

export interface ChoiceOption<T extends string> {
  value: T;
  label: string;
  variant?: "primary" | "danger" | "ghost" | "success";
}

export function showChoice<T extends string>(
  title: string,
  message: string,
  choices: Array<ChoiceOption<T>>,
  cancelValue: T,
): Promise<T> {
  return new Promise((resolve) => {
    let settled = false;
    const finish = (value: T) => {
      if (settled) {
        return;
      }
      settled = true;
      resolve(value);
      handle.close();
    };
    const handle = openModal({
      title,
      size: "sm",
      body: el("div", { class: "modal-message", text: message }),
      footer: null,
      onClose: () => {
        if (!settled) {
          settled = true;
          resolve(cancelValue);
        }
      },
    });
    handle.setFooter(
      choices.map((choice) =>
        button(choice.label, () => finish(choice.value), { variant: choice.variant ?? "ghost" }),
      ),
    );
  });
}
