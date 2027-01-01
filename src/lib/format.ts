// Formatting and small utility helpers.

export function basename(path: string): string {
  if (!path) {
    return "";
  }
  const parts = path.split(/[\\/]/);
  return parts[parts.length - 1] || path;
}

export function shortName(path: string, maxLen = 22): string {
  if (!path) {
    return "None";
  }
  const name = basename(path);
  if (name.length <= maxLen) {
    return name;
  }
  return `${name.slice(0, maxLen - 3)}...`;
}

export function truncate(text: string, maxLen: number): string {
  if (text.length <= maxLen) {
    return text;
  }
  return `${text.slice(0, maxLen)}...`;
}

export function fmtLast(ts: number | null | undefined): string {
  if (!ts) {
    return "-";
  }
  const delta = Math.max(0, Date.now() / 1000 - ts);
  if (delta < 60) {
    return `${Math.floor(delta)}s`;
  }
  if (delta < 3600) {
    return `${Math.floor(delta / 60)}m`;
  }
  if (delta < 86400) {
    return `${Math.floor(delta / 3600)}h`;
  }
  return `${Math.floor(delta / 86400)}d`;
}

export function clamp(value: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, value));
}

export function parseNumber(text: string): number | null {
  const trimmed = text.trim();
  if (trimmed === "") {
    return null;
  }
  const value = Number(trimmed);
  return Number.isFinite(value) ? value : null;
}

export function isMonitorTarget(target: string): boolean {
  const value = target.trim();
  if (value === "Full Monitor" || value === "Default Monitor" || value === "Monitor 1") {
    return true;
  }
  return /^Monitor \d+$/.test(value);
}

export function formatCooldown(seconds: number): string {
  return `${Math.max(0, seconds).toFixed(1)}s`;
}

export function formatProgress(progress: number | null | undefined): string {
  if (progress === null || progress === undefined || !Number.isFinite(progress)) {
    return "";
  }
  const percent = progress <= 1 ? progress * 100 : progress;
  return `${Math.round(clamp(percent, 0, 100))}%`;
}

export function formatBytesOrNumber(value: number): string {
  return Number.isInteger(value) ? String(value) : value.toFixed(2);
}
