# AGENTS.md

Guidance for agents working in this repo.

## What this is

Mimic is a Windows-only desktop app for screen-detection macros. The app is a Tauri v2 shell with a Rust 2024 backend in `src-tauri/` and a Vanilla TypeScript + Vite frontend in `src/`. It is the port of the Python/Tkinter implementation under `mimic/` (entry point `main.py`), which stays in the repository as the parity reference until its removal is approved. `PORTING.md` is the migration contract and the authoritative source for storage schemas, Win32 behavior, IPC, themes, and UI layout.

## Verification

Run `npm run build` before the Cargo commands because `tauri-build` expects the frontend output in `dist/`.

```powershell
npm run build
cd src-tauri
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cd ..
npm run tauri build    # release NSIS installer and exe
```

CI (`.github/workflows/ci.yml`) runs `npm ci`, `npm run build`, `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, and `cargo test` on `windows-latest` for every push to `main` and every pull request. Rust tests cover pure logic (models, storage, import/export, settings, themes, stats, conditions, targets, matcher, hotkeys, logs). Win32 capture, input dispatch, Tauri IPC, and the webview UI are not unit-tested, so changes there still mean running the app on Windows and exercising the affected screens manually.

## Running

```powershell
npm install
npm run tauri dev
```

`npm run tauri dev` (or `cargo tauri dev` in `src-tauri`) starts Vite on port 1420 and launches the Tauri window.

- Runtime data lives in `data/` next to the repo in debug builds (parent of `src-tauri`) and next to the executable in release builds. It is git-ignored user state: never commit it. `MIMIC_DATA_DIR` points at a different `data/` directory for tests and automation.
- Single-instance lock on localhost port **48765**: a second launch reports `Mimic is already running.` and exits. If launches silently no-op, a stale instance is holding the port.
- Text triggers (OCR) invoke the optional `tesseract` CLI from `PATH`; everything else runs without it. There is no OpenCV, Python runtime, or Tesseract DLL dependency.
- The updater runs on every start: source builds fast-forward with `git pull --ff-only`, release builds download the latest `Mimic-<tag>-windows.zip` release asset and swap the executable. It never blocks or crashes startup; failures degrade to skip. `MIMIC_SKIP_UPDATER=1` bypasses it.

## Architecture notes

- Rust modules in `src-tauri/src/`: `models` (profiles, macros, triggers, actions, settings, themes, stats, IPC structs), `storage` (atomic JSON stores, recovery, assets, import/export, legacy `macros.json` migration), `vision` (targets, DPI, capture, matcher, OCR, visualizer, overlays), `input` (SendInput, background messages, shift-window input), `runner` (worker loop, actions, conditions, system actions, webhooks, hotkeys, updater), and `commands` (Tauri IPC), plus `app_state`, `paths`, `logging`, and `error`. Keep the layout in `PORTING.md` section 5.2.
- IPC: commands use `#[tauri::command(rename_all = "snake_case")]`, every fallible command returns `CmdResult<T> = Result<T, ApiError>` (`{ code, message, issues? }`), and state mutations emit events (`log-entry`, `macro-state-changed`, `macro-run-recorded`, `profiles-changed`, `settings-changed`, `theme-changed`, `visualizer-frames`, `app-close-requested`, `recovery-changed`, `updater-state`). Keep `src/types.ts` and `src-tauri/src/models/ipc.rs` in sync.
- Frontend: Vanilla TypeScript + Vite in `src/`, no UI framework. Styles use flat zero-radius surfaces, no gradients, and only CSS variables from `src/styles/tokens.css` and Rust theme tokens (12 themes, 33 tokens each). Component CSS must not hardcode colors. Icons are crisp inline SVGs from `src/icons.ts`, not glyph buttons. The custom titlebar uses `decorations: false` and `data-tauri-drag-region`.
- Threading: the Tauri UI thread must never block on capture, matching, OCR, input dispatch, webhooks, file I/O, or updater network calls. Blocking commands are async and use `tauri::async_runtime::spawn_blocking`. Each active macro runs on a managed `std::thread` with stop and pause flags; hotkeys poll `GetAsyncKeyState` on a dedicated thread; callbacks emit events instead of touching webview APIs directly.
- Data compatibility: existing `data/profiles.json`, `recovery.json`, `settings.json`, `stats.json`, `assets/`, and `logs/` must load without migration. All JSON writes are UTF-8, 2-space indent, atomic `.tmp` write then replace. Open enum fields stay strings so unknown legacy values survive. Image paths are relative to `BASE_DIR` with forward slashes; any new action type or nested condition branch must be covered by image path collection and import/export remapping.
- Import/export: `MIMIC1:` prefix + Base64(zlib level 9 compressed compact JSON). Payload keys are pinned; bumping the format version must keep old shapes readable. Legacy `UMC1:`, raw JSON, uncompressed Base64, `macros.json`, and `macro_assets/` paths still load.
- Scan targets: `Full Monitor`, `Default Monitor`, `Monitor N` (stable stored names; display labels add `WxH`) or a window title / `proc:<process.exe>`. Mimic never scans, lists, or picks its own windows. A missing window target returns no scan, never a monitor fallback.
- Error discipline: Rust 2024, no `.unwrap()` or `.expect()` in production paths (denied by the clippy attributes in `lib.rs`), `thiserror` for `AppError`, `anyhow` for internal helpers, and `PORT NOTE:` comments where Win32 or Tauri IPC requires restructuring Python logic. Preserve exact user-facing strings from Python.

## Git gotchas

- `.gitignore` excludes **all `*.png`/`*.jpg`/etc. repo-wide**, with exceptions for `docs/**/*.png` and `src-tauri/icons/*.png`. New committed images (icons, screenshots) need a `!` exception line or `git add -f`.
- `assets/` is ignored except for the three logo files.
- `data/`, `dist/`, `node_modules/`, and `src-tauri/target/` are ignored build and runtime output.

## Commits

- Commit locally, in logical groups (one feature/fix per commit, not everything in one blob). Commit as you go after each completed unit of work.
- **Never push** - not `git push`, not force-push, no branch creation upstream - unless the user explicitly says to. Local commits only, by default.
- Do not amend or rewrite commits the user made themselves.

## Conventions

- **Never use em dashes** in UI strings, docs, comments, or table placeholders. Use periods, commas, or a plain hyphen for empty-cell placeholders (" - "). The Python package test `test_no_em_dashes_anywhere_in_the_package` and the Rust/frontend tests scan for U+2014; keep both trees clean.

## Build / release

- Releases are Tauri v2 NSIS bundles built on `windows-latest`, triggered by pushing a `v*` tag (`.github/workflows/build-windows.yml`, also manual dispatch). The workflow uploads the NSIS installer, the standalone exe, and `Mimic-<tag>-windows.zip` for the updater, and attaches them to the GitHub release.
- The version source of truth is `mimic/version.py` (`__version__`), still present as the parity reference. Keep `package.json`, `src-tauri/Cargo.toml`, and `src-tauri/tauri.conf.json` in sync with it when bumping. The README version badge is updated manually and can lag.
