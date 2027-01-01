// High level user operations shared by the UI modules. These wrap IPC calls,
// state updates, logging and dialog flows.

import { open, save } from "@tauri-apps/plugin-dialog";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import { listen } from "@tauri-apps/api/event";
import * as api from "./api";
import { errorMessage, normalizeError } from "./api";
import type {
  Action,
  ActionTypeInfo,
  CloseAction,
  ImportResult,
  LogEntry,
  LogLevel,
  Macro,
  StateFile,
} from "./types";
import { DEFAULT_THEME } from "./types";
import { applyTheme } from "./theme";
import {
  activeProfile,
  activeProfileName,
  appendLog,
  currentMacro,
  defaultUpdater,
  emit,
  ensureValidSelection,
  replaceMacro,
  selectMacro,
  setStateFile,
  setTargetStatus,
  state,
  macroByName,
  workerFor,
} from "./state";
import { deepClone, setActionCatalog } from "./lib/actions";
import { basename } from "./lib/format";
import { cancelScheduledMacroSave, flushMacroSave, markMacroEdited } from "./lib/macroEdit";
import { toast } from "./ui/toast";
import { showChoice, showConfirm, showMessage, showPrompt } from "./ui/dialogs/confirmDialog";
import { openSettingsDialog } from "./ui/dialogs/settingsDialog";
import { openActionEditorDialog } from "./ui/dialogs/actionEditorDialog";
import { openAdvancedTriggerDialog } from "./ui/dialogs/advancedTriggerDialog";
import { openMatchPreviewDialog } from "./ui/dialogs/matchPreviewDialog";
import { openHealthDialog } from "./ui/dialogs/healthDialog";
import { openStatsDialog } from "./ui/dialogs/statsDialog";
import { openWindowPickerDialog } from "./ui/dialogs/windowPickerDialog";
import { openExportDialog, openImportDialog } from "./ui/dialogs/importExportDialog";
import { maybeOpenUpdaterDialog } from "./ui/dialogs/updaterDialog";

export const ALL_TOPICS = [
  "titlebar",
  "sidebar",
  "table",
  "macro",
  "target",
  "actions",
  "console",
  "settings",
  "theme",
  "runner",
  "updater",
  "visualizer",
] as const;

export function emitAll(): void {
  emit(...ALL_TOPICS);
}

function pad2(value: number): string {
  return value < 10 ? `0${value}` : String(value);
}

export function classifyLogLevel(message: string): LogLevel {
  const low = message.toLowerCase();
  if (["error", "failed", "exception", "traceback"].some((word) => low.includes(word))) {
    return "error";
  }
  if (
    ["warn", "missing", "not found", "invalid", "skipped", "no template"].some((word) =>
      low.includes(word),
    )
  ) {
    return "warning";
  }
  const successWords = [
    " saved ",
    " loaded ",
    "created ",
    "imported ",
    "exported ",
    "removed ",
    "updated ",
    "complete",
    "started",
    "resumed ",
    "stopped",
    " found",
    "on (loop",
    "captured",
  ];
  if (successWords.some((word) => low.includes(word))) {
    return "success";
  }
  return "info";
}

export function logLocal(message: string, level?: LogLevel): void {
  const now = new Date();
  const stamp = `${pad2(now.getHours())}:${pad2(now.getMinutes())}:${pad2(now.getSeconds())}`;
  const entry: LogEntry = {
    seq: Date.now() * 1000 + Math.floor(Math.random() * 1000),
    timestamp: stamp,
    level: level ?? classifyLogLevel(message),
    message,
    line: `[${stamp}] ${message}`,
    macro_name: null,
  };
  appendLog(entry);
}

export function reportError(title: string, error: unknown, showDialog = false): void {
  const message = errorMessage(error);
  logLocal(`${title}: ${message}`, "error");
  toast(message, "error");
  if (showDialog) {
    void showMessage(title, message, "error");
  }
}

// ------------------------------------------------------------------ Startup

interface MacroStoppedEvent {
  profile_name: string;
  macro_name: string;
  reason: string;
  level: string;
  timestamp: number;
}

let macroStoppedListenerReady = false;

function wireMacroStoppedListener(): void {
  if (macroStoppedListenerReady) {
    return;
  }
  macroStoppedListenerReady = true;
  void listen<MacroStoppedEvent>("macro-stopped", (event) => {
    const payload = event.payload;
    if (!payload || typeof payload.macro_name !== "string") {
      return;
    }
    const reason = typeof payload.reason === "string" ? payload.reason : "Runtime error.";
    const level = payload.level === "error" ? "error" : "warning";
    toast(`Macro '${payload.macro_name}' stopped: ${reason}`, level, 7000);
    emit("runner", "table", "macro");
  }).catch(() => undefined);
}

