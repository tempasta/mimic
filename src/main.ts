// Application entry: builds the shell, wires backend events, polling, close
// handling and keyboard shortcuts.

import "./styles/tokens.css";
import "./styles/base.css";
import "./styles/layout.css";
import "./styles/components.css";
import "./styles/dialogs.css";

import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { el, setChildren } from "./lib/dom";
import {
  activeProfileName,
  appendLog,
  currentMacro,
  emit,
  setActiveTheme,
  setLogs,
  setRunnerSnapshot,
  setSettings,
  setStateFile,
  state,
  workerFor,
} from "./state";
import {
  applyBootstrap,
  emitAll,
  handleCloseRequested,
  redoEdit,
  refreshTargetOptions,
  refreshTargetStatus,
  requestAppClose,
  saveAll,
  undoEdit,
} from "./appOps";
import { applyTheme } from "./theme";
import { errorMessage, getRunnerSnapshot } from "./api";
import { hasOpenModal } from "./ui/dialogs/modal";
import { showMessage } from "./ui/dialogs/confirmDialog";
import { mountTitlebar } from "./ui/titlebar";
import { mountSidebar } from "./ui/sidebar";
import { mountMacroHeader } from "./ui/macroHeader";
import { mountDetectionCard } from "./ui/detectionCard";
import { mountPreviewTimingCard } from "./ui/previewTimingCard";
import { mountActionsPanel } from "./ui/actionsPanel";
import { mountConsolePanel } from "./ui/consolePanel";
import type {
  AppCloseRequestedEvent,
  AppSettings,
  AppSnapshot,
  LogEntry,
  MacroRunEvent,
  MacroStateEvent,
  RecoveryChangedEvent,
  RunnerPausedEvent,
  ThemeDefinition,
  UpdaterState,
  VisualizerFrames,
} from "./types";
import { EVENTS } from "./types";

function buildShell(root: HTMLElement): void {
  const titlebarHost = el("div", { class: "titlebar-host" });
  const sidebarHost = el("div", { class: "sidebar-host" });
  const headerHost = el("div", { class: "macro-header-host" });
  const detectionHost = el("div", { class: "detection-card-host" });
  const previewHost = el("div", { class: "preview-card-host" });
  const actionsHost = el("section", { class: "actions-panel-host" });
  const consoleHost = el("div", { class: "console-dock" });
  const grid = el(
    "div",
    { class: "config-grid" },
    detectionHost,
    previewHost,
  );
  const mainScroll = el(
    "div",
    { class: "main-scroll" },
    el("div", { class: "macro-header", role: "toolbar", ariaLabel: "Macro controls" }, headerHost),
    grid,
    actionsHost,
  );
  const mainWorkspace = el("div", { class: "main-workspace" }, mainScroll, consoleHost);
  const workspace = el("div", { class: "workspace" }, sidebarHost, mainWorkspace);
  const shell = el("div", { class: "app-shell" }, titlebarHost, workspace);
  setChildren(root, shell);

  mountTitlebar(titlebarHost);
  mountSidebar(sidebarHost);
  mountMacroHeader(headerHost);
  mountDetectionCard(detectionHost);
  mountPreviewTimingCard(previewHost);
  mountActionsPanel(actionsHost);
  mountConsolePanel(consoleHost);
}

function upsertWorker(event: MacroStateEvent): void {
  const workers = state.runner.workers;
  const index = workers.findIndex(
    (worker) =>
      worker.profile_name === event.profile_name && worker.macro_name === event.macro_name,
  );
  const next = {
    profile_name: event.profile_name,
    macro_name: event.macro_name,
    state: event.state,
    cooldown_remaining: event.cooldown_remaining,
    cooldown_until_ms: event.cooldown_until_ms,
    running_actions: event.running_actions,
    last_run: event.last_run,
  };
  if (event.state === "off" && event.cooldown_remaining <= 0) {
    if (index >= 0) {
      workers.splice(index, 1);
    }
  } else if (index >= 0) {
    workers[index] = next;
  } else {
    workers.push(next);
  }
  emit("runner", "table", "macro");
}

function handleLogEntry(entry: LogEntry): void {
  appendLog(entry);
  const limit = Math.max(1, state.settings.max_log_entries || 3000);
  if (state.logs.length > limit) {
    setLogs(state.logs.slice(state.logs.length - limit));
  }
}

