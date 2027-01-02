// Central application store. UI modules mutate state through helpers here and
// subscribe to topic strings to re-render the parts they own.

import type {
  Action,
  AppSettings,
  LabeledKey,
  LogEntry,
  LogLevel,
  Macro,
  Profile,
  RunnerSnapshot,
  StateFile,
  StatsFile,
  TargetOption,
  TargetStatus,
  ThemeDefinition,
  UpdaterState,
  VisualizerFrame,
  WorkerStatus,
} from "./types";
import { DEFAULT_THEME, DEFAULT_THEME_NAME } from "./types";

export type ConsoleLevelFilter = "all" | LogLevel;

export interface AppState {
  stateFile: StateFile;
  selectedMacroName: string | null;
  settings: AppSettings;
  themes: ThemeDefinition[];
  activeTheme: ThemeDefinition;
  logs: LogEntry[];
  stats: StatsFile;
  dirty: boolean;
  recoveryAvailable: boolean;
  appVersion: string;
  triggerModes: LabeledKey[];
  inputMethods: LabeledKey[];
  updater: UpdaterState;
  runner: RunnerSnapshot;
  visualizerEnabled: boolean;
  visualizerFrames: VisualizerFrame[];
  targetStatus: TargetStatus | null;
  targetOptions: TargetOption[];
  selectedActionIndex: number | null;
  consoleOpen: boolean;
  consoleLevel: ConsoleLevelFilter;
  consoleQuery: string;
  clipboardAction: Action | null;
  modalCount: number;
  maximized: boolean;
  scanVisualizerSupported: boolean;
}

export function defaultSettings(): AppSettings {
  return {
    geometry: "1040x720",
    pause_hotkey: "f9",
    autosave_seconds: 20,
    grayscale_matching: true,
    multi_scale_matching: true,
    capture_interval: 0.12,
    default_confidence: 0.85,
    default_input_method: "sendmessage_activate",
    default_cooldown: 2,
    default_loop_delay: 0.5,
    confirm_delete: true,
    max_log_entries: 3000,
    theme: DEFAULT_THEME_NAME,
    ui_font: "Segoe UI",
    editor_font: "Consolas",
    catppuccin_accent: "blue",
  };
}

export function emptyStateFile(): StateFile {
  return {
    version: 1,
    active_profile: "Default",
    profiles: [{ name: "Default", macros: [] }],
  };
}

export function defaultUpdater(): UpdaterState {
  return {
    phase: "idle",
    status: "",
    current_label: "",
    latest_label: null,
    progress: null,
    can_update: false,
    restart_required: false,
    error: null,
  };
}

export const state: AppState = {
  stateFile: emptyStateFile(),
  selectedMacroName: null,
  settings: defaultSettings(),
  themes: [DEFAULT_THEME],
  activeTheme: DEFAULT_THEME,
  logs: [],
  stats: {},
  dirty: false,
  recoveryAvailable: false,
  appVersion: "",
  triggerModes: [],
  inputMethods: [],
  updater: defaultUpdater(),
  runner: { paused: false, workers: [] },
  visualizerEnabled: false,
  visualizerFrames: [],
  targetStatus: null,
  targetOptions: [],
  selectedActionIndex: null,
  consoleOpen: true,
  consoleLevel: "all",
  consoleQuery: "",
  clipboardAction: null,
  modalCount: 0,
  maximized: false,
  scanVisualizerSupported: true,
};

// ------------------------------------------------------------------ events

type Listener = () => void;

const subscribers = new Map<string, Set<Listener>>();

export function subscribe(topics: string | string[], listener: Listener): () => void {
  const names = Array.isArray(topics) ? topics : [topics];
  for (const topic of names) {
    let set = subscribers.get(topic);
    if (!set) {
      set = new Set();
      subscribers.set(topic, set);
    }
    set.add(listener);
  }
  return () => {
    for (const topic of names) {
      subscribers.get(topic)?.delete(listener);
    }
  };
}

export function emit(...topics: string[]): void {
  const called = new Set<Listener>();
  for (const topic of topics) {
    const direct = subscribers.get(topic);
    if (direct) {
      for (const listener of Array.from(direct)) {
        if (!called.has(listener)) {
          called.add(listener);
          listener();
        }
      }
    }
  }
  const wildcard = subscribers.get("*");
  if (wildcard) {
    for (const listener of Array.from(wildcard)) {
      if (!called.has(listener)) {
        called.add(listener);
        listener();
      }
    }
  }
}

// ----------------------------------------------------------------- lookups