export async function applyBootstrap(): Promise<void> {
  wireMacroStoppedListener();
  const boot = await api.getBootstrapState();
  state.stateFile = boot.state;
  state.settings = boot.settings;
  state.themes = boot.themes.length > 0 ? boot.themes : [boot.active_theme ?? DEFAULT_THEME];
  state.activeTheme = boot.active_theme ?? DEFAULT_THEME;
  state.logs = boot.logs;
  state.stats = boot.stats;
  state.dirty = boot.dirty;
  state.recoveryAvailable = boot.recovery_available;
  state.appVersion = boot.app_version;
  state.triggerModes = boot.trigger_modes;
  state.inputMethods = boot.input_methods;
  state.updater = boot.updater ?? defaultUpdater();
  applyTheme(state.activeTheme);
  ensureValidSelection();
  const optional: Array<Promise<void>> = [
    api.getActionCatalog().then((catalog: ActionTypeInfo[]) => setActionCatalog(catalog)),
    api.getScanVisualizerEnabled().then((enabled) => {
      state.visualizerEnabled = enabled;
    }),
    api.getRunnerSnapshot().then((snapshot) => {
      state.runner = snapshot;
    }),
  ];
  await Promise.allSettled(optional);
  emitAll();
  void promptRecoveryIfNeeded();
  maybeOpenUpdaterDialog();
}

export async function reloadFromBootstrap(): Promise<void> {
  try {
    const boot = await api.getBootstrapState();
    state.stateFile = boot.state;
    state.settings = boot.settings;
    state.stats = boot.stats;
    state.dirty = boot.dirty;
    state.recoveryAvailable = boot.recovery_available;
    if (boot.themes.length > 0) {
      state.themes = boot.themes;
    }
    if (boot.active_theme) {
      state.activeTheme = boot.active_theme;
      applyTheme(state.activeTheme);
    }
    ensureValidSelection();
    emitAll();
  } catch (error) {
    reportError("Refresh Failed", error);
  }
}

export async function promptRecoveryIfNeeded(): Promise<void> {
  if (!state.recoveryAvailable) {
    return;
  }
  const recover = await showConfirm({
    title: "Recover Unsaved Changes",
    message: "Unsaved changes from a previous session were found. Recover them?",
    confirmLabel: "Recover",
    cancelLabel: "Discard",
  });
  try {
    if (recover) {
      const recovered = await api.recoverUnsaved();
      setStateFile(recovered);
      state.dirty = true;
      logLocal("Recovered unsaved changes.", "success");
      emitAll();
    } else {
      await api.discardRecovery();
      state.recoveryAvailable = false;
      emit("sidebar", "titlebar");
    }
  } catch (error) {
    reportError("Recovery Failed", error, true);
  }
}

// -------------------------------------------------------------- Window/close

export async function minimizeWindow(): Promise<void> {
  try {
    await api.windowMinimize();
  } catch (error) {
    reportError("Minimize Failed", error);
  }
}

export async function toggleMaximizeWindow(): Promise<void> {
  try {
    state.maximized = await api.windowToggleMaximize();
    emit("titlebar");
  } catch (error) {
    reportError("Maximize Failed", error);
  }
}

export async function requestAppClose(): Promise<void> {
  try {
    await api.requestClose();
  } catch (error) {
    reportError("Close Failed", error, true);
  }
}

export async function handleCloseRequested(): Promise<void> {
  const action = await showChoice<CloseAction>(
    "Unsaved Changes",
    "You have unsaved macro changes. Would you like to save before exiting?",
    [
      { value: "save", label: "Save", variant: "primary" },
      { value: "discard", label: "Discard", variant: "danger" },
      { value: "cancel", label: "Cancel", variant: "ghost" },
    ],
    "cancel",
  );
  if (action === "cancel") {
    return;
  }
  try {
    await cancelScheduledMacroSave();
    await api.resolveClose(action);
  } catch (error) {
    reportError("Close Failed", error, true);
  }
}

// ----------------------------------------------------------- Global actions

export function openSettings(): void {
  void openSettingsDialog();
}

export function openStats(): void {
  const profile = activeProfile();
  if (!profile) {
    void showMessage("No Profile", "Select a profile first.", "info");
    return;
  }
  openStatsDialog(profile.name, profile.macros.map((macro) => macro.name));
}

export async function runHealthCheck(): Promise<void> {
  const macro = currentMacro();
  const profile = activeProfileName();
  if (!macro || !profile) {
    toast("Select a macro first.", "info");
    return;
  }
  try {
    const issues = await api.healthCheck(profile, macro.name);
    openHealthDialog(`Health Check - ${macro.name}`, issues, {
      profileName: profile,
      macroName: macro.name,
    });
  } catch (error) {
    reportError("Health Check Failed", error, true);
  }
}

export async function toggleVisualizer(): Promise<void> {
  const desired = !state.visualizerEnabled;
  try {
    const actual = await api.setScanVisualizer(desired);
    state.visualizerEnabled = actual;
    emit("titlebar", "visualizer");
    logLocal(actual ? "Scan visualizer enabled." : "Scan visualizer disabled.");
  } catch (error) {
    reportError("Visualizer Failed", error, true);
  }
}

