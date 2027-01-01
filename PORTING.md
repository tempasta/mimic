# Mimic v2.0.0 Python to Tauri v2 Migration Contract

Status: Phase 1 audit complete. This document is the implementation contract for Phases 2 and 3.
No application code has been written yet. Python source remains in the repository as the parity reference until explicitly approved for removal.

## 1. Scope and phase gate

Target: Windows 10/11, `x86_64-pc-windows-msvc`, Tauri v2, Rust 2024 edition, Vanilla HTML/CSS/TypeScript with Vite.

Parity requirements:

- Existing `data/profiles.json`, `data/recovery.json`, `data/settings.json`, `data/stats.json`, `data/assets/`, and `data/logs/` must load without migration or manual editing.
- Existing profiles such as `Limbus Company` and `Limbus Company v2` must remain usable with the same macro fields, trigger modes, input methods, action types, action params, and image paths.
- All 12 built-in themes, all App Settings keys, all dialogs, all trigger/action catalogs, import/export formats, hotkeys, run stats, health check, Test Match, scan visualizer, recovery, and updater behavior must be preserved.
- UI layout is reorganized per the Phase 3 specification, but every existing control and feature remains reachable.

Stop gate: Phase 1 ends after this document is reviewed and approved. Phase 2 must not start before approval.

## 2. Audit source map

Authoritative Python behavior:

| Area | Source |
|---|---|
| Models, trigger/action catalogs, summaries, image path collection | `mimic/models.py` |
| Paths, slugs, atomic JSON writes | `mimic/paths.py` |
| Profiles, recovery, legacy `macros.json` migration | `mimic/storage.py` |
| `MIMIC1:` import/export and image materialization | `mimic/importexport.py` |
| Settings defaults and persistence | `mimic/settings.py` |
| Themes, palette derivation, ttk role mapping | `mimic/theme.py` |
| Window targeting, DPI, capture, PrintWindow, matching, multi-scale | `mimic/capture.py` |
| Input dispatchers and Win32 message spoofing | `mimic/input_dispatchers.py` |
| Worker loop, conditions, OCR, Test Match, runner manager | `mimic/worker.py` |
| Hotkey parser and polling | `mimic/hotkeys.py` |
| Variable substitution, condition evaluation, webhook payload | `mimic/actions_logic.py` |
| Run stats persistence and rename/merge rules | `mimic/stats.py` |
| Rotating file log | `mimic/logs.py` |
| App wiring, undo/redo, autosave, close flow, health check | `mimic/app.py` |
| Profile/macro/actions/console/form UI behavior | `mimic/profiles_ui.py`, `mimic/macro_list.py`, `mimic/macro_form.py`, `mimic/actions_ui.py`, `mimic/log_console.py` |
| Dialogs and overlays | `mimic/dialogs.py`, `mimic/themed_dialogs.py`, `mimic/overlays.py` |
| Updater | `mimic/updater.py` |
| Version | `mimic/version.py` (`2.0.0`) |
| Existing CI | `.github/workflows/ci.yml`, `.github/workflows/build-windows.yml` |
| Existing repo guidance | `AGENTS.md` |

## 3. Runtime data compatibility

### 3.1 Base directory and files

Rust `paths.rs` must resolve `BASE_DIR` as:

- Debug build: repository root (parent of `src-tauri`), so the existing `data/` directory is used during development.
- Release build: directory containing the executable.
- Optional override for tests and automation: `MIMIC_DATA_DIR` points at the `data/` directory.

Paths:

| Item | Path |
|---|---|
| Runtime data | `BASE_DIR/data/` |
| Profiles | `data/profiles.json` |
| Recovery | `data/recovery.json` |
| Settings | `data/settings.json` |
| Stats | `data/stats.json` |
| Assets | `data/assets/<slugify(profile_name)>/` |
| Logs | `data/logs/mimic.log` plus `.1`, `.2`, `.3` rotation |
| Legacy macros | `BASE_DIR/macros.json` |
| Legacy assets | `BASE_DIR/macro_assets/` |

All JSON writes use UTF-8, `indent = 2`, atomic sibling `.tmp` write then replace. Corrupt `profiles.json` is copied to `profiles.json.bak`, then `recovery.json` is tried, then in-memory `Default` profile is returned.

### 3.2 Profiles and recovery schema

`data/profiles.json` and `data/recovery.json` use the same schema:

```json
{
  "version": 1,
  "active_profile": "Limbus Company v2",
  "profiles": [
    {
      "name": "Limbus Company v2",
      "macros": []
    }
  ]
}
```

Rust:

```rust
pub struct StateFile {
    pub version: u32,
    pub active_profile: String,
    pub profiles: Vec<Profile>,
}

pub struct Profile {
    pub name: String,
    pub macros: Vec<Macro>,
}
```

Load rules:

- Missing `profiles.json`: attempt legacy `macros.json` migration. If absent, create `Default` with no macros and write `profiles.json`.
- Empty `profiles` list is treated as corrupt.
- Invalid `active_profile` falls back to the first profile name.
- Unknown profile/macro fields are tolerated where Python tolerates them.
- Recovery load prompt happens before normal state is shown.

### 3.3 Macro schema

```rust
pub struct Macro {
    pub name: String,
    pub enabled: bool,
    pub hotkey: String,
    pub last_run: f64,
    pub trigger: MacroTrigger,
    pub actions: Vec<Action>,
}

pub struct MacroTrigger {
    pub mode: String,
    pub template_path: String,
    pub template_paths: Vec<String>,
    pub region: Option<[i32; 4]>,
    pub scan_whole_screen: bool,
    pub target_window: String,
    pub window_size: Option<[u32; 2]>,
    pub input_method: String,
    pub confidence: f64,
    pub target_text: String,
    pub regex: bool,
    pub match_mode: String,
    pub delay_seconds: f64,
    pub poll_interval: f64,
    pub cooldown_seconds: f64,
    pub loop_enabled: bool,
    pub loop_delay: f64,
    pub action_delay: f64,
    pub fire_once: bool,
    pub max_cycles: u32,
    pub stop_after_seconds: f64,
}

pub struct Action {
    #[serde(rename = "type")]
    pub action_type: String,
    pub params: serde_json::Map<String, serde_json::Value>,
}
```

Exact defaults:

| Field | Default |
|---|---|
| `Macro.enabled` | `true` |
| `Macro.hotkey` | `""` |
| `Macro.last_run` | `0.0` |
| `trigger.mode` | `"image"` |
| `trigger.template_path` | `""` |
| `trigger.template_paths` | `[]` |
| `trigger.region` | `null` |
| `trigger.scan_whole_screen` | `false` |
| `trigger.target_window` | `"Full Monitor"` |
| `trigger.window_size` | `null` |
| `trigger.input_method` | `"sendmessage_activate"` |
| `trigger.confidence` | `0.85` |
| `trigger.target_text` | `""` |
| `trigger.regex` | `false` |
| `trigger.match_mode` | `"any"` |
| `trigger.delay_seconds` | `1.0` |
| `trigger.poll_interval` | `0.25` |
| `trigger.cooldown_seconds` | `2.0` |
| `trigger.loop_enabled` | `true` |
| `trigger.loop_delay` | `0.5` |
| `trigger.action_delay` | `0.0` |
| `trigger.fire_once` | `false` |
| `trigger.max_cycles` | `0` |
| `trigger.stop_after_seconds` | `0.0` |

Open enum fields (`mode`, `input_method`, `match_mode`, `action_type`) stay as strings in storage to preserve unknown values and legacy data. Known constants are defined in `models/constants.rs`.

### 3.4 Action params schema

`Action.params` remains an untyped JSON map for exact schema preservation. Typed param structs are used by the runner and action validator.

Mouse actions (`mouse_click`, `mouse_move`, `mouse_down`, `mouse_up`):

