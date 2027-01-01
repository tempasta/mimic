// Small DOM construction helpers. All text is assigned through textContent or
// createTextNode, so user and backend strings are never parsed as HTML.

import { icon } from "../icons";

export type Child = Node | string | number | null | undefined | false | Child[];

export interface ElementOptions {
  class?: string;
  text?: string;
  title?: string;
  type?: string;
  value?: string;
  placeholder?: string;
  name?: string;
  id?: string;
  for?: string;
  role?: string;
  ariaLabel?: string;
  ariaPressed?: boolean;
  ariaExpanded?: boolean;
  ariaSelected?: boolean;
  disabled?: boolean;
  checked?: boolean;
  selected?: boolean;
  readOnly?: boolean;
  required?: boolean;
  hidden?: boolean;
  min?: number | string;
  max?: number | string;
  step?: number | string;
  rows?: number;
  cols?: number;
  tabIndex?: number;
  data?: Record<string, string>;
  attrs?: Record<string, string | number | boolean | null | undefined>;
  on?: Record<string, (event: Event) => void>;
  style?: Partial<Record<string, string>>;
}

export function appendChildren(parent: Node, children: Child[]): void {
  for (const child of children) {
    if (child === null || child === undefined || child === false) {
      continue;
    }
    if (Array.isArray(child)) {
      appendChildren(parent, child);
      continue;
    }
    if (typeof child === "string" || typeof child === "number") {
      parent.appendChild(document.createTextNode(String(child)));
      continue;
    }
    parent.appendChild(child);
  }
}

export function el<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  options: ElementOptions = {},
  ...children: Child[]
): HTMLElementTagNameMap[K] {
  const node = document.createElement(tag);
  if (options.class) {
    node.className = options.class;
  }
  if (options.text !== undefined) {
    node.textContent = options.text;
  }
  if (options.title !== undefined) {
    node.title = options.title;
  }
  if (options.id) {
    node.id = options.id;
  }
  if (options.role) {
    node.setAttribute("role", options.role);
  }
  if (options.ariaLabel) {
    node.setAttribute("aria-label", options.ariaLabel);
  }
  if (options.ariaPressed !== undefined) {
    node.setAttribute("aria-pressed", String(options.ariaPressed));
  }
  if (options.ariaExpanded !== undefined) {
    node.setAttribute("aria-expanded", String(options.ariaExpanded));
  }
  if (options.ariaSelected !== undefined) {
    node.setAttribute("aria-selected", String(options.ariaSelected));
  }
  if (options.tabIndex !== undefined) {
    node.tabIndex = options.tabIndex;
  }
  if (options.hidden !== undefined) {
    node.hidden = options.hidden;
  }

  if (options.data) {
    for (const [key, value] of Object.entries(options.data)) {
      node.dataset[key] = value;
    }
  }
  if (options.attrs) {
    for (const [key, value] of Object.entries(options.attrs)) {
      if (value === null || value === undefined || value === false) {
        continue;
      }
      node.setAttribute(key, value === true ? "" : String(value));
    }
  }
  if (options.style) {
    for (const [key, value] of Object.entries(options.style)) {
      if (value !== undefined) {
        node.style.setProperty(key, value);
      }
    }
  }

  applyFormOptions(node, options);

  if (options.on) {
    for (const [eventName, handler] of Object.entries(options.on)) {
      node.addEventListener(eventName, handler);
    }
  }
  appendChildren(node, children);
  return node;
}

function applyFormOptions(node: HTMLElement, options: ElementOptions): void {
  if (node instanceof HTMLButtonElement && options.type !== undefined) {
    node.type = options.type as "button" | "reset" | "submit";
  }
  if (node instanceof HTMLInputElement) {
    if (options.type !== undefined) {
      node.type = options.type as "button" | "reset" | "submit";
    }
    if (options.name !== undefined) {
      node.name = options.name;
    }
    if (options.value !== undefined) {
      node.value = options.value;
    }
    if (options.placeholder !== undefined) {
      node.placeholder = options.placeholder;
    }
    if (options.disabled !== undefined) {
      node.disabled = options.disabled;
    }
    if (options.readOnly !== undefined) {
      node.readOnly = options.readOnly;
    }
    if (options.required !== undefined) {
      node.required = options.required;
    }
    if (options.min !== undefined) {
      node.setAttribute("min", String(options.min));
    }
    if (options.max !== undefined) {
      node.setAttribute("max", String(options.max));
    }
    if (options.step !== undefined) {
      node.setAttribute("step", String(options.step));
    }
    if (options.checked !== undefined) {
      node.checked = options.checked;
    }
  }
  if (node instanceof HTMLSelectElement) {
    if (options.name !== undefined) {
      node.name = options.name;
    }
    if (options.disabled !== undefined) {
      node.disabled = options.disabled;
    }
    if (options.required !== undefined) {
      node.required = options.required;
    }
  }
  if (node instanceof HTMLTextAreaElement) {
    if (options.name !== undefined) {
      node.name = options.name;
    }
    if (options.value !== undefined) {
      node.value = options.value;
    }
    if (options.placeholder !== undefined) {
      node.placeholder = options.placeholder;
    }
    if (options.disabled !== undefined) {
      node.disabled = options.disabled;
    }
    if (options.readOnly !== undefined) {
      node.readOnly = options.readOnly;
    }
    if (options.rows !== undefined) {
      node.rows = options.rows;
    }
    if (options.cols !== undefined) {
      node.cols = options.cols;
    }
  }
  if (node instanceof HTMLOptionElement) {
    if (options.value !== undefined) {
      node.value = options.value;
    }
    if (options.disabled !== undefined) {
      node.disabled = options.disabled;
    }
    if (options.selected !== undefined) {
      node.selected = options.selected;
    }
  }
  if (node instanceof HTMLLabelElement && options.for !== undefined) {
    node.htmlFor = options.for;
  }
}