export async function refreshTargetStatus(): Promise<void> {
  const macro = currentMacro();
  if (!macro) {
    setTargetStatus(null);
    return;
  }
  const target = macro.trigger.target_window;
  try {
    const status = await api.getTargetStatus(target);
    const current = currentMacro();
    if (current && current.trigger.target_window === target) {
      setTargetStatus(status);
    }
  } catch {
    const current = currentMacro();
    if (current && current.trigger.target_window === target) {
      setTargetStatus({ ok: false, label: "target not found", reason: null });
    }
  }
}

export async function refreshTargetOptions(): Promise<void> {
  try {
    state.targetOptions = await api.listTargets();
    emit("target");
  } catch (error) {
    reportError("Refresh Failed", error);
  }
}

export async function saveAll(): Promise<void> {
  await flushMacroSave();
  try {
    const result = await api.saveAll();
    state.dirty = false;
    emitAll();
    logLocal(
      `Saved ${result.profile_count} profile(s), active '${result.active_profile}'.`,
    );
  } catch (error) {
    reportError("Save Failed", error, true);
  }
}

export async function undoEdit(): Promise<void> {
  await flushMacroSave();
  try {
    const restored = await api.undo();
    setStateFile(restored);
    emitAll();
  } catch (error) {
    reportError("Undo Failed", error);
  }
}

export async function redoEdit(): Promise<void> {
  await flushMacroSave();
  try {
    const restored = await api.redo();
    setStateFile(restored);
    emitAll();
  } catch (error) {
    reportError("Redo Failed", error);
  }
}

// ----------------------------------------------------------------- Profiles

export async function switchProfile(name: string): Promise<void> {
  if (!name || name === activeProfileName()) {
    return;
  }
  await flushMacroSave();
  try {
    const stateFile = await api.selectProfile(name);
    stateFile.active_profile = name;
    setStateFile(stateFile);
    emitAll();
  } catch (error) {
    reportError("Profile Switch Failed", error, true);
    emit("sidebar", "table", "macro");
  }
}

export async function newProfileFlow(): Promise<void> {
  const name = await showPrompt({
    title: "New Profile",
    message: "Enter profile name:",
    label: "Profile name",
    confirmLabel: "Create",
    validate: (value) => {
      if (!value) {
        return "Please enter a profile name.";
      }
      if (state.stateFile.profiles.some((profile) => profile.name === value)) {
        return `A profile named '${value}' already exists.`;
      }
      return null;
    },
  });
  if (!name) {
    return;
  }
  try {
    const profile = await api.createProfile(name);
    if (!state.stateFile.profiles.some((item) => item.name === profile.name)) {
      state.stateFile.profiles.push(profile);
    }
    state.stateFile.active_profile = profile.name;
    ensureValidSelection();
    state.dirty = true;
    logLocal(`Created profile '${profile.name}'.`);
    emitAll();
  } catch (error) {
    reportError("Create Profile Failed", error, true);
  }
}

export async function renameProfileFlow(): Promise<void> {
  const profile = activeProfile();
  if (!profile) {
    return;
  }
  const oldName = profile.name;
  const newName = await showPrompt({
    title: "Rename Profile",
    message: "Profile name:",
    label: "Profile name",
    value: oldName,
    confirmLabel: "Rename",
    validate: (value) => {
      if (!value) {
        return "Please enter a profile name.";
      }
      if (value !== oldName && state.stateFile.profiles.some((item) => item.name === value)) {
        return `A profile named '${value}' already exists.`;
      }
      return null;
    },
  });
  if (!newName || newName === oldName) {
    return;
  }
  try {
    const updated = await api.renameProfile(oldName, newName);
    profile.name = updated.name;
    if (state.stateFile.active_profile === oldName) {
      state.stateFile.active_profile = updated.name;
    }
    state.dirty = true;
    logLocal(`Renamed profile '${oldName}' -> '${updated.name}'.`);
    emitAll();
  } catch (error) {
    reportError("Rename Profile Failed", error, true);
  }
}

export async function deleteProfileFlow(): Promise<void> {
  const profile = activeProfile();
  if (!profile) {
    return;
  }
  const name = profile.name;
  if (state.settings.confirm_delete) {
    const confirmed = await showConfirm({
      title: "Delete Profile",
      message: `Delete profile '${name}' and its macros?`,
      confirmLabel: "Delete",
      danger: true,
    });
    if (!confirmed) {
      return;
    }
  }
  try {
    await api.deleteProfile(name);
    state.stateFile.profiles = state.stateFile.profiles.filter((item) => item.name !== name);
    if (state.stateFile.profiles.length === 0) {
      state.stateFile.profiles.push({ name: "Default", macros: [] });
    }
    state.stateFile.active_profile = state.stateFile.profiles[0].name;
    ensureValidSelection();
    state.dirty = true;
    logLocal(`Deleted profile '${name}'.`);
    emitAll();
  } catch (error) {
    reportError("Delete Profile Failed", error, true);
  }
}