export function activeProfileName(): string {
  return state.stateFile.active_profile || state.stateFile.profiles[0]?.name || "";
}

export function activeProfile(): Profile | null {
  const name = activeProfileName();
  const found = state.stateFile.profiles.find((profile) => profile.name === name);
  if (found) {
    return found;
  }
  return state.stateFile.profiles[0] ?? null;
}

export function profileByName(name: string): Profile | null {
  return state.stateFile.profiles.find((profile) => profile.name === name) ?? null;
}

export function currentMacro(): Macro | null {
  const profile = activeProfile();
  if (!profile) {
    return null;
  }
  if (state.selectedMacroName) {
    const found = profile.macros.find((macro) => macro.name === state.selectedMacroName);
    if (found) {
      return found;
    }
  }
  return null;
}

export function macroByName(profileName: string, macroName: string): Macro | null {
  const profile = profileByName(profileName);
  if (!profile) {
    return null;
  }
  return profile.macros.find((macro) => macro.name === macroName) ?? null;
}

export function workerFor(profileName: string, macroName: string): WorkerStatus | null {
  return (
    state.runner.workers.find(
      (worker) => worker.profile_name === profileName && worker.macro_name === macroName,
    ) ?? null
  );
}

export function selectedAction(): Action | null {
  const macro = currentMacro();
  if (!macro || state.selectedActionIndex === null) {
    return null;
  }
  return macro.actions[state.selectedActionIndex] ?? null;
}

// ---------------------------------------------------------------- mutators

export function ensureValidSelection(): void {
  const profile = activeProfile();
  if (!profile) {
    state.selectedMacroName = null;
    state.selectedActionIndex = null;
    return;
  }
  if (
    state.selectedMacroName &&
    profile.macros.some((macro) => macro.name === state.selectedMacroName)
  ) {
    return;
  }
  state.selectedMacroName = profile.macros[0]?.name ?? null;
  state.selectedActionIndex = null;
}

export function setStateFile(stateFile: StateFile, options: { keepSelection?: boolean } = {}): void {
  state.stateFile = stateFile;
  if (!options.keepSelection) {
    ensureValidSelection();
  } else {
    ensureValidSelection();
  }
  const macro = currentMacro();
  if (
    state.selectedActionIndex !== null &&
    macro &&
    state.selectedActionIndex >= macro.actions.length
  ) {
    state.selectedActionIndex = null;
  }
}

export function selectMacro(macroName: string | null): void {
  state.selectedMacroName = macroName;
  state.selectedActionIndex = null;
  emit("macro", "actions", "target");
}

export function replaceMacro(updated: Macro, oldName?: string): void {
  const profile = activeProfile();
  if (!profile) {
    return;
  }
  const key = oldName ?? updated.name;
  const index = profile.macros.findIndex((macro) => macro.name === key);
  if (index >= 0) {
    profile.macros[index] = updated;
  }
  if (oldName && oldName !== updated.name && state.selectedMacroName === oldName) {
    state.selectedMacroName = updated.name;
  }
}

export function setDirty(dirty: boolean): void {
  if (state.dirty !== dirty) {
    state.dirty = dirty;
    emit("titlebar", "sidebar");
  }
}

export function setActiveTheme(theme: ThemeDefinition): void {
  state.activeTheme = theme;
  emit("theme");
}

export function setSettings(settings: AppSettings): void {
  state.settings = settings;
  emit("settings", "macro", "target");
}

export function setLogs(logs: LogEntry[]): void {
  state.logs = logs;
  emit("console");
}

export function appendLog(entry: LogEntry): void {
  state.logs = [...state.logs, entry];
  emit("console");
}

export function setRunnerSnapshot(snapshot: RunnerSnapshot): void {
  if (JSON.stringify(snapshot) === JSON.stringify(state.runner)) {
    return;
  }
  state.runner = snapshot;
  emit("runner", "table", "macro");
}

export function setTargetStatus(status: TargetStatus | null): void {
  if (JSON.stringify(status) === JSON.stringify(state.targetStatus)) {
    return;
  }
  state.targetStatus = status;
  emit("target");
}

export function setSelectedActionIndex(index: number | null): void {
  state.selectedActionIndex = index;
  emit("actions");
}

export function setClipboardAction(action: Action | null): void {
  state.clipboardAction = action;
  emit("actions");
}

export function setConsoleState(patch: Partial<Pick<AppState, "consoleOpen" | "consoleLevel" | "consoleQuery">>): void {
  Object.assign(state, patch);
  emit("console");
}

export function setModalCount(count: number): void {
  state.modalCount = Math.max(0, count);
}