| Param | Type | Default / notes |
|---|---|---|
| `x`, `y` | int or null | blank means matched position |
| `button` | string | `left`, `right`, `middle`; not used by `mouse_move` |
| `clicks` | int | `1`; `mouse_click` only |
| `duration` | float | editor default `0.15`, worker default `0.1`; `mouse_move` only |
| `interval` | float | click interval default `0.05` |
| `use_macro_image` | bool | present only when true |
| `scan_confidence` | float 0..1 | default `0.85`, falls back to trigger confidence |
| `offset_x`, `offset_y` | int | default `0` |
| `retry_timeout` | float | default `0`, omitted when zero |
| `retry_interval` | float | default `0.25`, worker clamps minimum `0.05` |
| `wait_after` | float | default `0`, omitted when zero |
| `scan_image` | string | legacy alias accepted by image collectors, not written by editor |

Keyboard:

- `key_press`: `key` default `"enter"`, `wait_after` default `0`.
- `key_write`: `text`, `interval` default `0.02`, `wait_after` default `0`.

Wait:

- `seconds` default `1.0`, `random` bool present only when true, `random_min` editor `0.2` / worker `0.1`, `random_max` editor `1.2` / worker `1.0`.

Scroll:

- `x`, `y` int or null, `amount` int default `-3` (positive up), `wait_after`.

Window:

- `window` string, blank or `"macro target"` or `"target"` means macro target.
- `window_move`: `x`, `y`, `wait_after`.
- `window_resize`: `width` default `1280`, `height` default `720`, `wait_after`.
- `window_activate`: `window`, `wait_after`.

System:

- `run_command`: `command`, `wait` (`"yes"`/`"no"`), `show_window` (`"yes"`/`"no"`), `wait_after`. Worker accepts `"1"`, `"true"`, `"yes"` case-insensitively.
- `open_url`: `url`, `wait_after`. Worker prepends `https://` if `://` is absent.
- `set_variable`: `var`, `value`.
- `capture_text`: `var`, `confidence` default `0.85`.
- `webhook`: `url`, `content`, `username`, `embed_title`, `embed_description`, `embed_color`, `wait_after`.
- `condition`: `check` (`image` or `text`/`ocr` normalized to `text`), `confidence`, `target_text`, `template_path`, `then`, `else`. Branch values are arrays of `{ "type": string, "params": object }`.

Condition nesting limit: `MAX_CONDITION_DEPTH = 3`. At depth >= 3, conditions are ignored by the runner and removed from the editor type list.

### 3.5 Image paths and cleanup

- Stored paths are relative to `BASE_DIR` with forward slashes.
- Absolute paths are accepted and preserved.
- Profile asset folder: `data/assets/<slugify(profile_name)>/`.
- `slugify`: replace runs outside `[A-Za-z0-9._-]` with `_`, strip leading/trailing `.` and `_`, fallback `"profile"`.
- Captured file name: `<prefix>_<unix_ms>.png`.
- `sanitize_filename`: basename only, same replacement, strip leading/trailing `._`, fallback `"image.png"`.
- `unique_path`: append `_1`, `_2`, ... before extension on collision.
- `iter_image_paths` order: for each macro, `trigger.all_templates()` (primary then extra templates deduped), then action `template_path` and legacy `scan_image` recursively through `then`/`else`.
- Clean Unused Images scans only the current profile asset directory top-level files, compares `normcase(abs_path(path))`, and deletes unreferenced regular files.
- Renaming a profile does not move its asset folder. Deleting a profile does not delete its asset folder. Preserve this behavior.

### 3.6 Import/export format

Export string: `MIMIC1:` plus standard Base64 of zlib level 9 compressed compact UTF-8 JSON.

Payload keys are pinned:

```json
{
  "format": "mimic",
  "version": 1,
  "type": "profile",
  "name": "Profile or macro name",
  "macros": [],
  "images": { "img1_name.png": "<base64 raw file bytes>" },
  "image_map": { "original/stored/path.png": "img1_name.png" }
}
```

Decode accepts:

- Optional `MIMIC1:` or legacy `UMC1:` prefix.
- Raw JSON starting with `{`.
- Standard Base64 of zlib-compressed JSON.
- Standard Base64 of uncompressed JSON.
- Format `"mimic"` or `"universal-macro-creator"`.
- Type `"profile"` or `"macro"`.

Errors: `Empty import string.`, `Not a Mimic export.`, `Unknown export type.`.

Import flow requires a trust confirmation before materializing files. `.txt` export/import is the same single-line string in a UTF-8 file.

Materialization must remap:

- `trigger.template_path`
- action `template_path` and legacy `scan_image`
- recursively nested `then`/`else` action params

Parity note: Python exports `trigger.template_paths` images but fails to remap them on import. The Rust port should remap them as well. This is an intentional bug fix and must be covered by a test.

### 3.7 Settings schema

`data/settings.json` is a flat object. Load merges stored values over defaults and preserves unknown keys.

```rust
pub struct AppSettings {
    pub geometry: String,
    pub pause_hotkey: String,
    pub autosave_seconds: u32,
    pub grayscale_matching: bool,
    pub multi_scale_matching: bool,
    pub capture_interval: f64,
    pub default_confidence: f64,
    pub default_input_method: String,
    pub default_cooldown: f64,
    pub default_loop_delay: f64,
    pub confirm_delete: bool,
    pub max_log_entries: u32,
    pub theme: String,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}
```

Defaults:

| Key | Default |
|---|---|
| `geometry` | `"1040x720"` |
| `pause_hotkey` | `"f9"` |
| `autosave_seconds` | `20` |
| `grayscale_matching` | `true` |
| `multi_scale_matching` | `true` |
| `capture_interval` | `0.12` |
| `default_confidence` | `0.85` |
| `default_input_method` | `"sendmessage_activate"` |
| `default_cooldown` | `2.0` |
| `default_loop_delay` | `0.5` |
| `confirm_delete` | `true` |
| `max_log_entries` | `3000` |
| `theme` | `"Default (Mimic)"` |

Clamps: `capture_interval >= 0.02`, `autosave_seconds >= 5`, `default_confidence` and trigger confidence in `0..1`.

`max_log_entries` remains persisted and editable. Python ignored it and hardcoded 3000 with 1000-entry trim. Rust may use the setting for the in-memory cap while preserving the same default behavior.

### 3.8 Stats schema

`data/stats.json`:

```json
{
  "Profile Name": {
    "Macro Name": {
      "runs": 0,
      "successes": 0,
      "failures": 0,
      "total_seconds": 0.0,
      "last_run": 0.0
    }
  }
}
```

Rules:

- Keyed by profile name and macro name, not IDs.
- Empty profile normalizes to `Default`; empty macro normalizes to `Unknown`.
- Negative duration clamps to `0.0`.
- Corrupt file is tolerated and starts empty.
- Debounced writes every `5.0` seconds; first record writes immediately because last-save starts at zero.
- `flush` on app close.
- Rename profile: merge missing macro entries into existing target profile, do not sum duplicates.
- Rename macro: sum counters and total seconds, take max `last_run`.
- Forget profile/macro deletes entries.

### 3.9 Logs

- Rotating file logger: `data/logs/mimic.log`, 1,000,000 bytes, 3 backups.
- File format: `%(asctime)s %(levelname)s %(name)s: %(message)s` equivalent, logger name `mimic`, level INFO.
- UI log entries are classified by message substrings, preserving Python `_classify` word lists:
  - error: `error`, `failed`, `exception`, `traceback`
  - warning: `warn`, `missing`, `not found`, `invalid`, `skipped`, `no template`
  - success: ` saved `, ` loaded `, `created `, `imported `, `exported `, `removed `, `updated `, `complete`, `started`, `resumed `, `stopped`, ` found`, `on (loop`, `captured`
  - otherwise info
- Console history cap: default 3000, trim first 1000 when exceeded.
- Save Log writes all entries regardless of active filter.

## 4. Theme token schema

Themes are Rust constants in `models/theme.rs`. Only the selected theme name is persisted in `settings.json`.

Theme names, exact order:

1. `Default (Mimic)`
2. `Catppuccin Mocha`
3. `Catppuccin Macchiato`
4. `Catppuccin Frappe`
5. `Catppuccin Latte`
6. `Gruvbox Dark`
7. `Gruvbox Light`
8. `Dracula`
9. `Nord`
10. `Tokyo Night`
11. `Solarized Dark`
12. `Solarized Light`

Each theme has 33 tokens. Copy the exact computed palettes from `mimic/theme.py` into `ThemeTokens`. The serialized JSON keys are the CSS custom property names below, so the frontend can set them directly on `document.documentElement`.

| CSS variable | Python key | Default (Mimic) |
|---|---|---|
| `--bg-base` | `bg` | `#11151c` |
| `--bg-panel` | `surface` | `#1a2029` |
| `--bg-elevated` | `surface2` | `#232b36` |
| `--bg-input` | `input_bg` | `#0d1117` |
| `--bg-tree` | `tree_bg` | `#161b22` |
| `--bg-console` | `log_bg` | `#0b0f14` |
| `--bg-row-alt` | `row_alt` | `#141a22` |
| `--border-color` | `border` | `#303a48` |
| `--text-primary` | `text` | `#e6edf3` |
| `--text-muted` | `muted` | `#8b98a9` |
| `--text-on-accent` | `white` | `#ffffff` |
| `--accent-primary` | `accent` | `#3b82f6` |
| `--accent-hover` | `accent_hover` | `#2563eb` |
| `--accent-active` | `accent_pressed` | `#1d4ed8` |
| `--accent-soft` | `accent_soft` | `#60a5fa` |
| `--selection-bg` | `selection` | `#2f4f7f` |
| `--status-active` | `success` | `#34d399` |
| `--status-active-bg` | `success_bg` | `#123b2b` |
| `--status-active-fg` | `success_fg` | `#6ee7b7` |
| `--status-warning` | `warning` | `#fbbf24` |
| `--status-warning-bg` | `warning_bg` | `#3a2d0b` |
| `--status-warning-fg` | `warning_fg` | `#fcd34d` |
| `--status-armed-bg` | `armed_bg` | `#102a43` |
| `--status-armed-fg` | `armed_fg` | `#93c5fd` |
| `--status-danger` | `danger` | `#f87171` |
| `--status-danger-bg` | `danger_bg` | `#3b1414` |
| `--action-mouse` | `action_mouse` | `#7dd3fc` |
| `--action-key` | `action_key` | `#c4b5fd` |
| `--action-wait` | `action_wait` | `#94a3b8` |
| `--action-window` | `action_window` | `#fcd34d` |
| `--action-system` | `action_system` | `#6ee7b7` |
| `--accent-cyan` | `cyan` | `#22d3ee` |
| `--accent-purple` | `purple` | `#c084fc` |

Theme rules:

- Apply theme immediately when settings are saved. Tauri does not need the Python restart prompt.
- Unknown theme names fall back to `Default (Mimic)`.
- No component CSS may contain a hardcoded color. All component rules use `var(--...)`.
- Visualizer overlay uses semantic variables: RUN `--status-active`, CD `--status-warning`, ON cycle `--status-active`, `--accent-primary`, `--status-warning`, `--accent-purple`, `--accent-cyan`, `--action-window`, OFF `--text-muted`.

## 5. Rust architecture and crate lock

### 5.1 Crate lock

Use `cargo add` for every crate. Resolve versions at scaffold time and commit `Cargo.lock`.

Backend crates:

| Crate | Version line | Use |
|---|---|---|
| `tauri` | `2` | App shell, commands, events, windows |
| `tauri-build` | `2` | Build script |
| `tauri-plugin-dialog` | `2` | Open/save dialogs |
| `tauri-plugin-clipboard-manager` | `2` | Clipboard copy/paste |
| `serde` | `1` with `derive` | Models and IPC |
| `serde_json` | `1` | Params maps and JSON files |
| `thiserror` | `2` | `AppError` |
| `anyhow` | `1` | Internal fallible helpers |
| `windows` | `0.61` or current 0.x resolved by cargo | Win32 APIs |
| `image` | `0.25` | PNG decode, grayscale, resize, crop |
| `rayon` | `1` | Parallel normalized cross-correlation |
| `regex` | `1` | Text trigger regex |
| `base64` | `0.22` | Import/export and preview data URLs |
| `flate2` | `1` | zlib compression/decompression |
| `chrono` | `0.4` | Local timestamps |
| `reqwest` | `0.12` with `blocking`, `json`, `rustls-tls` | Webhooks and updater |
| `zip` | `2` | Updater release extraction |

Windows crate features:

`Win32_Foundation`, `Win32_Graphics_Gdi`, `Win32_Storage_FileSystem`, `Win32_System_LibraryLoader`, `Win32_System_ProcessStatus`, `Win32_System_Threading`, `Win32_UI_Input_KeyboardAndMouse`, `Win32_UI_Shell`, `Win32_UI_WindowsAndMessaging`, `Win32_UI_HiDpi`.

Frontend packages:

| Package | Version line | Use |
|---|---|---|
| `@tauri-apps/api` | `2` | Invoke, events, window API |
| `@tauri-apps/cli` | `2` | `tauri build` and `tauri dev` |
| `@tauri-apps/plugin-dialog` | `2` | File dialogs |
| `@tauri-apps/plugin-clipboard-manager` | `2` | Clipboard |
| `vite` | `6` or current | Build/dev server |
| `typescript` | `5` | Strict TS |

No OpenCV, no PyAutoGUI, no Python runtime dependency, no Tesseract DLL binding. OCR invokes `tesseract` from `PATH` with `std::process::Command`, preserving Python optional-OCR behavior.

### 5.2 Backend module layout

```text
src-tauri/
  Cargo.toml
  build.rs
  tauri.conf.json
  capabilities/default.json
  icons/
  src/
    main.rs
    lib.rs
    error.rs
    paths.rs
    logging.rs
    app_state.rs
    models/
      mod.rs
      constants.rs
      profile.rs
      macro_def.rs
      trigger.rs
      action.rs
      settings.rs
      theme.rs
      stats.rs
      ipc.rs
    storage/
      mod.rs
      state_store.rs
      settings_store.rs
      stats_store.rs
      recovery.rs
      assets.rs
      import_export.rs
      legacy.rs
    vision/
      mod.rs
      targets.rs
      dpi.rs
      capture.rs
      matcher.rs
      ocr.rs
      visualizer.rs
      overlays.rs
    input/
      mod.rs
      keys.rs
      hardware.rs
      background.rs
      shift_window.rs
    runner/
      mod.rs
      manager.rs
      worker.rs
      actions.rs
      conditions.rs
      system_actions.rs
      webhook.rs
      hotkeys.rs
      updater.rs
    commands/
      mod.rs
      app.rs
      profiles.rs
      macros.rs
      vision.rs
      runner.rs
      stats.rs
      logs.rs
      updater.rs
```

### 5.3 Frontend layout

```text
src/
  main.ts
  api.ts
  types.ts
  state.ts
  theme.ts
  icons.ts
  lib/
    actions.ts
    format.ts
  styles/
    tokens.css
    base.css
    layout.css
    components.css
    dialogs.css
  ui/
    titlebar.ts
    sidebar.ts
    profileBar.ts
    macroTable.ts
    macroHeader.ts
    detectionCard.ts
    previewTimingCard.ts
    actionsPanel.ts
    consolePanel.ts
    dialogs/
      settingsDialog.ts
      actionEditorDialog.ts
      advancedTriggerDialog.ts
      matchPreviewDialog.ts
      healthDialog.ts
      statsDialog.ts
      windowPickerDialog.ts
      importExportDialog.ts
      updaterDialog.ts
      confirmDialog.ts
  overlay/
    overlay.ts
    overlay.css
  index.html
  overlay.html
```

### 5.4 Scaffold baseline for parallel tracks

The scaffold commit must include:

- All Cargo and npm dependencies above.
- All shared models, IPC structs, command stubs, event constants, and module stubs.
- `tauri.conf.json`, capabilities, Vite config, `tsconfig.json`, and basic app shell.
- Command stubs that compile and return `AppError::NotImplemented` until their owning track replaces them.

This prevents parallel Phase 2 subagents from editing `Cargo.toml`, `Cargo.lock`, `lib.rs`, or shared model files.

## 6. Concurrency and lifecycle

### 6.1 Thread model

- Tauri UI thread is never blocked by capture, matching, OCR, input dispatch, webhooks, file I/O, or updater network calls.
- Commands that do blocking work are `async` and use `tauri::async_runtime::spawn_blocking`.
- Each active macro runs on a managed `std::thread` with `Arc<AtomicBool>` stop and pause flags.
- `stop_macro`, `stop_all`, and `resolve_close` set cancellation flags and return immediately. Worker waits check stop every `<= 50 ms`.
- Hotkeys run on a dedicated polling thread at `40 ms` intervals using `GetAsyncKeyState`. Callbacks call the thread-safe runner manager and emit events. They never touch webview APIs directly.
- Capture cache runs background capture threads per requested target and stores `Arc<CapturedFrame>` in a mutex-protected map. `CaptureCache::stop_all` is called on app close.
- Runner state, stats, template cache, and capture cache use `std::sync` locks. Avoid holding locks while emitting events or doing I/O.

### 6.2 App state

`AppState` managed by Tauri owns:

- `Mutex<StateStore>` for profiles, active profile, dirty flag, undo/redo stacks, recovery state.
- `Mutex<AppSettings>` and `Mutex<StatsStore>`.
- `Arc<RunnerManager>`.
- `Arc<CaptureCache>`.
- `Arc<HotkeyManager>`.
- `Mutex<LogBuffer>` plus file logger handle.
- `Mutex<OverlayRegistry>` for pending picker requests.
- `AtomicBool` for scan visualizer enabled.
- `Mutex<UpdaterState>`.
- Single-instance listener handle.

### 6.3 Undo/redo, autosave, recovery

- Snapshot shape: profiles serialized via `StateFile`, active profile name, selected macro name.
- Stack max 60. New push clears redo.
- Log messages: `Nothing to undo.`, `Nothing to redo.`, `Undo.`, `Redo.`.
- Autosave thread or timer writes recovery every `max(5, autosave_seconds)` while dirty.
- Save All writes profiles, clears recovery, clears dirty, logs `Saved {n} profile(s), active '{name or '-'}'.`.
- On startup, if recovery exists, frontend asks `Recover Unsaved Changes`. Recover uses recovery and marks dirty. Discard clears recovery.
- Close flow: if dirty, show `Unsaved Changes` Save/Discard/Cancel modal. Save runs Save All, Discard clears recovery, Cancel aborts close. Always stop hotkeys, visualizer, workers, flush stats, and save settings geometry.

### 6.4 Single instance and DPI

- Before Tauri init, call `SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)`. Fallback to `SetProcessDpiAwareness(PROCESS_PER_MONITOR_DPI_AWARE)` and then `SetProcessDPIAware()` if needed.
- All capture, region, match, input, and window coordinates are physical pixels.
- Single-instance lock uses TCP bind on `127.0.0.1:48765` with `SO_REUSEADDR` disabled. A second instance shows `Mimic is already running.` and exits.

## 7. Windows and vision contract

### 7.1 Targets

Stored target values:

- `Full Monitor`: whole virtual screen.
- `Default Monitor`: primary monitor.
- `Monitor N` for N >= 2: non-primary monitors sorted by `(left, top)`.
- `Monitor 1` is accepted as an alias for the primary monitor.
- `proc:<process.exe>`: first visible non-own window owned by that process basename, case-insensitive.
- Any other non-empty string: exact window title.

Display labels:

- `Monitor N (WxH)` for monitor dropdown entries.
- `monitor_stable_from_display` strips the ` (WxH)` suffix.
- `Full Monitor` is not given a resolution suffix.

Own-window filtering:

- Never list, capture, pick, or target a window owned by the Mimic process.
- Unknown process IDs are dropped, matching Python `filter_own_windows`.

Missing window target:

- `check_target_ready` returns `Target window '{target}' is not open.`.
- Capture returns `None`. Never fall back to a monitor.

### 7.2 Capture

Return `CapturedFrame { image: Arc<RgbImage>, origin: [i32; 2], captured_at: Instant }`.

Window capture order:

1. `PrintWindow` with `PW_RENDERFULLCONTENT` (2), fallback `PW_DEFAULT` (0). Reject minimized, invisible, invalid, or sentinel offscreen windows. Crop the window bitmap to the client area using `ClientToScreen` and `GetClientRect`. Return client origin.
2. Fallback `BitBlt` from screen DC at the client rect.
3. If target is missing, return `None`.

Monitor capture:

- Fixed monitor: `BitBlt` at `monitor_rect`, origin monitor top-left.
- `Full Monitor`: `BitBlt` at virtual screen metrics `SM_XVIRTUALSCREEN`, `SM_YVIRTUALSCREEN`, `SM_CXVIRTUALSCREEN`, `SM_CYVIRTUALSCREEN`, origin `[v_left, v_top]`.

Intentional parity fixes:

- Python returned `(0, 0)` origin for `Full Monitor` even when virtual screen top-left was negative. Rust returns the real virtual-screen origin.
- Python scan visualizer drew monitor-relative regions without adding monitor origin. Rust adds the monitor origin.
- Python region snipper used `+0+0` overlay and raw screen crop. Rust overlay covers the full virtual screen and uses virtual-screen origin.

Capture cache:

- Interval from settings, minimum `0.02`.
- Freshness `max(interval * 3, 0.4)`.
- Cache `None` frames too, so a vanished target does not serve stale frames.
- `stop_all` on app close.

### 7.3 Region coordinates

Trigger region storage:

- Window target: relative to target client area. Store `window_size = [client_w, client_h]` at capture time.
- Fixed monitor: relative to monitor top-left.
- `Full Monitor`: absolute screen coordinates.

Runtime scaling:

- Window targets: scale region by `(current_w / saved_w, current_h / saved_h)` if `window_size` is valid.
- Monitor targets: never scale.
- Crop clamps to captured image bounds.
- Action coordinates: target-relative, converted to screen with `origin + value * scale`.
- `image_absent` and `text_absent` fallback point: center of resolved region, else center of captured image, else `(0, 0)`.

### 7.4 Template matching

Constants:

- Default confidence `0.85`.
- Grayscale matching default `true`.
- Multi-scale matching default `true`; retry factors `(0.9, 1.1)`.
- Coarse pass when `screen_w * screen_h > 400_000`.
- Coarse gate `confidence - 0.12`.
- Coarse pad `10` pixels.
- Template cache keyed by absolute path and mtime.

Algorithm must match OpenCV `TM_CCOEFF_NORMED` semantics:

```text
score = sum((T - mean(T)) * (I_window - mean(I_window)))
        / sqrt(sum((T - mean(T))^2) * sum((I_window - mean(I_window))^2))
```

Return top-left `(x, y)` and score. Accept `score >= confidence` inclusively. Reject templates larger than the search image.

Single-scale order:

1. If coarse enabled and area > 400,000: downscale both by 0.5 using exact 2x2 box average, match, take max location. If score >= confidence - 0.12, refine full-res in a padded crop around `(x / 0.5, y / 0.5)`. If refine succeeds, return. If refine fails, return `None` (preserve Python short-circuit).
2. Otherwise run full-res match.

Multi-scale order:

1. Native scale.
2. On miss, resize template by `0.9` and `1.1`, match each, return highest score among successful retries.

Trigger matching:

- Templates = `template_path` then deduped `template_paths`.
- `match_mode = any`: highest-score matched template wins.
- `match_mode = all`: all templates must match; position and score come from first template.
- Match center uses original template width/height, preserving Python behavior.
- Record match rect and score with `MATCH_TTL = 2.5` seconds for visualizer.