// ------------------------------------------------------------------- Macros

export async function newMacroFlow(): Promise<void> {
  const profile = activeProfile();
  if (!profile) {
    void showMessage("No Profile", "Create or select a profile first.", "info");
    return;
  }
  const name = await showPrompt({
    title: "New Macro",
    message: "Enter macro name:",
    label: "Macro name",
    confirmLabel: "Create",
    validate: (value) => {
      if (!value) {
        return "Please enter a macro name.";
      }
      if (profile.macros.some((macro) => macro.name === value)) {
        return `A macro named '${value}' already exists.`;
      }
      return null;
    },
  });
  if (!name) {
    return;
  }
  try {
    await flushMacroSave();
    const macro = await api.createMacro(profile.name, name);
    profile.macros.push(macro);
    selectMacro(macro.name);
    state.dirty = true;
    emitAll();
  } catch (error) {
    reportError("Create Macro Failed", error, true);
  }
}

export async function duplicateMacroFlow(): Promise<void> {
  const profile = activeProfile();
  const macro = currentMacro();
  if (!profile || !macro) {
    return;
  }
  try {
    await flushMacroSave();
    const copy = await api.duplicateMacro(profile.name, macro.name);
    const index = profile.macros.findIndex((item) => item.name === macro.name);
    profile.macros.splice(index + 1, 0, copy);
    selectMacro(copy.name);
    state.dirty = true;
    logLocal(`Duplicated macro as '${copy.name}'.`);
    emitAll();
  } catch (error) {
    reportError("Duplicate Macro Failed", error, true);
  }
}

export async function deleteMacroFlow(): Promise<void> {
  const profile = activeProfile();
  const macro = currentMacro();
  if (!profile || !macro) {
    return;
  }
  const name = macro.name;
  if (state.settings.confirm_delete) {
    const confirmed = await showConfirm({
      title: "Delete Macro",
      message: `Delete macro '${name}'?`,
      confirmLabel: "Delete",
      danger: true,
    });
    if (!confirmed) {
      return;
    }
  }
  try {
    await flushMacroSave();
    await api.deleteMacro(profile.name, name);
    profile.macros = profile.macros.filter((item) => item.name !== name);
    if (state.selectedMacroName === name) {
      state.selectedMacroName = null;
    }
    ensureValidSelection();
    state.dirty = true;
    emitAll();
  } catch (error) {
    reportError("Delete Macro Failed", error, true);
  }
}

export async function toggleMacroEnabled(macro: Macro): Promise<void> {
  const profile = activeProfile();
  if (!profile) {
    return;
  }
  try {
    const updated = await api.setMacroEnabled(profile.name, macro.name, !macro.enabled);
    replaceMacro(updated, macro.name);
    state.dirty = true;
    emitAll();
  } catch (error) {
    reportError("Toggle Enabled Failed", error);
  }
}

export async function reorderMacrosFlow(macroNames: string[]): Promise<void> {
  const profile = activeProfile();
  if (!profile) {
    return;
  }
  try {
    await flushMacroSave();
    const reordered = await api.reorderMacros(profile.name, macroNames);
    if (reordered.length > 0) {
      profile.macros = reordered;
    }
    state.dirty = true;
    emitAll();
  } catch (error) {
    reportError("Reorder Failed", error);
    emit("table");
  }
}

export async function commitMacroRename(oldName: string, newName: string): Promise<void> {
  const profile = activeProfile();
  const macro = currentMacro();
  if (!profile || !macro || macro.name !== oldName) {
    emit("macro", "table");
    return;
  }
  const trimmed = newName.trim();
  if (!trimmed || trimmed === oldName) {
    emit("macro", "table");
    return;
  }
  if (profile.macros.some((item) => item.name === trimmed && item.name !== oldName)) {
    await showMessage("Duplicate Name", `A macro named '${trimmed}' already exists.`, "error");
    emit("macro", "table");
    return;
  }
  try {
    await flushMacroSave();
    const updated = await api.renameMacro(profile.name, oldName, trimmed);
    replaceMacro(updated, oldName);
    state.dirty = true;
    emitAll();
  } catch (error) {
    reportError("Rename Macro Failed", error, true);
    emit("macro", "table");
  }
}

// -------------------------------------------------------- Runner / hotkeys

function isBlockedError(error: unknown): boolean {
  return normalizeError(error).code === "blocked";
}

async function handleBlockedMacro(macroName: string, error: unknown): Promise<void> {
  const message = errorMessage(error);
  await showMessage(
    "Macro Not Started",
    `'${macroName}' will not run because its scan target is missing:\n\n${message}`,
    "warning",
  );
  logLocal(`Not started '${macroName}': ${message}`, "warning");
}

