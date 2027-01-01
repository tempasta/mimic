// Applies ThemeDefinition tokens to a document root. No colors are defined here.

import type { ThemeDefinition } from "./types";
import { DEFAULT_THEME_TOKENS } from "./types";

const TOKEN_KEYS = Object.keys(DEFAULT_THEME_TOKENS);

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

export function applyTheme(theme: ThemeDefinition | null | undefined): void {
  applyThemeTokens(document.documentElement, theme);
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