export function clear(node: Node): void {
  while (node.firstChild) {
    node.removeChild(node.firstChild);
  }
}

export function setChildren(node: Node, ...children: Child[]): void {
  clear(node);
  appendChildren(node, children);
}

export function button(
  label: string,
  onClick: (event: MouseEvent) => void,
  options: ElementOptions & { iconName?: string; iconSize?: number; variant?: string } = {},
  ...children: Child[]
): HTMLButtonElement {
  const { iconName, iconSize, variant, ...rest } = options;
  const cls = ["btn", variant ? `btn-${variant}` : "", rest.class ?? ""].filter(Boolean).join(" ");
  return el(
    "button",
    {
      ...rest,
      type: rest.type ?? "button",
      class: cls,
      on: { click: (event) => onClick(event as MouseEvent) },
    },
    iconName ? icon(iconName, iconSize ?? 14) : null,
    label ? el("span", { class: "btn-label", text: label }) : null,
    ...children,
  );
}

export function iconButton(
  iconName: string,
  label: string,
  onClick: (event: MouseEvent) => void,
  options: ElementOptions & { size?: number; variant?: string } = {},
): HTMLButtonElement {
  const { size, variant, ...rest } = options;
  const cls = ["icon-btn", variant ? `icon-btn-${variant}` : "", rest.class ?? ""]
    .filter(Boolean)
    .join(" ");
  return el(
    "button",
    {
      ...rest,
      type: rest.type ?? "button",
      class: cls,
      title: rest.title ?? label,
      ariaLabel: rest.ariaLabel ?? label,
      on: { click: (event) => onClick(event as MouseEvent) },
    },
    icon(iconName, size ?? 14),
  );
}

export function selectControl(
  items: Array<{ value: string; label: string; disabled?: boolean }>,
  value: string,
  onChange: (value: string) => void,
  extra: ElementOptions = {},
): HTMLSelectElement {
  const node = el("select", {
    ...extra,
    class: ["select", extra.class ?? ""].filter(Boolean).join(" "),
    on: {
      ...(extra.on ?? {}),
      change: (event) => onChange((event.target as HTMLSelectElement).value),
    },
  });
  const hasValue = items.some((item) => item.value === value);
  const allItems =
    value && !hasValue
      ? [{ value, label: value, disabled: false }, ...items]
      : items;
  for (const item of allItems) {
    const option = el("option", {
      value: item.value,
      text: item.label,
      selected: item.value === value,
      disabled: item.disabled,
    });
    node.appendChild(option);
  }
  node.value = value;
  return node;
}

export function wrapSelect(select: HTMLSelectElement): HTMLSpanElement {
  return el("span", { class: "select-wrap" }, select);
}

export function textInput(
  value: string,
  onInput: (value: string) => void,
  options: ElementOptions & { onCommit?: (value: string) => void } = {},
): HTMLInputElement {
  const { onCommit, ...rest } = options;
  const input = el("input", {
    ...rest,
    type: rest.type ?? "text",
    class: ["input", rest.class ?? ""].filter(Boolean).join(" "),
    value,
    on: {
      ...(rest.on ?? {}),
      input: (event) => onInput((event.target as HTMLInputElement).value),
    },
  });
  if (onCommit) {
    input.addEventListener("change", () => onCommit(input.value));
    input.addEventListener("keydown", (event) => {
      if (event.key === "Enter") {
        input.blur();
      }
    });
  }
  return input;
}

export function checkbox(
  label: string,
  checked: boolean,
  onChange: (checked: boolean) => void,
  options: ElementOptions = {},
): HTMLLabelElement {
  const input = el("input", {
    type: "checkbox",
    checked,
    disabled: options.disabled,
    class: "checkbox-input",
    on: { change: (event) => onChange((event.target as HTMLInputElement).checked) },
  });
  return el(
    "label",
    { class: ["checkbox", options.class ?? ""].filter(Boolean).join(" "), title: options.title },
    input,
    el("span", { class: "checkbox-label", text: label }),
  );
}

export function field(
  label: string,
  control: Node,
  options: { class?: string; labelFor?: string; hint?: string } = {},
): HTMLDivElement {
  const labelNode = options.labelFor
    ? el("label", { class: "field-label", for: options.labelFor, text: label })
    : el("span", { class: "field-label", text: label });
  return el(
    "div",
    { class: ["field", options.class ?? ""].filter(Boolean).join(" ") },
    labelNode,
    el(
      "div",
      { class: "field-control" },
      control,
      options.hint ? el("span", { class: "field-hint", text: options.hint }) : null,
    ),
  );
}

export function cardTitle(text: string, right?: Child): HTMLDivElement {
  return el(
    "div",
    { class: "card-title" },
    el("span", { class: "card-title-text", text }),
    right ? el("div", { class: "card-title-right" }, right) : null,
  );
}

export function divider(): HTMLDivElement {
  return el("div", { class: "divider", role: "separator" });
}

export function badge(text: string, variant: string, title?: string): HTMLSpanElement {
  return el("span", { class: `badge badge-${variant}`, text, title });
}
