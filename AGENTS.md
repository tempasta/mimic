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

- `mimic/` is a flat package; module names in the README's "Project layout" are accurate and current.
- Macro execution runs on **daemon worker threads** (`worker.py`, `capture.py`, `hotkeys.py`). Worker threads must never touch Tk directly — marshal UI updates through `widget.after(0, ...)` (see existing call sites in `app.py`).
- Runtime data lives in `data/` next to `main.py` (profiles, settings, recovery, captured images), resolved by `mimic/paths.py` via `BASE_DIR`. It's git-ignored user state — never commit it.
- Profile/macro import-export is a `MIMIC1:` prefix + Base64(zlib(JSON)) string (`importexport.py`). `storage.py` still migrates the legacy `UMC1:`/`macros.json` formats — don't break that path.

## Git gotchas

- `.gitignore` excludes **all `*.png`/`*.jpg`/etc. repo-wide**, with exceptions only for `docs/**/*.png` and `assets/logo.*`. New committed images (icons, screenshots) need a `!` exception line or `git add -f`.
- `assets/` is ignored except for the three logo files.

## Commits

- Commit locally, in logical groups (one feature/fix per commit, not everything in one blob). Commit as you go after each completed unit of work.
- **Never push** — not `git push`, not force-push, no branch creation upstream — unless the user explicitly says to. Local commits only, by default.
- Do not amend or rewrite commits the user made themselves.

## Build / release

- Releases are Nuitka onefile builds on `windows-latest`, triggered only by pushing a `v*` tag (`.github/workflows/build-windows.yml`). Local build command is in the README.
- The version source of truth is `mimic/version.py` (`__version__`); the README's version badge is updated manually and can lag. Bump `version.py` when tagging.
