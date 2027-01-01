// Applies ThemeDefinition tokens to a document root and manages the UI and
// editor font stacks. Theme colors come from the Rust backend; only the
// Catppuccin accent palette data is defined here.

import { state } from "./state";
import type { AppSettings, ThemeDefinition } from "./types";
import { DEFAULT_THEME_TOKENS } from "./types";

const TOKEN_KEYS = Object.keys(DEFAULT_THEME_TOKENS);

export const DEFAULT_UI_FONT = "Segoe UI";
export const DEFAULT_EDITOR_FONT = "Consolas";
export const DEFAULT_CATPPUCCIN_ACCENT = "blue";

export const UI_FONT_PRESETS: string[] = [
  "Segoe UI",
  "system-ui",
  "Arial",
  "Tahoma",
  "Verdana",
  "Calibri",
  "Inter",
  "Roboto",
];

export const EDITOR_FONT_PRESETS: string[] = [
  "Consolas",
  "Cascadia Mono",
  "Cascadia Code",
  "Courier New",
  "Lucida Console",
  "JetBrains Mono",
  "Fira Code",
  "monospace",
];

export interface CatppuccinAccent {
  key: string;
  label: string;
  colors: {
    mocha: string;
    macchiato: string;
    frappe: string;
    latte: string;
  };
}

export const CATPPUCCIN_ACCENTS: CatppuccinAccent[] = [
  { key: "rosewater", label: "Rosewater", colors: { mocha: "#f5e0dc", macchiato: "#f4dbd6", frappe: "#f2d5cf", latte: "#dc8a78" } },
  { key: "flamingo", label: "Flamingo", colors: { mocha: "#f2cdcd", macchiato: "#f0c6c6", frappe: "#eebebe", latte: "#dd7878" } },
  { key: "pink", label: "Pink", colors: { mocha: "#f5c2e7", macchiato: "#f5bde6", frappe: "#f4b8e4", latte: "#ea76cb" } },
  { key: "mauve", label: "Mauve", colors: { mocha: "#cba6f7", macchiato: "#c6a0f6", frappe: "#ca9ee6", latte: "#8839ef" } },
  { key: "red", label: "Red", colors: { mocha: "#f38ba8", macchiato: "#ed8796", frappe: "#e78284", latte: "#d20f39" } },
  { key: "maroon", label: "Maroon", colors: { mocha: "#eba0ac", macchiato: "#ee99a0", frappe: "#ea999c", latte: "#e64553" } },
  { key: "peach", label: "Peach", colors: { mocha: "#fab387", macchiato: "#f5a97f", frappe: "#ef9f76", latte: "#fe640b" } },
  { key: "yellow", label: "Yellow", colors: { mocha: "#f9e2af", macchiato: "#eed49f", frappe: "#e5c890", latte: "#df8e1d" } },
  { key: "green", label: "Green", colors: { mocha: "#a6e3a1", macchiato: "#a6da95", frappe: "#a6d189", latte: "#40a02b" } },
  { key: "teal", label: "Teal", colors: { mocha: "#94e2d5", macchiato: "#8bd5ca", frappe: "#81c8be", latte: "#179299" } },
  { key: "sky", label: "Sky", colors: { mocha: "#89dceb", macchiato: "#91d7e3", frappe: "#99d1db", latte: "#04a5e5" } },
  { key: "sapphire", label: "Sapphire", colors: { mocha: "#74c7ec", macchiato: "#7dc4e4", frappe: "#85c1dc", latte: "#209fb5" } },
  { key: "blue", label: "Blue", colors: { mocha: "#89b4fa", macchiato: "#8aadf4", frappe: "#8caaee", latte: "#1e66f5" } },
  { key: "lavender", label: "Lavender", colors: { mocha: "#b4befe", macchiato: "#b7bdf8", frappe: "#babbf1", latte: "#7287fd" } },
];

type CatppuccinVariant = keyof CatppuccinAccent["colors"];