function wireEvents(): void {
  void listen<LogEntry>(EVENTS.logEntry, (event) => handleLogEntry(event.payload)).catch(() => undefined);
  void listen<MacroStateEvent>(EVENTS.macroStateChanged, (event) => upsertWorker(event.payload)).catch(
    () => undefined,
  );
  void listen<MacroRunEvent>(EVENTS.macroRunRecorded, (event) => {
    const payload = event.payload;
    state.stats = {
      ...state.stats,
      [payload.profile_name]: {
        ...(state.stats[payload.profile_name] ?? {}),
        [payload.macro_name]: payload.stats,
      },
    };
    const worker = workerFor(payload.profile_name, payload.macro_name);
    if (worker) {
      worker.last_run = payload.last_run;
    }
    emit("runner", "table", "macro", "console");
  }).catch(() => undefined);
  void listen<RunnerPausedEvent>(EVENTS.runnerPaused, (event) => {
    state.runner = { ...state.runner, paused: event.payload.paused };
    emit("runner", "sidebar");
  }).catch(() => undefined);
  void listen<AppSnapshot>(EVENTS.profilesChanged, (event) => {
    setStateFile(event.payload.state);
    state.dirty = event.payload.dirty;
    emitAll();
  }).catch(() => undefined);
  void listen<AppSettings>(EVENTS.settingsChanged, (event) => setSettings(event.payload)).catch(
    () => undefined,
  );
  void listen<ThemeDefinition>(EVENTS.themeChanged, (event) => {
    applyTheme(event.payload);
    setActiveTheme(event.payload);
  }).catch(() => undefined);
  void listen<VisualizerFrames>(EVENTS.visualizerFrames, (event) => {
    state.visualizerFrames = event.payload.frames;
    if (state.visualizerEnabled !== event.payload.enabled) {
      state.visualizerEnabled = event.payload.enabled;
      emit("titlebar", "visualizer");
    }
  }).catch(() => undefined);
  void listen<AppCloseRequestedEvent>(EVENTS.appCloseRequested, () => {
    void handleCloseRequested();
  }).catch(() => undefined);
  void listen<RecoveryChangedEvent>(EVENTS.recoveryChanged, (event) => {
    state.recoveryAvailable = event.payload.available;
  }).catch(() => undefined);
  void listen<UpdaterState>(EVENTS.updaterState, (event) => {
    state.updater = event.payload;
    emit("updater");
  }).catch(() => undefined);
}

function wireWindowClose(): void {
  try {
    const win = getCurrentWindow();
    void win.onCloseRequested((event) => {
      event.preventDefault();
      void requestAppClose();
    });
    void win.onResized(() => {
      void win
        .isMaximized()
        .then((maximized) => {
          if (state.maximized !== maximized) {
            state.maximized = maximized;
            emit("titlebar");
          }
        })
        .catch(() => undefined);
    });
  } catch {
    // Running outside Tauri (plain browser preview) has no window API.
  }
}

function wireShortcuts(): void {
  window.addEventListener("keydown", (event) => {
    const mod = event.ctrlKey || event.metaKey;
    if (!mod || hasOpenModal()) {
      return;
    }
    const key = event.key.toLowerCase();
    if (key === "s") {
      event.preventDefault();
      void saveAll();
    } else if (key === "z" && !event.shiftKey) {
      event.preventDefault();
      void undoEdit();
    } else if ((key === "y" && !event.shiftKey) || (key === "z" && event.shiftKey)) {
      event.preventDefault();
      void redoEdit();
    }
  });
}

function startPolling(): void {
  window.setInterval(() => {
    if (currentMacro()) {
      void refreshTargetStatus();
    }
  }, 1000);
  window.setInterval(() => {
    void getRunnerSnapshot()
      .then((snapshot) => setRunnerSnapshot(snapshot))
      .catch(() => undefined);
  }, 250);
}

async function boot(): Promise<void> {
  const root = document.getElementById("app");
  if (!root) {
    return;
  }
  buildShell(root);
  wireEvents();
  wireWindowClose();
  wireShortcuts();
  try {
    await applyBootstrap();
    document.title = `Mimic v${state.appVersion}`;
    const label = activeProfileName();
    if (label) {
      void refreshTargetOptions();
    }
    void refreshTargetStatus();
  } catch (error) {
    await showMessage("Startup Failed", errorMessage(error), "error");
  }
  startPolling();
}

void boot();