### 7.5 OCR

- Optional external `tesseract` on `PATH`.
- Text trigger throttle `max(0.4, poll_interval * 2)`.
- Preprocess: grayscale; if width < 400, upscale 1.5x cubic.
- Text trigger uses TSV output equivalent to `pytesseract.image_to_data`.
- Conditions and `capture_text` use plain text output equivalent to `pytesseract.image_to_string`.
- Regex mode compiles case-insensitive; invalid regex logs `Invalid regex: {target}` and returns no match.
- Plain text match is bidirectional case-insensitive substring, matching Python: target in word or word in target.
- OCR failure logs `OCR failed: {reason}` and returns no match/empty text.

### 7.6 Test Match

`test_macro_match` returns:

```rust
pub struct MatchResult {
    pub mode: String,
    pub found: bool,
    pub confidence: f64,
    pub position: Option<[i32; 2]>,
    pub crop_png_base64: Option<String>,
    pub template_png_base64: Option<String>,
    pub error: Option<String>,
}
```

Behavior:

- `delay`: `found = true`, error `Delay triggers always fire.`.
- Capture failure: `Capture failed: {reason}`.
- Missing target: `Target window '{target}' is not open.`.
- Image modes: load all templates, match each with confidence `0.0`, pick best score. No template loaded: `Template could not be matched.`. Crop padded 30 pixels around match. `found = score >= trigger.confidence`. Preserve Python behavior: `image_absent` does not invert `found` here, and `match_mode = all` is not honored here.
- Text modes: empty text error `No text configured.`. No 1.5x upscale in Test Match (preserve Python). `text_absent` inverts `found`. Text not found error `Text not found on screen.`.

### 7.7 Health check

Issues in order:

- `No actions configured.`
- `No template image configured.`
- `Missing image: {path}` for each missing template/action image.
- `No target text configured.` for text modes.
- `{reason}` from target readiness.
- `Could not check target window '{target}'.` on probe exception.
- `Window resolution changed: saved {sw}x{sh}, current {cw}x{ch} (aspect ratio differs; re-capture region)` when aspect ratio differs by more than tolerance `0.01`.
- `Could not read the target window client size.`

### 7.8 Scan visualizer

- Toggle command opens/closes a transparent click-through Tauri overlay window covering the virtual screen.
- Backend emits `visualizer-frames` every `150 ms` while enabled.
- Frames include rect, label, detail, state, color token, dashed flag, line width.
- Delay mode is never drawn.
- Whole-screen scan draws only a fresh match within 2.5 seconds.
- Window target region is scaled and translated to client origin.
- Monitor target region adds monitor origin.
- Label format: `[{badge}] {name}` plus optional ` - {detail}` (Python used a bullet separator; ASCII hyphen is acceptable in the new UI).

## 8. Input dispatch contract

Input method keys and labels:

| Key | Label |
|---|---|
| `sendmessage_activate` | `Direct Message (Recommended)` |
| `shift_window_activate` | `Focus and Activate Window` |
| `postmessage_child` | `Background (Child Controls)` |
| `focus_restore_sendinput` | `Foreground (Restore Focus)` |
| `sendinput` | `Standard System Input` |
| `postmessage` | `Background (Window Only)` |
| `pyautogui` | `Compatibility Mode` |

Per-cycle setup:

- Resolve `hwnd` only for window targets.
- `sendinput` focuses once per cycle.
- `focus_each = method not in {sendinput, shift_window_activate}`.
- `shift_window_activate` saves window rect before actions and restores in `finally`.
- Origin/scale conversion uses live captured frame.

Dispatch order:

1. `shift_window_activate`: window-relative coordinates, synchronous messages, child resolution, move window under cursor, restore rect.
2. `sendinput`: hardware `SendInput`, focus once per cycle.
3. `focus_restore_sendinput`: save foreground window and cursor, focus target, hardware input, restore cursor and foreground.
4. `sendmessage_activate`, `postmessage_child`, `postmessage`: background messages. `sync = sendmessage_activate`; `spoof_active = sendmessage_activate`; `use_child = sendmessage_activate or postmessage_child`.
5. `pyautogui` compatibility mode: implement with SendInput plus failsafe corner check, move duration interpolation, click interval, key typing interval. No Python dependency.

Hardware input:

- Absolute virtual-desktop coordinates: `int(((x - v_left) * 65535) / max(1, v_width - 1))`, clamped `0..65535`, same for y.
- Mouse move/down/up/click with left/right/middle.
- Click hold `45 ms`, down pre-move `15 ms`, key hold `45 ms`.
- `VK_MAP` and extended key set must match Python `input_dispatchers.py`.
- `key_write` uses Unicode `SendInput`, newline maps to Enter, per-char 20 ms default, then `interval`.

Background input:

- Resolve child target: visible children whose class contains `Unity`, `Chrome`, or `Render` get priority in that order; otherwise first child; otherwise top-level.
- Spoof activation: `WM_ACTIVATE` with `WA_ACTIVE`, `WM_SETFOCUS`.
- Coordinates via `ScreenToClient`.
- Packed lparam: `((y & 0xFFFF) << 16) | (x & 0xFFFF)`.
- Mouse messages: `WM_NCHITTEST`, `WM_SETCURSOR`, `WM_MOUSEMOVE`, `WM_MOUSEACTIVATE`, down/up with `MK_LBUTTON`/`MK_RBUTTON`/`MK_MBUTTON`.
- Spoof cursor save/restore with `GetCursorPos`/`SetCursorPos`.
- Key messages: `WM_KEYDOWN`, `WM_KEYUP`, `WM_CHAR`.
- Shift-window mode: `SetWindowPos` with `SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE` to move window so client point sits under real cursor; restore original rect.

System actions:

- `window_activate`: `SetForegroundWindow`.
- `window_move`: `SetWindowPos` with `SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE`.
- `window_resize`: `SetWindowPos` with `SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE`.
- `scroll`: move to x/y if both present, then mouse wheel; positive amount means up.
- `run_command`: `cmd /C`, hidden console via `CREATE_NO_WINDOW` unless `show_window`; wait or spawn.
- `open_url`: prefix `https://` if no `://`, then `ShellExecuteW`.
- `webhook`: variable substitution, JSON POST timeout 5 seconds, never log URL or payload; log reason only.

## 9. Runner, hotkeys, and stats contract

### 9.1 Runner states

State codes: `off`, `on`, `run`, `cd`.

- `off`: not enabled or not running.
- `on`: armed and waiting.
- `run`: executing actions.
- `cd`: cooldown.

State badge labels: `OFF`, `ON`, `RUN`, `CD`.

### 9.2 Run loop

Preserve Python order and log strings:

1. Log `[name] ON (loop=..., cooldown=...s, input=...).`.
2. Check `max_cycles`, `stop_after_seconds`, target missing.
3. `wait_for_trigger` with adaptive poll: initial `max(0.05, poll_interval)`, cap `max(poll, 2.0)`, multiply by `1.4`.
4. Log `[name] RUN cycle #{n} ({k} action(s))...`.
5. Reset variables per cycle.
6. Execute actions, record stats success/failure, call `on_run`.
7. Fire-once, run-once, cooldown, loop delay, loop enabled checks.
8. Always reset state and log `[name] OFF.`.

Target missing log throttle: `3.0` seconds, message `[name] {problem} Stopping.`.

Pause is honored in trigger poll loop and between actions. Preserve Python behavior: pause does not interrupt an in-progress wait action, input dispatch, OCR, or webhook.

### 9.3 Actions and conditions