function healthContextForIssues(
  profileName: string,
  issues: string[],
): { profileName: string; macroName: string } | undefined {
  const names = new Set<string>();
  for (const issue of issues) {
    const index = issue.indexOf(": ");
    if (index <= 0) {
      continue;
    }
    const name = issue.slice(0, index);
    if (macroByName(profileName, name)) {
      names.add(name);
    }
  }
  if (names.size !== 1) {
    return undefined;
  }
  return { profileName, macroName: [...names][0] };
}

async function confirmMacroStart(
  profile: string,
  macroName: string,
): Promise<boolean> {
  let issues: string[];
  try {
    issues = await api.healthCheck(profile, macroName);
  } catch (error) {
    logLocal(`Health check skipped for '${macroName}': ${errorMessage(error)}`, "warning");
    return true;
  }
  if (issues.length === 0) {
    return true;
  }
  openHealthDialog("Pre-Run Health Check", issues, {
    profileName: profile,
    macroName,
  });
  return showConfirm({
    title: "Proceed?",
    message: `Issues were found. Start '${macroName}' anyway?`,
    confirmLabel: "Start Macro",
  });
}

export async function startMacroFlow(macroName: string): Promise<void> {
  const profile = activeProfileName();
  if (!profile) {
    return;
  }
  try {
    await flushMacroSave();
    if (!(await confirmMacroStart(profile, macroName))) {
      return;
    }
    const snapshot = await api.startMacro(profile, macroName);
    state.runner = snapshot;
    emit("runner", "table", "macro");
  } catch (error) {
    if (isBlockedError(error)) {
      await handleBlockedMacro(macroName, error);
    } else {
      reportError("Start Failed", error, true);
    }
  }
}

export async function stopMacroFlow(macroName: string): Promise<void> {
  const profile = activeProfileName();
  if (!profile) {
    return;
  }
  try {
    const snapshot = await api.stopMacro(profile, macroName);
    state.runner = snapshot;
    emit("runner", "table", "macro");
  } catch (error) {
    reportError("Stop Failed", error, true);
  }
}

export async function toggleMacroFlow(macroName: string): Promise<void> {
  const profile = activeProfileName();
  if (!profile) {
    return;
  }
  try {
    const isRunning = workerFor(profile, macroName) !== null;
    if (!isRunning) {
      await flushMacroSave();
      if (!(await confirmMacroStart(profile, macroName))) {
        return;
      }
    }
    const snapshot = await api.toggleMacro(profile, macroName);
    state.runner = snapshot;
    emit("runner", "table", "macro");
  } catch (error) {
    if (isBlockedError(error)) {
      await handleBlockedMacro(macroName, error);
    } else {
      reportError("Toggle Failed", error, true);
    }
  }
}

export async function runOnceFlow(macroName: string): Promise<void> {
  const profile = activeProfileName();
  if (!profile) {
    return;
  }
  try {
    await flushMacroSave();
    if (!(await confirmMacroStart(profile, macroName))) {
      return;
    }
    const snapshot = await api.runOnce(profile, macroName);
    state.runner = snapshot;
    logLocal(`Run-once started for '${macroName}'.`);
    emit("runner", "table", "macro");
  } catch (error) {
    if (isBlockedError(error)) {
      await handleBlockedMacro(macroName, error);
    } else {
      reportError("Run Once Failed", error, true);
    }
  }
}

export async function startAllFlow(): Promise<void> {
  const profile = activeProfileName();
  if (!profile) {
    return;
  }
  try {
    await flushMacroSave();
    const plan = await api.prepareStartAll(profile);
    if (plan.blocked.length > 0) {
      const listing = plan.blocked
        .map((item) => `- ${item.macro_name}: ${item.reason}`)
        .join("\n");
      await showMessage(
        "Macros Not Started",
        `These macros will not run because their scan target is missing:\n\n${listing}`,
        "warning",
      );
      for (const item of plan.blocked) {
        logLocal(`Not started '${item.macro_name}': ${item.reason}`, "warning");
      }
    }
    if (plan.runnable.length === 0) {
      return;
    }
    let proceedWithIssues = false;
    if (plan.health_issues.length > 0) {
      openHealthDialog(
        "Pre-Run Health Check",
        plan.health_issues,
        healthContextForIssues(profile, plan.health_issues),
      );
      const proceed = await showConfirm({
        title: "Proceed?",
        message: "Issues were found. Start all enabled macros anyway?",
        confirmLabel: "Start All",
      });
      if (!proceed) {
        return;
      }
      proceedWithIssues = true;
    }
    try {
      const result = await api.startAll(profile, proceedWithIssues);
      state.runner = result.snapshot;
      logLocal(`Started ${result.started} of ${result.enabled_count} enabled macro(s).`);
      emit("runner", "table", "macro");
    } catch (error) {
      const apiError = normalizeError(error);
      if (apiError.code === "needs_confirmation" && !proceedWithIssues) {
        const issues = apiError.issues.length > 0 ? apiError.issues : [apiError.message];
        openHealthDialog(
          "Pre-Run Health Check",
          issues,
          healthContextForIssues(profile, issues),
        );
        const proceed = await showConfirm({
          title: "Proceed?",
          message: "Issues were found. Start all enabled macros anyway?",
          confirmLabel: "Start All",
        });
        if (!proceed) {
          return;
        }
        const result = await api.startAll(profile, true);
        state.runner = result.snapshot;
        logLocal(`Started ${result.started} of ${result.enabled_count} enabled macro(s).`);
        emit("runner", "table", "macro");
      } else {
        throw error;
      }
    }
  } catch (error) {
    reportError("Start All Failed", error, true);
  }
}