const CATPPUCCIN_VARIANT_BY_THEME: Record<string, CatppuccinVariant> = {
  "Catppuccin Mocha": "mocha",
  "Catppuccin Macchiato": "macchiato",
  "Catppuccin Frappe": "frappe",
  "Catppuccin Latte": "latte",
};

const GENERIC_FONT_FAMILIES = new Set([
  "serif",
  "sans-serif",
  "monospace",
  "cursive",
  "fantasy",
  "system-ui",
  "ui-serif",
  "ui-sans-serif",
  "ui-monospace",
  "ui-rounded",
  "emoji",
  "math",
  "fangsong",
]);

function parseHex(color: string): [number, number, number] | null {
  const value = color.trim();
  const match = /^#([0-9a-fA-F]{6})$/.exec(value);
  if (match) {
    const hex = match[1];
    return [
      parseInt(hex.slice(0, 2), 16),
      parseInt(hex.slice(2, 4), 16),
      parseInt(hex.slice(4, 6), 16),
    ];
  }
  const short = /^#([0-9a-fA-F]{3})$/.exec(value);
  if (short) {
    const hex = short[1];
    return [
      parseInt(hex[0] + hex[0], 16),
      parseInt(hex[1] + hex[1], 16),
      parseInt(hex[2] + hex[2], 16),
    ];
  }
  return null;
}

function isLightColor(color: string | undefined): boolean {
  if (!color) {
    return false;
  }
  const rgb = parseHex(color);
  if (!rgb) {
    return false;
  }
  const luminance = (0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2]) / 255;
  return luminance > 0.55;
}

function blendHex(colorA: string, colorB: string, t: number): string {
  const a = parseHex(colorA);
  const b = parseHex(colorB);
  if (!a || !b) {
    return colorA;
  }
  const mix = (index: number) => Math.round(a[index] + (b[index] - a[index]) * t);
  const hex = (value: number) => Math.max(0, Math.min(255, value)).toString(16).padStart(2, "0");
  return `#${hex(mix(0))}${hex(mix(1))}${hex(mix(2))}`;
}

export function isCatppuccinTheme(themeName: string): boolean {
  return Object.prototype.hasOwnProperty.call(CATPPUCCIN_VARIANT_BY_THEME, themeName);
}

export function normalizeCatppuccinAccent(value: string | undefined): string {
  const key = (value ?? "").trim().toLowerCase();
  return CATPPUCCIN_ACCENTS.some((accent) => accent.key === key)
    ? key
    : DEFAULT_CATPPUCCIN_ACCENT;
}

// Returns a copy of a Catppuccin theme with accent tokens derived from the
// chosen accent color. Non-Catppuccin themes and the default Blue accent keep
// the backend palette unchanged.
export function withCatppuccinAccent(
  theme: ThemeDefinition | null | undefined,
  accentKey: string | undefined,
): ThemeDefinition | null | undefined {
  if (!theme) {
    return theme;
  }
  const variant = CATPPUCCIN_VARIANT_BY_THEME[theme.name];
  const key = normalizeCatppuccinAccent(accentKey);
  if (!variant || key === DEFAULT_CATPPUCCIN_ACCENT) {
    return theme;
  }
  const accent = CATPPUCCIN_ACCENTS.find((item) => item.key === key);
  if (!accent) {
    return theme;
  }
  const color = accent.colors[variant];
  const tokens = { ...theme.tokens };
  const bg = tokens["--bg-base"] ?? DEFAULT_THEME_TOKENS["--bg-base"];
  const text = tokens["--text-primary"] ?? DEFAULT_THEME_TOKENS["--text-primary"];
  const light = isLightColor(bg);
  tokens["--accent-primary"] = color;
  tokens["--accent-hover"] = blendHex(color, light ? "#000000" : "#ffffff", 0.15);
  tokens["--accent-active"] = blendHex(color, "#000000", 0.2);
  tokens["--accent-soft"] = blendHex(color, text, 0.35);
  tokens["--selection-bg"] = blendHex(color, bg, 0.45);
  tokens["--status-armed-bg"] = blendHex(color, bg, 0.82);
  tokens["--status-armed-fg"] = blendHex(color, text, 0.35);
  return { ...theme, tokens };
}

