# AGENTS.md

Guidance for agents working in this repo.

## What this is

Mimic is a Windows-only desktop app (Python 3.10+, Tkinter) for screen-detection macros. Entry point is `main.py`, which starts the single Tk app in `mimic/app.py`.

## Verification

```powershell
python -m pytest          # tests/ covers models, paths, storage, settings, importexport
python -m ruff check .    # lint (E501 ignored for legacy code — do not add long lines)
```

CI (`.github/workflows/ci.yml`) runs both on every push/PR. The pure-logic modules are unit-tested; the Tk UI and worker threads are not — changes there still mean running the app on Windows and exercising the affected screens manually.

## Running

```powershell
pip install -r requirements.txt
python main.py
```

- Single-instance lock on localhost port **48765**: a second `python main.py` just pops "Mimic is already running" and exits. If launches silently no-op, a stale instance is holding the port.
- Text triggers (OCR) need Tesseract on `PATH` (optional; everything else runs without it).

## Architecture notes

- `mimic/` is a flat package. `app.py` composes `MacroApp` from UI mixins that live in `profiles_ui.py`, `macro_list.py`, `macro_form.py`, `actions_ui.py`, `log_console.py` (all mixins share the `MacroApp` instance via `self.*`), plus `ui_common.py`. The README "Project layout" section is accurate and current.
- Pure logic that tests cover lives outside the UI: `actions_logic.py` (condition evaluation, `{variable}` substitution), `stats.py` (run counters, `data/stats.json`), `logs.py` (rotating file logging, `data/logs/mimic.log`).
- Macro execution runs on **daemon worker threads** (`worker.py`, `capture.py`, `hotkeys.py`). Worker threads must never touch Tk directly — marshal UI updates through `widget.after(0, ...)` (see existing call sites in the UI mixins).
- Runtime data lives in `data/` next to `main.py` (profiles, settings, recovery, stats, logs, captured images), resolved by `mimic/paths.py` via `BASE_DIR`. It's git-ignored user state — never commit it.
- Profile/macro import-export is a `MIMIC1:` prefix + Base64(zlib(JSON)) string (`importexport.py`). Its payload keys are pinned by `test_export_schema_is_pinned` — bump `FORMAT_VERSION` and keep the old shape readable if you change it. `storage.py` still migrates the legacy `UMC1:`/`macros.json` formats — don't break that path.
- New action types must be added in three places: `models.py` (`ACTION_INFO` + `summary()`), `worker.py` execution, and `dialogs.py` editor. Image paths inside action params (including nested condition branches) must be collected in `models.iter_image_paths` and remapped in `importexport.materialize_macros` or they silently drop out of exports.
- Scan targets: "Full Monitor", "Default Monitor", "Monitor N" (monitors are stable stored names, display labels add resolution) or a window title. `capture.py` owns target semantics: `is_monitor_target`/`is_window_target`, self-window filtering (`filter_own_windows`/`is_own_window` — Mimic never scans or lists itself), and window-missing ⇒ no scan (no monitor fallback). `worker.check_target_ready(trigger)` returns None or a user-readable reason; app.py prompts before starting and hotkeys log non-blockingly.
- `mimic/updater.py` runs before the app on every start (themed update window; source = `git pull --ff-only` with `v{version}-{sha}` labels, exe = release download/swap). It must never block or crash startup — failures degrade to skip. `MIMIC_SKIP_UPDATER=1` bypasses it.

## Git gotchas

- `.gitignore` excludes **all `*.png`/`*.jpg`/etc. repo-wide**, with exceptions only for `docs/**/*.png` and `assets/logo.*`. New committed images (icons, screenshots) need a `!` exception line or `git add -f`.
- `assets/` is ignored except for the three logo files.

## Commits

- Commit locally, in logical groups (one feature/fix per commit, not everything in one blob). Commit as you go after each completed unit of work.
- **Never push** — not `git push`, not force-push, no branch creation upstream — unless the user explicitly says to. Local commits only, by default.
- Do not amend or rewrite commits the user made themselves.

## Conventions

- **Never use em dashes** in UI strings, docs, comments, or table placeholders. Use periods, commas, or a plain hyphen for empty-cell placeholders (" - "). Enforced by `test_no_em_dashes_anywhere_in_the_package`.

## Build / release

- Releases are Nuitka onefile builds on `windows-latest`, triggered only by pushing a `v*` tag (`.github/workflows/build-windows.yml`). Local build command is in the README.
- The version source of truth is `mimic/version.py` (`__version__`); the README's version badge is updated manually and can lag. Bump `version.py` when tagging.