export async function stopAllFlow(): Promise<void> {
  try {
    const snapshot = await api.stopAll();
    state.runner = snapshot;
    logLocal("Stopped all macros.");
    emit("runner", "table", "macro", "sidebar");
  } catch (error) {
    reportError("Stop All Failed", error, true);
  }
}

export async function togglePauseAllFlow(): Promise<void> {
  try {
    const snapshot = await api.togglePauseAll();
    state.runner = snapshot;
    logLocal(snapshot.paused ? "Paused all macros." : "Resumed all macros.");
    emit("runner", "table", "macro", "sidebar");
  } catch (error) {
    reportError("Pause Failed", error, true);
  }
}

// ------------------------------------------------------- Vision / triggers

export async function testMatchFlow(): Promise<void> {
  const profile = activeProfileName();
  const macro = currentMacro();
  if (!profile || !macro) {
    toast("Select a macro first.", "info");
    return;
  }
  await flushMacroSave();
  try {
    const result = await api.testMatch(profile, macro.name);
    openMatchPreviewDialog(`Test Match - ${macro.name}`, result);
  } catch (error) {
    reportError("Test Match Failed", error, true);
  }
}

export async function pickWindowFlow(): Promise<void> {
  const macro = currentMacro();
  if (!macro) {
    return;
  }
  const result = await openWindowPickerDialog();
  if (!result) {
    return;
  }
  const current = currentMacro();
  if (!current) {
    return;
  }
  current.trigger.target_window = result;
  logLocal(`Target window set to '${result}'.`);
  markMacroEdited(["macro", "table", "target"]);
}

export async function pickRegionFlow(purpose: "trigger" | "extra_template" = "trigger"): Promise<void> {
  const profile = activeProfileName();
  const macro = currentMacro();
  if (!macro || !profile) {
    void showMessage("Select Macro", "Create or select a macro first.", "info");
    return;
  }
  await flushMacroSave();
  try {
    const result = await api.pickRegionInteractive(profile, macro.name, purpose);
    if (!result) {
      return;
    }
    if (result.updated_macro) {
      replaceMacro(result.updated_macro, macro.name);
    } else {
      const current = currentMacro();
      if (current) {
        current.trigger.region = result.rect;
        current.trigger.template_path = result.path;
        current.trigger.window_size = result.window_size;
      }
    }
    state.dirty = true;
    logLocal(`Captured region (${result.rect.join(", ")}) -> ${result.path}`);
    emit("macro", "table", "target");
  } catch (error) {
    reportError("Region Capture Failed", error, true);
  }
}

export async function clearTriggerImageFlow(): Promise<void> {
  const profile = activeProfileName();
  const macro = currentMacro();
  if (!profile || !macro) {
    return;
  }
  try {
    await flushMacroSave();
    const updated = await api.clearTriggerImage(profile, macro.name);
    replaceMacro(updated, macro.name);
    state.dirty = true;
    emit("macro", "table", "target");
  } catch (error) {
    reportError("Clear Region Failed", error, true);
  }
}

export async function openAdvancedTriggerFlow(): Promise<void> {
  const profile = activeProfileName();
  const macro = currentMacro();
  if (!profile || !macro) {
    return;
  }
  await flushMacroSave();
  const snapshot = deepClone(macro);
  const updated = await openAdvancedTriggerDialog(snapshot, profile);
  if (!updated) {
    return;
  }
  replaceMacro(updated, macro.name);
  state.dirty = true;
  emit("macro", "table", "target");
  logLocal(`Updated advanced trigger for '${updated.name}'.`);
}

// ------------------------------------------------------------ Action edits

export async function selectMacroFlow(macroName: string): Promise<void> {
  if (state.selectedMacroName === macroName) {
    return;
  }
  await flushMacroSave();
  selectMacro(macroName);
  emit("macro", "actions", "target", "table");
}

export async function addActionFlow(): Promise<void> {
  const macro = currentMacro();
  if (!macro) {
    toast("Select a macro first.", "info");
    return;
  }
  const origin = await windowOriginFor(macro);
  const result = await openActionEditorDialog({
    macroTemplatePath: macro.trigger.template_path,
    windowOrigin: origin,
    depth: 0,
  });
  if (!result) {
    return;
  }
  const current = currentMacro();
  if (!current) {
    return;
  }
  const insertAt = state.selectedActionIndex === null
    ? current.actions.length
    : Math.min(current.actions.length, state.selectedActionIndex + 1);
  current.actions.splice(insertAt, 0, result);
  state.selectedActionIndex = insertAt;
  markMacroEdited(["actions", "macro"]);
}