function cssFontStack(raw: string | undefined, fallback: string, generic: string): string {
  const cleaned = (raw ?? "").replace(/[\r\n;{}]/g, "").trim().slice(0, 160);
  const parts = (cleaned || fallback)
    .split(",")
    .map((part) => part.trim().replace(/^["']|["']$/g, ""))
    .filter(Boolean)
    .slice(0, 6);
  if (parts.length === 0) {
    parts.push(fallback);
  }
  const tokens = parts.map((part) => {
    const lower = part.toLowerCase();
    if (GENERIC_FONT_FAMILIES.has(lower)) {
      return lower;
    }
    const escaped = part.replace(/\\/g, "\\\\").replace(/"/g, '\\"');
    return `"${escaped}"`;
  });
  const last = parts[parts.length - 1].toLowerCase();
  if (!GENERIC_FONT_FAMILIES.has(last)) {
    tokens.push(generic);
  }
  return tokens.join(", ");
}

export function applyFonts(settings: Partial<Pick<AppSettings, "ui_font" | "editor_font">> | null | undefined): void {
  const root = document.documentElement;
  root.style.setProperty("--ui-font", cssFontStack(settings?.ui_font, DEFAULT_UI_FONT, "sans-serif"));
  root.style.setProperty(
    "--editor-font",
    cssFontStack(settings?.editor_font, DEFAULT_EDITOR_FONT, "monospace"),
  );
}

export function applyThemeTokens(root: HTMLElement, theme: ThemeDefinition | null | undefined): void {
  const tokens = theme?.tokens ?? {};
  for (const key of TOKEN_KEYS) {
    const value = tokens[key];
    if (typeof value === "string" && value.trim() !== "") {
      root.style.setProperty(key, value);
    } else {
      root.style.setProperty(key, DEFAULT_THEME_TOKENS[key]);
    }
  }
  // Unknown extra tokens from the backend are applied too.
  for (const [key, value] of Object.entries(tokens)) {
    if (key.startsWith("--") && !TOKEN_KEYS.includes(key) && typeof value === "string") {
      root.style.setProperty(key, value);
    }
  }
  const bg = tokens["--bg-base"] ?? DEFAULT_THEME_TOKENS["--bg-base"];
  const scheme = isLightColor(bg) ? "light" : "dark";
  root.style.colorScheme = scheme;
}

export function applyTheme(
  theme: ThemeDefinition | null | undefined,
  accentKey?: string,
): void {
  const accent = accentKey ?? state.settings?.catppuccin_accent;
  const resolved = withCatppuccinAccent(theme, accent);
  applyThemeTokens(document.documentElement, resolved);
  applyFonts(state.settings);
}

export function cssVar(name: string, fallback = ""): string {
  const normalized = name.startsWith("--") ? name : `--${name}`;
  const value = getComputedStyle(document.documentElement).getPropertyValue(normalized).trim();
  if (value) {
    return value;
  }
  return fallback;
}

// Resolves a backend color token (CSS variable name or literal value) to a
// concrete color string usable by canvas drawing.
export function resolveColorToken(token: string): string {
  const trimmed = token.trim();
  if (!trimmed) {
    return cssVar("--text-muted");
  }
  if (trimmed.startsWith("var(")) {
    const inner = trimmed.slice(4, -1).trim();
    return cssVar(inner);
  }
  if (trimmed.startsWith("--")) {
    return cssVar(trimmed);
  }
  if (trimmed.startsWith("#") || trimmed.startsWith("rgb")) {
    return trimmed;
  }
  return cssVar(`--${trimmed}`) || trimmed;
}