- Variable substitution pattern: `\{([A-Za-z_][A-Za-z0-9_]*)\}`.
- Unknown variable -> empty string.
- `{{` -> literal `{`.
- Unmatched braces untouched.
- Applied to `set_variable` value, `key_write` text, webhook URL/content/username/embed fields.
- Variables reset per cycle and are worker-local.
- Condition depth limit 3.
- Condition text check is case-insensitive substring, no regex.
- Condition image check uses macro template fallback and trigger confidence fallback.
- `use_macro_image` locates primary macro template on full target frame, uses `scan_confidence` or trigger confidence, retry timeout/interval, offsets scaled, and skips action with log `Macro image not found, skipping.` if not found.
- Action summary strings must match Python `models.py` exactly, including condition arrow text. Add Rust/TS parity fixtures.

### 9.4 Hotkeys

- Poll `GetAsyncKeyState` every `40 ms`.
- Rising edge only.
- Parser supports modifiers `ctrl`/`control`, `alt`, `shift`, `win`; specials `space`, `tab`, `enter`/`return`, `esc`/`escape`, `backspace`, `delete`, `insert`, `home`, `end`, `pageup`, `pagedown`, `up`, `down`, `left`, `right`, `pause`, `f1`..`f24`; single alphanumeric keys.
- Invalid specs ignored.
- Binding order: pause hotkey first, then macros in list order. Later bindings overwrite earlier ones, preserving Python conflict behavior.
- Hotkey macro toggle checks target readiness. If blocked, log `Hotkey: not starting '{name}' - {reason}` and do not show a modal.
- Pause hotkey toggles Pause All and logs `Paused all macros.` or `Resumed all macros.`.

### 9.5 Runner manager

- Workers keyed by macro name for active profile.
- Starting a macro stops any existing worker with that name first.
- Worker receives a deep copy of the macro so edits do not affect a running worker.
- `stop_all` stops all workers, sets paused false.
- Switching profile stops all workers, resets selection to first macro, reloads form, refreshes hotkeys, marks dirty.
- `Run Once` starts a once worker and logs `Run-once started for '{name}'.`.
- `Start All` considers enabled macros only. Blocked macros are reported first with warning and logs. Runnable macros get health check. If issues exist, frontend asks `Issues were found. Start all enabled macros anyway?`. Success logs `Started {n} of {m} enabled macro(s).`.

## 10. Tauri IPC contract

All commands use `#[tauri::command(rename_all = "snake_case")]`. Command arguments and payloads use snake_case. Every fallible command returns `CmdResult<T> = Result<T, ApiError>`.

`ApiError` serializes as `{ "code": string, "message": string, "issues"?: string[] }` with codes such as `blocked`, `validation`, `not_found`, `io`, `needs_confirmation`, `not_implemented`, `other`.

All commands that mutate state return the updated object and emit the appropriate event.

### 10.1 App, settings, theme, files

```rust
get_bootstrap_state() -> CmdResult<BootstrapState>
get_settings() -> CmdResult<AppSettings>
update_settings(settings: AppSettings) -> CmdResult<AppSettings>
get_themes() -> CmdResult<Vec<ThemeDefinition>>
get_active_theme() -> CmdResult<ThemeDefinition>
get_action_catalog() -> CmdResult<Vec<ActionTypeInfo>>
read_text_file(path: String) -> CmdResult<String>
write_text_file(path: String, content: String) -> CmdResult<()>
```

`BootstrapState`:

```rust
pub struct BootstrapState {
    pub state: StateFile,
    pub settings: AppSettings,
    pub themes: Vec<ThemeDefinition>,
    pub active_theme: ThemeDefinition,
    pub logs: Vec<LogEntry>,
    pub stats: StatsFile,
    pub dirty: bool,
    pub recovery_available: bool,
    pub app_version: String,
    pub trigger_modes: Vec<LabeledKey>,
    pub input_methods: Vec<LabeledKey>,
    pub updater: UpdaterState,
}
```

### 10.2 Profiles and import/export

```rust
create_profile(name: String) -> CmdResult<Profile>
rename_profile(old_name: String, new_name: String) -> CmdResult<Profile>
delete_profile(name: String) -> CmdResult<()>
select_profile(name: String) -> CmdResult<StateFile>
export_profile(profile_name: String) -> CmdResult<ExportResult>
export_macro(profile_name: String, macro_name: String) -> CmdResult<ExportResult>
preview_import(encoded: String) -> CmdResult<ImportPreview>
apply_import(encoded: String) -> CmdResult<ImportResult>
preview_clean_unused_images(profile_name: String) -> CmdResult<CleanPreview>
clean_unused_images(profile_name: String) -> CmdResult<CleanResult>
```

`ExportResult { kind, name, encoded }`.
`ImportPreview { kind, name, macro_count, image_count }`.
`ImportResult { kind, profile_name, macro_names, imported_count }`.
`CleanPreview { unused_count, paths }`.
`CleanResult { removed }`.

Import trust warning is shown by frontend after `preview_import` and before `apply_import`.

### 10.3 Macros and actions

```rust
create_macro(profile_name: String, name: String) -> CmdResult<Macro>
duplicate_macro(profile_name: String, macro_name: String) -> CmdResult<Macro>
delete_macro(profile_name: String, macro_name: String) -> CmdResult<()>
rename_macro(profile_name: String, old_name: String, new_name: String) -> CmdResult<Macro>
update_macro(profile_name: String, macro: Macro) -> CmdResult<Macro>
set_macro_enabled(profile_name: String, macro_name: String, enabled: bool) -> CmdResult<Macro>
reorder_macros(profile_name: String, macro_names: Vec<String>) -> CmdResult<Vec<Macro>>
update_macro_advanced(profile_name: String, macro_name: String, patch: AdvancedTriggerPatch) -> CmdResult<Macro>
clear_trigger_image(profile_name: String, macro_name: String) -> CmdResult<Macro>
normalize_action(action: Action, depth: u32) -> CmdResult<Action>
validate_hotkey(spec: String) -> CmdResult<bool>
save_all() -> CmdResult<SaveResult>
undo() -> CmdResult<StateFile>
redo() -> CmdResult<StateFile>
get_recovery_info() -> CmdResult<RecoveryInfo>
recover_unsaved() -> CmdResult<StateFile>
discard_recovery() -> CmdResult<()>
```

`AdvancedTriggerPatch`:

```rust
pub struct AdvancedTriggerPatch {
    pub mode: String,
    pub match_mode: String,
    pub regex: bool,
    pub fire_once: bool,
    pub template_paths: Vec<String>,
    pub max_cycles: u32,
    pub stop_after_seconds: f64,
    pub action_delay: f64,
    pub hotkey: String,
}
```

`SaveResult { profile_count, active_profile, macro_count }`.

`clear_trigger_image` sets `region = None` and `template_path = ""`, marks dirty, pushes undo, and logs if needed. It does not delete the PNG file, matching Python.

### 10.4 Vision, overlays, visualizer

```rust
list_windows() -> CmdResult<Vec<String>>
list_windows_detailed() -> CmdResult<Vec<WindowInfo>>
list_targets() -> CmdResult<Vec<TargetOption>>
get_target_status(target: String) -> CmdResult<TargetStatus>
get_window_origin(target: String) -> CmdResult<Option<[i32; 2]>>
get_window_client_size(target: String) -> CmdResult<Option<[u32; 2]>>
test_match(profile_name: String, macro_name: String) -> CmdResult<MatchResult>
health_check(profile_name: String, macro_name: String) -> CmdResult<Vec<String>>
pick_window_interactive() -> CmdResult<Option<String>>
pick_point_interactive() -> CmdResult<Option<[i32; 2]>>
pick_region_interactive(profile_name: String, macro_name: String, purpose: RegionPurpose) -> CmdResult<Option<RegionCaptureResult>>
submit_overlay_result(request_id: u64, payload: OverlayPayload) -> CmdResult<()>
add_template_image(profile_name: String, source_path: String) -> CmdResult<String>
set_scan_visualizer(enabled: bool) -> CmdResult<bool>
get_scan_visualizer_enabled() -> CmdResult<bool>
```