export async function editActionFlow(index: number): Promise<void> {
  const macro = currentMacro();
  const action = macro?.actions[index];
  if (!macro || !action) {
    return;
  }
  const origin = await windowOriginFor(macro);
  const result = await openActionEditorDialog({
    existingAction: deepClone(action),
    macroTemplatePath: macro.trigger.template_path,
    windowOrigin: origin,
    depth: 0,
  });
  if (!result) {
    return;
  }
  const current = currentMacro();
  if (!current || !current.actions[index]) {
    return;
  }
  current.actions[index] = result;
  state.selectedActionIndex = index;
  markMacroEdited(["actions", "macro"]);
}

async function windowOriginFor(macro: Macro): Promise<[number, number] | null> {
  try {
    return await api.getWindowOrigin(macro.trigger.target_window);
  } catch {
    return null;
  }
}

export async function removeActionFlow(index: number): Promise<void> {
  const macro = currentMacro();
  if (!macro || !macro.actions[index]) {
    return;
  }
  macro.actions.splice(index, 1);
  if (state.selectedActionIndex !== null) {
    if (state.selectedActionIndex >= macro.actions.length) {
      state.selectedActionIndex = macro.actions.length > 0 ? macro.actions.length - 1 : null;
    } else if (state.selectedActionIndex > index) {
      state.selectedActionIndex -= 1;
    }
  }
  markMacroEdited(["actions", "macro"]);
}

export async function moveActionFlow(index: number, delta: number): Promise<void> {
  const macro = currentMacro();
  if (!macro) {
    return;
  }
  const target = index + delta;
  if (target < 0 || target >= macro.actions.length) {
    return;
  }
  const [moved] = macro.actions.splice(index, 1);
  macro.actions.splice(target, 0, moved);
  state.selectedActionIndex = target;
  markMacroEdited(["actions", "macro"]);
}

export async function duplicateActionFlow(index: number): Promise<void> {
  const macro = currentMacro();
  const action = macro?.actions[index];
  if (!macro || !action) {
    return;
  }
  const clone = deepClone(action);
  macro.actions.splice(index + 1, 0, clone);
  state.selectedActionIndex = index + 1;
  markMacroEdited(["actions", "macro"]);
}

export function copyActionFlow(index: number): void {
  const macro = currentMacro();
  const action = macro?.actions[index];
  if (!action) {
    return;
  }
  state.clipboardAction = deepClone(action) as Action;
  emit("actions");
}

export async function pasteActionFlow(): Promise<void> {
  const macro = currentMacro();
  if (!macro || !state.clipboardAction) {
    return;
  }
  const clone = deepClone(state.clipboardAction);
  const insertAt = state.selectedActionIndex === null
    ? macro.actions.length
    : state.selectedActionIndex + 1;
  macro.actions.splice(insertAt, 0, clone);
  state.selectedActionIndex = insertAt;
  markMacroEdited(["actions", "macro"]);
}

// ------------------------------------------------------- Import / export

const IMPORT_WARNING =
  "Imported macros can perform clicks, key presses, run commands and send " +
  "network requests (webhooks) on your machine.\n\n" +
  "Only continue if you trust the source of this import.";

export async function importStringFlow(encoded: string): Promise<void> {
  const trimmed = encoded.trim();
  if (!trimmed) {
    return;
  }
  let preview;
  try {
    preview = await api.previewImport(trimmed);
  } catch (error) {
    await showMessage(
      "Invalid Import",
      `Could not decode import string:\n${errorMessage(error)}`,
      "error",
    );
    return;
  }
  const confirmed = await showConfirm({
    title: "Import Warning",
    message: `${IMPORT_WARNING}\n\n${preview.kind === "profile" ? "Profile" : "Macro"}: ${preview.name} (${preview.macro_count} macro(s), ${preview.image_count} image(s))`,
    confirmLabel: "Import",
  });
  if (!confirmed) {
    logLocal("Import cancelled.");
    return;
  }
  try {
    await flushMacroSave();
    const result: ImportResult = await api.applyImport(trimmed);
    await reloadFromBootstrap();
    applyImportSelection(result);
    if (result.kind === "profile") {
      logLocal(`Imported profile '${result.profile_name}' (${result.imported_count} macro(s)).`);
    } else {
      logLocal(
        `Imported ${result.imported_count} macro(s) into profile '${result.profile_name}'.`,
      );
    }
    emitAll();
  } catch (error) {
    await showMessage("Import Failed", errorMessage(error), "error");
  }
}

