// Typed wrappers around Tauri invoke. Every command and argument name matches
// the Rust #[tauri::command(rename_all = "snake_case")] signatures.

import { invoke } from "@tauri-apps/api/core";
import type {
  Action,
  AdvancedTriggerPatch,
  ApiErrorPayload,
  AppSettings,
  BootstrapState,
  CleanPreview,
  CleanResult,
  CloseAction,
  ExportResult,
  ImportPreview,
  ImportResult,
  LabeledKey,
  LogEntry,
  Macro,
  MacroStatsRow,
  MatchResult,
  OverlayPayload,
  Profile,
  RecoveryInfo,
  RegionCaptureResult,
  RegionPurpose,
  RunnerSnapshot,
  SaveResult,
  StartAllPlan,
  StartAllResult,
  StateFile,
  TargetOption,
  TargetStatus,
  ThemeDefinition,
  UpdaterState,
  WindowInfo,
} from "./types";

export class ApiError extends Error {
  readonly code: string;
  readonly issues: string[];

  constructor(code: string, message: string, issues: string[] = []) {
    super(message);
    this.name = "ApiError";
    this.code = code;
    this.issues = issues;
  }
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null;
}

export function normalizeError(error: unknown): ApiError {
  if (error instanceof ApiError) {
    return error;
  }
  if (isRecord(error)) {
    const payload = error as Partial<ApiErrorPayload>;
    const message = typeof payload.message === "string" ? payload.message : String(error);
    const code = typeof payload.code === "string" ? payload.code : "other";
    const issues = Array.isArray(payload.issues)
      ? payload.issues.filter((item): item is string => typeof item === "string")
      : [];
    return new ApiError(code, message, issues);
  }
  if (typeof error === "string") {
    return new ApiError("other", error);
  }
  return new ApiError("other", String(error));
}

export function errorMessage(error: unknown): string {
  return normalizeError(error).message;
}

export async function invokeCmd<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(command, args);
  } catch (error) {
    throw normalizeError(error);
  }
}

// App, settings, theme, files
export const getBootstrapState = () => invokeCmd<BootstrapState>("get_bootstrap_state");
export const getSettings = () => invokeCmd<AppSettings>("get_settings");
export const updateSettings = (settings: AppSettings) =>
  invokeCmd<AppSettings>("update_settings", { settings });
export const getThemes = () => invokeCmd<ThemeDefinition[]>("get_themes");
export const getActiveTheme = () => invokeCmd<ThemeDefinition>("get_active_theme");
export const getActionCatalog = () => invokeCmd<import("./types").ActionTypeInfo[]>("get_action_catalog");
export const readTextFile = (path: string) => invokeCmd<string>("read_text_file", { path });
export const writeTextFile = (path: string, content: string) =>
  invokeCmd<void>("write_text_file", { path, content });
export const windowMinimize = () => invokeCmd<void>("window_minimize");
export const windowToggleMaximize = () => invokeCmd<boolean>("window_toggle_maximize");
export const requestClose = () => invokeCmd<void>("request_close");
export const resolveClose = (action: CloseAction) => invokeCmd<void>("resolve_close", { action });

// Profiles and import/export
export const createProfile = (name: string) => invokeCmd<Profile>("create_profile", { name });
export const renameProfile = (oldName: string, newName: string) =>
  invokeCmd<Profile>("rename_profile", { old_name: oldName, new_name: newName });
export const deleteProfile = (name: string) => invokeCmd<void>("delete_profile", { name });
export const selectProfile = (name: string) => invokeCmd<StateFile>("select_profile", { name });
export const exportProfile = (profileName: string) =>
  invokeCmd<ExportResult>("export_profile", { profile_name: profileName });
export const exportMacro = (profileName: string, macroName: string) =>
  invokeCmd<ExportResult>("export_macro", { profile_name: profileName, macro_name: macroName });
export const previewImport = (encoded: string) =>
  invokeCmd<ImportPreview>("preview_import", { encoded });
export const applyImport = (encoded: string) => invokeCmd<ImportResult>("apply_import", { encoded });
export const previewCleanUnusedImages = (profileName: string) =>
  invokeCmd<CleanPreview>("preview_clean_unused_images", { profile_name: profileName });
export const cleanUnusedImages = (profileName: string) =>
  invokeCmd<CleanResult>("clean_unused_images", { profile_name: profileName });

// Macros and actions
export const createMacro = (profileName: string, name: string) =>
  invokeCmd<Macro>("create_macro", { profile_name: profileName, name });
export const duplicateMacro = (profileName: string, macroName: string) =>
  invokeCmd<Macro>("duplicate_macro", { profile_name: profileName, macro_name: macroName });
export const deleteMacro = (profileName: string, macroName: string) =>
  invokeCmd<void>("delete_macro", { profile_name: profileName, macro_name: macroName });
export const renameMacro = (profileName: string, oldName: string, newName: string) =>
  invokeCmd<Macro>("rename_macro", {
    profile_name: profileName,
    old_name: oldName,
    new_name: newName,
  });
export async function updateMacro(profileName: string, macro: Macro): Promise<Macro> {
  try {
    return await invokeCmd<Macro>("update_macro", { profile_name: profileName, macro });
  } catch (error) {
    const apiError = normalizeError(error);
    // The scaffold stub named the parameter macro_def; the contract uses r#macro.
    if (apiError.message.includes("macro_def")) {
      return invokeCmd<Macro>("update_macro", { profile_name: profileName, macro_def: macro });
    }
    throw apiError;
  }
}
export const setMacroEnabled = (profileName: string, macroName: string, enabled: boolean) =>
  invokeCmd<Macro>("set_macro_enabled", {
    profile_name: profileName,
    macro_name: macroName,
    enabled,
  });