`WindowInfo { title, process }`.
`TargetOption { value, label, kind }` where kind is `monitor` or `window`.
`TargetStatus { ok, label, reason }`; labels `target found` / `target not found`.
`RegionPurpose` is `trigger` or `extra_template`.
`RegionCaptureResult { path, rect, window_size, width, height, template_name, updated_macro }`.
`OverlayPayload { kind, x, y, width, height, cancelled }`.

Overlay windows:

- Backend creates borderless fullscreen Tauri window loading `/overlay.html?mode=region|point|window|visualizer`.
- Region/point/window overlays are not click-through. Visualizer overlay is click-through and transparent.
- Overlay JS calls `submit_overlay_result` for pickers. Backend completes the pending command via oneshot channel.
- `pick_region_interactive` grabs the screen, crops, saves PNG, updates trigger or appends extra template path, and returns result.

### 10.5 Runner and hotkeys

```rust
prepare_start_all(profile_name: String) -> CmdResult<StartAllPlan>
start_macro(profile_name: String, macro_name: String) -> CmdResult<RunnerSnapshot>
stop_macro(profile_name: String, macro_name: String) -> CmdResult<RunnerSnapshot>
toggle_macro(profile_name: String, macro_name: String) -> CmdResult<RunnerSnapshot>
run_once(profile_name: String, macro_name: String) -> CmdResult<RunnerSnapshot>
start_all(profile_name: String, proceed_with_issues: bool) -> CmdResult<StartAllResult>
stop_all() -> CmdResult<RunnerSnapshot>
set_pause_all(paused: bool) -> CmdResult<RunnerSnapshot>
toggle_pause_all() -> CmdResult<RunnerSnapshot>
get_runner_snapshot() -> CmdResult<RunnerSnapshot>
```

`StartAllPlan { blocked: Vec<BlockedMacro>, runnable: Vec<String>, health_issues: Vec<String> }`.
`BlockedMacro { macro_name, reason }`.
`StartAllResult { started, enabled_count, snapshot }`.
`RunnerSnapshot { paused, workers: Vec<WorkerStatus> }`.
`WorkerStatus { profile_name, macro_name, state, cooldown_remaining, cooldown_until_ms, running_actions, last_run }`.

`start_macro`, `toggle_macro`, and `run_once` return `ApiError::Blocked { message: reason }` when target is missing. `start_all` returns `ApiError::NeedsConfirmation { issues }` when `proceed_with_issues` is false and issues exist.

### 10.6 Stats, logs, window, updater

```rust
get_stats(profile_name: String) -> CmdResult<Vec<MacroStatsRow>>
reset_stats(profile_name: String) -> CmdResult<()>
get_log_entries() -> CmdResult<Vec<LogEntry>>
clear_log() -> CmdResult<()>
save_log(path: String) -> CmdResult<()>
window_minimize() -> CmdResult<()>
window_toggle_maximize() -> CmdResult<bool>
request_close() -> CmdResult<()>
resolve_close(action: CloseAction) -> CmdResult<()>
get_updater_state() -> CmdResult<UpdaterState>
start_update() -> CmdResult<UpdaterState>
skip_update() -> CmdResult<()>
```

`MacroStatsRow { macro_name, runs, successes, failures, total_seconds, avg_seconds, last_run }`.
`CloseAction` is `save`, `discard`, or `cancel`.

### 10.7 Event payloads

All events use `app.emit(event_name, payload)`.

| Event | Payload |
|---|---|
| `log-entry` | `LogEntry { seq, timestamp, level, message, line, macro_name }` |
| `macro-state-changed` | `MacroStateEvent { profile_name, macro_name, state, cooldown_remaining, cooldown_until_ms, running_actions, last_run, timestamp }` |
| `macro-run-recorded` | `MacroRunEvent { profile_name, macro_name, ok, seconds, last_run, stats: MacroStats }` |
| `runner-paused` | `{ paused: bool }` |
| `profiles-changed` | `AppSnapshot { state: StateFile, dirty: bool, active_profile: String }` |
| `settings-changed` | `AppSettings` |
| `theme-changed` | `ThemeDefinition` |
| `visualizer-frames` | `VisualizerFrames { enabled: bool, frames: Vec<VisualizerFrame> }` |
| `app-close-requested` | `{ dirty: bool }` |
| `recovery-changed` | `{ available: bool }` |
| `updater-state` | `UpdaterState` |

`LogLevel` serializes as `info`, `success`, `warning`, `error`.
`RunnerState` serializes as `off`, `on`, `run`, `cd`.

## 11. UI design contract

### 11.1 Global visual rules

- Zero rounded corners everywhere: `border-radius: 0` on every window, panel, button, input, select, dropdown, tab, scrollbar, table cell, badge, tooltip, modal, and overlay.
- Zero gradients. Every surface uses a flat solid CSS variable and `1px solid var(--border-color)` where bordered.
- No hardcoded colors in component CSS. Only `tokens.css` may contain literal hex values, and only as fallback documentation; active colors are applied from Rust theme data.
- Fonts: `Segoe UI` for UI, `Consolas` for console, logs, and code-like values.
- Crisp inline SVG icons only, `14px` to `16px`, `stroke="currentColor"`, no Unicode or ASCII glyph buttons such as `+`, `x`, arrows, gear, play, stop, or folder.
- Use `src/icons.ts` with Lucide path definitions. Icons inherit color from the active theme.
- Custom titlebar uses `decorations: false` and `data-tauri-drag-region`.
- Tauri window: default `1280x840`, minimum `1180x760`, resizable, centered, title `Mimic` (the UI shows the backend version).

### 11.2 Layout hierarchy

1. Custom titlebar, height 36px:
   - Left: app icon, `Mimic` plus the backend version, global triggers `App Settings`, `Run Stats`, `Health Check`, `Show Scan Visualizer` / `Hide Scan Visualizer`.
   - Right: minimize, maximize/restore, close icon buttons.
2. Workspace split:
   - Left sidebar default 28% width, resizable via a draggable splitter, minimum 240px.
   - Right main workspace 72% width.
3. Sidebar:
   - Profile bar: compact profile select, icon buttons `New`, `Rename`, `Delete`, and a single `Import / Export` dropdown menu with `Import Base64`, `Import .txt`, `Export Profile`, `Export Macro`, `Clean Unused Images`.
   - Macro queue table with columns `Enable`, `State`, `Macro Name`, `Hotkey`, `Last Run`, `Mode`. Columns are resizable and widths persist in local storage.
   - Macro micro-toolbar above table: `New Macro`, `Duplicate`, `Delete`, `Save All`.
   - Pinned footer at bottom: `Start All`, `Stop All`, `Pause All`.
4. Right workspace:
   - Sticky macro header: macro name input, trigger type select, live status badge (`OFF` / `ON` / `RUN` / `CD`), `Start Macro` / `Stop Macro`, `Run Once`.
   - Configuration 2-column grid:
     - Left card `Detection & Target`: scan target select, `Refresh`, `Pick...`, target status badge, input method select, confidence percent input, `Scan entire target` checkbox, `Save Region` / `Clear`, plus dynamic fields for text modes (`Text to find`) and delay mode (`Preset delay`), timing fields `Cooldown (s)` and `Loop delay (s)`, plus `Test Match` action.
     - Right card `Template Preview & Timing`: template preview box with image, `WxHpx`, filename, blank states `No image saved` / `Preview unavailable`; `Loop continuously` checkbox; `Advanced Trigger...` button.
   - `Actions` panel: toolbar `Add`, `Edit`, `Remove`, `Up`, `Down`, `Dup`, `Copy`, `Paste`; indexed step list `1 | Press Key | Press key 'p'` with action color tokens and alternating row backgrounds. Double-click edits, Delete removes.
   - Docked collapsible bottom `Console`: level filter, find input, `Save Log...`, `Clear`, monospace output. Default open height about 180px.

All original controls remain accessible:

- `Run Once`, `Test Match`, `Health Check`, `Show/Hide Scan Visualizer`, `App Settings`, `Run Stats` are in titlebar, macro header, or detection card.
- Text and delay trigger fields appear conditionally exactly like Python.
- Advanced Trigger dialog keeps extra templates, match mode, regex, fire-once, max cycles, stop minutes, action delay, macro hotkey.