function applyImportSelection(result: ImportResult): void {
  if (result.kind === "profile") {
    if (state.stateFile.profiles.some((profile) => profile.name === result.profile_name)) {
      state.stateFile.active_profile = result.profile_name;
    }
  }
  ensureValidSelection();
  if (result.macro_names.length > 0) {
    const profile = activeProfile();
    const first = result.macro_names.find((name) =>
      profile?.macros.some((macro) => macro.name === name),
    );
    if (first) {
      selectMacro(first);
    }
  }
}

export async function importBase64Flow(): Promise<void> {
  const encoded = await openImportDialog();
  if (encoded) {
    await importStringFlow(encoded);
  }
}

export async function importFileFlow(): Promise<void> {
  let selected: string | null;
  try {
    selected = await open({
      title: "Import from .txt",
      multiple: false,
      directory: false,
      filters: [
        { name: "Text file", extensions: ["txt"] },
        { name: "All files", extensions: ["*"] },
      ],
    });
  } catch (error) {
    await showMessage("Read Failed", errorMessage(error), "error");
    return;
  }
  if (!selected || Array.isArray(selected)) {
    return;
  }
  try {
    const content = await api.readTextFile(selected);
    await importStringFlow(content);
  } catch (error) {
    await showMessage("Read Failed", errorMessage(error), "error");
  }
}

export async function exportProfileFlow(): Promise<void> {
  const profile = activeProfile();
  if (!profile) {
    void showMessage("No Profile", "Select a profile first.", "info");
    return;
  }
  try {
    await flushMacroSave();
    const result = await api.exportProfile(profile.name);
    logLocal(`Exported profile '${profile.name}'.`);
    openExportDialog(`Export Profile - ${profile.name}`, result.encoded, result.name);
  } catch (error) {
    await showMessage("Export Failed", errorMessage(error), "error");
  }
}

export async function exportMacroFlow(): Promise<void> {
  const profile = activeProfile();
  const macro = currentMacro();
  if (!profile || !macro) {
    void showMessage("No Macro", "Select a macro first.", "info");
    return;
  }
  try {
    await flushMacroSave();
    const result = await api.exportMacro(profile.name, macro.name);
    logLocal(`Exported macro '${macro.name}'.`);
    openExportDialog(`Export Macro - ${macro.name}`, result.encoded, result.name);
  } catch (error) {
    await showMessage("Export Failed", errorMessage(error), "error");
  }
}

export async function copyTextToClipboard(text: string): Promise<boolean> {
  try {
    await writeText(text);
    return true;
  } catch (error) {
    toast(`Copy failed: ${errorMessage(error)}`, "error");
    return false;
  }
}

export async function saveTextToFile(defaultName: string, content: string): Promise<boolean> {
  try {
    const path = await save({
      title: "Save Export",
      defaultPath: `${defaultName}.txt`,
      filters: [
        { name: "Text file", extensions: ["txt"] },
        { name: "All files", extensions: ["*"] },
      ],
    });
    if (!path) {
      return false;
    }
    await api.writeTextFile(path, content);
    return true;
  } catch (error) {
    await showMessage("Save Failed", errorMessage(error), "error");
    return false;
  }
}

export async function cleanUnusedImagesFlow(): Promise<void> {
  const profile = activeProfile();
  if (!profile) {
    return;
  }
  try {
    await flushMacroSave();
    const preview = await api.previewCleanUnusedImages(profile.name);
    if (preview.unused_count === 0) {
      await showMessage(
        "Nothing to Clean",
        "No unused images found for this profile.",
        "info",
      );
      return;
    }
    const listing = preview.paths.slice(0, 20).join("\n");
    const suffix = preview.paths.length > 20 ? `\n... and ${preview.paths.length - 20} more` : "";
    const confirmed = await showConfirm({
      title: "Clean Unused Images",
      message: `Delete ${preview.unused_count} unused image(s)?\n\n${listing}${suffix}`,
      confirmLabel: "Delete",
      danger: true,
    });
    if (!confirmed) {
      return;
    }
    const result = await api.cleanUnusedImages(profile.name);
    logLocal(`Removed ${result.removed} unused image(s).`);
    toast(`Removed ${result.removed} unused image(s).`, "success");
  } catch (error) {
    reportError("Clean Failed", error, true);
  }
}

export async function saveLogFlow(): Promise<void> {
  try {
    const path = await save({
      title: "Save Log",
      defaultPath: "mimic-log.txt",
      filters: [
        { name: "Text file", extensions: ["txt"] },
        { name: "All files", extensions: ["*"] },
      ],
    });
    if (!path) {
      return;
    }
    await api.saveLog(path);
    logLocal(`Saved log to ${basename(path)}.`);
  } catch (error) {
    await showMessage("Save Failed", errorMessage(error), "error");
  }
}

export async function clearLogFlow(): Promise<void> {
  try {
    await api.clearLog();
    state.logs = [];
    emit("console");
  } catch (error) {
    reportError("Clear Log Failed", error);
  }
}

export function setStateFileFromSnapshot(stateFile: StateFile): void {
  setStateFile(stateFile);
  emitAll();
}