export const reorderMacros = (profileName: string, macroNames: string[]) =>
  invokeCmd<Macro[]>("reorder_macros", { profile_name: profileName, macro_names: macroNames });
export const updateMacroAdvanced = (
  profileName: string,
  macroName: string,
  patch: AdvancedTriggerPatch,
) =>
  invokeCmd<Macro>("update_macro_advanced", {
    profile_name: profileName,
    macro_name: macroName,
    patch,
  });
export const clearTriggerImage = (profileName: string, macroName: string) =>
  invokeCmd<Macro>("clear_trigger_image", {
    profile_name: profileName,
    macro_name: macroName,
  });
export const normalizeAction = (action: Action, depth: number) =>
  invokeCmd<Action>("normalize_action", { action, depth });
export const validateHotkey = (spec: string) => invokeCmd<boolean>("validate_hotkey", { spec });
export const saveAll = () => invokeCmd<SaveResult>("save_all");
export const undo = () => invokeCmd<StateFile>("undo");
export const redo = () => invokeCmd<StateFile>("redo");
export const getRecoveryInfo = () => invokeCmd<RecoveryInfo>("get_recovery_info");
export const recoverUnsaved = () => invokeCmd<StateFile>("recover_unsaved");
export const discardRecovery = () => invokeCmd<void>("discard_recovery");

// Vision, overlays, visualizer
export const listWindows = () => invokeCmd<string[]>("list_windows");
export const listWindowsDetailed = () => invokeCmd<WindowInfo[]>("list_windows_detailed");
export const listTargets = () => invokeCmd<TargetOption[]>("list_targets");
export const getTargetStatus = (target: string) =>
  invokeCmd<TargetStatus>("get_target_status", { target });
export const getWindowOrigin = (target: string) =>
  invokeCmd<[number, number] | null>("get_window_origin", { target });
export const getWindowClientSize = (target: string) =>
  invokeCmd<[number, number] | null>("get_window_client_size", { target });
export const testMatch = (profileName: string, macroName: string) =>
  invokeCmd<MatchResult>("test_match", { profile_name: profileName, macro_name: macroName });
export const healthCheck = (profileName: string, macroName: string) =>
  invokeCmd<string[]>("health_check", { profile_name: profileName, macro_name: macroName });
export const pickWindowInteractive = () =>
  invokeCmd<string | null>("pick_window_interactive");
export const pickPointInteractive = () =>
  invokeCmd<[number, number] | null>("pick_point_interactive");
export const pickRegionInteractive = (
  profileName: string,
  macroName: string,
  purpose: RegionPurpose,
) =>
  invokeCmd<RegionCaptureResult | null>("pick_region_interactive", {
    profile_name: profileName,
    macro_name: macroName,
    purpose,
  });
export const submitOverlayResult = (requestId: number, payload: OverlayPayload) =>
  invokeCmd<void>("submit_overlay_result", { request_id: requestId, payload });
export const getOverlayBackground = (requestId: number) =>
  invokeCmd<string | null>("get_overlay_background", { request_id: requestId });
export const addTemplateImage = (profileName: string, sourcePath: string) =>
  invokeCmd<string>("add_template_image", {
    profile_name: profileName,
    source_path: sourcePath,
  });
export const setScanVisualizer = (enabled: boolean) =>
  invokeCmd<boolean>("set_scan_visualizer", { enabled });
export const getScanVisualizerEnabled = () =>
  invokeCmd<boolean>("get_scan_visualizer_enabled");

// Runner and hotkeys
export const prepareStartAll = (profileName: string) =>
  invokeCmd<StartAllPlan>("prepare_start_all", { profile_name: profileName });
export const startMacro = (profileName: string, macroName: string) =>
  invokeCmd<RunnerSnapshot>("start_macro", { profile_name: profileName, macro_name: macroName });
export const stopMacro = (profileName: string, macroName: string) =>
  invokeCmd<RunnerSnapshot>("stop_macro", { profile_name: profileName, macro_name: macroName });
export const toggleMacro = (profileName: string, macroName: string) =>
  invokeCmd<RunnerSnapshot>("toggle_macro", { profile_name: profileName, macro_name: macroName });
export const runOnce = (profileName: string, macroName: string) =>
  invokeCmd<RunnerSnapshot>("run_once", { profile_name: profileName, macro_name: macroName });
export const startAll = (profileName: string, proceedWithIssues: boolean) =>
  invokeCmd<StartAllResult>("start_all", {
    profile_name: profileName,
    proceed_with_issues: proceedWithIssues,
  });
export const stopAll = () => invokeCmd<RunnerSnapshot>("stop_all");
export const setPauseAll = (paused: boolean) =>
  invokeCmd<RunnerSnapshot>("set_pause_all", { paused });
export const togglePauseAll = () => invokeCmd<RunnerSnapshot>("toggle_pause_all");
export const getRunnerSnapshot = () => invokeCmd<RunnerSnapshot>("get_runner_snapshot");

// Stats, logs, updater
export const getStats = (profileName: string) =>
  invokeCmd<MacroStatsRow[]>("get_stats", { profile_name: profileName });
export const resetStats = (profileName: string) =>
  invokeCmd<void>("reset_stats", { profile_name: profileName });
export const getLogEntries = () => invokeCmd<LogEntry[]>("get_log_entries");
export const clearLog = () => invokeCmd<void>("clear_log");
export const saveLog = (path: string) => invokeCmd<void>("save_log", { path });
export const getUpdaterState = () => invokeCmd<UpdaterState>("get_updater_state");
export const startUpdate = () => invokeCmd<UpdaterState>("start_update");
export const skipUpdate = () => invokeCmd<void>("skip_update");
export const restartApp = () => invokeCmd<void>("restart_app");

export type { LabeledKey };