### 11.3 Dialogs and modals

All modals are custom DOM overlays with `border-radius: 0`, flat fills, 1px borders, themed via CSS variables, focus trap, Escape cancel, Enter confirm where appropriate.

Dialogs to implement:

- App Settings: all 13 settings fields with exact labels/defaults; theme select lists 12 themes; Save/Cancel.
- Action Editor: all 17 action types, nested condition branches with depth limit 3, point picker, macro image scan fields, validation errors.
- Advanced Trigger: all 11 rows from Python dialog.
- Test Match preview: MATCH / NO MATCH, confidence percent, match center, error, template and crop images.
- Health Check: issue count, issue list, healthy message.
- Run Statistics: macro rows, Refresh, Reset Stats, Close.
- Window Picker: filter, Refresh, Pick on Screen, process-name checkbox, detailed list, Use Selected, Cancel.
- Import/Export: Base64 paste import, trust warning, export string, copy, save to file.
- Updater: status, progress, current/latest version line, Skip/Update.
- Confirmation/prompt dialogs for new/rename profile/macro, delete profile/macro, delete unused images, unsaved changes, recover unsaved changes, reset stats, hotkey validation errors.

### 11.4 UI state and event wiring

- Bootstrap loads `get_bootstrap_state`, applies theme variables, renders sidebar/table/editor/console.
- Listen to all events in section 10.7.
- Frontend polls `get_target_status` every `1000 ms` for the selected macro target.
- Frontend polls `get_runner_snapshot` every `250 ms` only as a fallback; `macro-state-changed` events update rows immediately.
- Table row click selects macro; On column click toggles enabled; double-click toggles macro run; drag reorder calls `reorder_macros`.
- Form changes call `update_macro` debounced or on change; Save All calls `save_all`.
- Profile switch calls `select_profile`.
- Import flow: `preview_import`, show trust warning, then `apply_import`.
- Export flow: `export_profile` / `export_macro`, open Export dialog.
- Clean unused images: `preview_clean_unused_images`, confirm, then `clean_unused_images`.
- Console filter is client-side over log entries; Save Log writes all entries via `save_log`.
- Theme select in settings updates theme immediately and calls `update_settings`.

## 12. Error handling and code discipline

- Rust 2024 edition, `rust-version = "1.85"`.
- No `.unwrap()` or `.expect()` in production paths. Use `thiserror` for `AppError`, `anyhow` for internal helpers, and `?` propagation.
- Tests may use `expect` only in test modules.
- Add `#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]` in `lib.rs`.
- Never use em dashes in UI strings, docs, comments, or table placeholders. Use plain hyphen. Add a Rust test scanning `src/` and `src-tauri/src/` for U+2014.
- Use `// PORT NOTE:` comments where ownership, Tauri IPC, or Win32 safety requires restructuring Python logic.
- Preserve exact user-facing strings from Python where listed in audit, especially validation messages, dialog titles, log messages, and action summaries.
- No Python or OpenCV runtime dependency in the new application.
- Keep unsafe Win32 blocks small and documented. Wrap GDI handles in RAII structs with `Drop`.

## 13. Testing and verification plan

Rust unit/integration tests to port or add:

- Model round trips, defaults, unknown trigger key filtering, legacy trigger dict, `all_templates` dedupe, action summaries, image path collection.
- Storage: save/load, missing file, corrupt backup and recovery, empty profiles, invalid active profile, legacy `macros.json` migration, atomic write.
- Import/export: pinned payload keys, round trip, raw JSON, uncompressed Base64, legacy `UMC1:`, image materialization, nested condition image remap, extra template remap fix, unique naming.
- Settings defaults, override merge, corrupt fallback, extra key preservation.
- Themes: all 12 names, all 33 tokens, exact values, fallback to default.
- Stats: record/flush/reload, clamp, corrupt tolerance, debounce, reset, rename/merge, forget, thread safety.
- Conditions and variables: substitution, escaping, condition normalization, branch selection, depth limit, action list stop.
- Webhook: color parsing, payload building, omission, substitution, error reason no URL leak.
- Window targets: classification, monitor naming, labels, self filtering, missing target, region scaling, legacy defaults.
- Matcher: same-scale match, 1.1x/0.9x recovery, multi-scale flag, coarse path, best score across scales.
- Hotkey parser: modifiers, specials, invalid specs, rising-edge logic.
- Log classification word lists.
- No em dash test.

Commands:

```powershell
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
npm run build
cargo tauri build
```

Manual Windows checks:

- Launch against existing `data/` and verify `Limbus Company v2` loads with 12 macros and `window_size [1280, 720]`.
- Verify theme switch changes every surface with no hardcoded colors.
- Verify all 12 themes, all dialogs, all trigger modes, all 7 input methods, all 17 action types, nested conditions, import/export, clean unused images, stats, hotkeys, scan visualizer, Test Match, health check, recovery, single instance, and updater.

## 14. Local git plan

Never run `git push`. All commits stay local.

Logical commits:

1. `docs(porting): add Tauri v2 migration contract`
2. `chore(scaffold): initialize Tauri v2 Windows project and shared IPC types`
3. `feat(storage): port profiles, settings, themes, stats, and import export`
4. `feat(vision): port Win32 capture, template matching, OCR, and visualizer`
5. `feat(runner): port macro runner, input dispatch, hotkeys, and updater`
6. `feat(ui): build sharp-edged workspace with dynamic themes`
7. `docs(agents): document Tauri v2 architecture and verification`
8. `ci(workflows): add Windows Tauri build and release pipeline`

Parallel Phase 2/3 subagents must work in separate local git worktrees created from the scaffold baseline and commit in their worktree. The main thread cherry-picks each grouped commit onto `main` in order, resolves any shared registration conflicts, and runs `cargo check` after every commit.

## 15. Phase 2 and 3 subagent assignments

Phase 2:

- Scaffold: create Tauri v2 project, Vite frontend shell, all shared models/IPC/events, command stubs, and baseline commit.
- Storage subagent: `storage/`, `models/settings.rs`, `models/theme.rs`, `models/stats.rs`, `commands/app.rs`, `commands/profiles.rs`, `commands/stats.rs`, `commands/logs.rs`, `logging.rs`, `paths.rs`. Implements profile/macro persistence, recovery, import/export, themes, settings, stats, logs, clean unused images.
- Vision subagent: `vision/`, `commands/vision.rs`. Implements Win32 enumeration, DPI, capture, PrintWindow, BitBlt, matcher, OCR, Test Match, health check, region/point/window pickers, scan visualizer.
- Runner subagent: `input/`, `runner/`, `commands/runner.rs`, `commands/updater.rs`. Implements input dispatchers, macro runner, conditions, system actions, webhooks, hotkeys, runner manager, updater.

Phase 3:

- Frontend subagent: `src/` UI, all dialogs, theme application, SVG icons, console, table, editor, overlay pages.
- Repo hygiene subagent: update `AGENTS.md`, `.github/workflows/ci.yml`, `.github/workflows/build-windows.yml`, and README build notes.
- Verification subagent: run formatting, clippy, tests, frontend build, Tauri build, fix failures, confirm `git status` clean and no push.

## 16. Decisions requiring approval

1. Python source retention: keep the existing Python implementation in place as a parity reference during Phases 2 and 3, unless you approve removing it after parity verification.
2. Updater scope: include the existing source `git pull --ff-only` and exe zip-swap updater behavior in the Tauri app. If you want Tauri's built-in updater instead, say so before Phase 2.
3. Intentional bug fixes: Full Monitor negative-origin coordinates, visualizer monitor origin, region snipper virtual-screen origin, and extra-template import remapping are fixed in Rust. All other Python quirks are preserved unless explicitly called out.
4. Theme switching: Tauri applies theme changes immediately instead of showing the Python restart prompt.
