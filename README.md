<div align="center">

<img src="assets/logo.svg" width="104" alt="Mimic logo">

# Mimic

### Screen-detection macros for Windows, without writing code.

Mimic watches part of your screen for an image or some text. When that thing shows up, it clicks, types, and waits the way you told it to. Set it up once and let it run.

**[Install](#install)** &nbsp;·&nbsp;
**[How to use it](#how-to-use-it)** &nbsp;·&nbsp;
**[What's inside](#whats-inside)** &nbsp;·&nbsp;
**[Requirements](#requirements)** &nbsp;·&nbsp;
**[Build](#build-a-windows-installer)** &nbsp;·&nbsp;
**[License](#license)**

<p>
  <img alt="Version" src="https://img.shields.io/badge/VERSION-v1.3.0-2f4f7f?style=for-the-badge&labelColor=1a2029">
  <a href="https://github.com/tempasta/mimic/stargazers"><img alt="Stars" src="https://img.shields.io/github/stars/tempasta/mimic?style=for-the-badge&label=STARS&labelColor=1a2029&color=3a5f94"></a>
  <a href="https://github.com/tempasta/mimic/commits/main"><img alt="Last commit" src="https://img.shields.io/github/last-commit/tempasta/mimic?style=for-the-badge&label=LAST%20COMMIT&labelColor=1a2029&color=2f4f6e"></a>
  <a href="LICENSE"><img alt="License" src="https://img.shields.io/badge/LICENSE-MIT-2f4f7f?style=for-the-badge&labelColor=1a2029"></a>
</p>
<p>
  <img alt="Windows" src="https://img.shields.io/badge/WINDOWS%2010%20%2F%2011-2f4f7f?style=for-the-badge&logo=windows&logoColor=dce1e9">
  <img alt="Tauri" src="https://img.shields.io/badge/TAURI%20v2-3a5f94?style=for-the-badge&logo=tauri&logoColor=dce1e9">
  <img alt="Rust" src="https://img.shields.io/badge/RUST%202024-2f4f6e?style=for-the-badge&logo=rust&logoColor=dce1e9">
  <img alt="TypeScript" src="https://img.shields.io/badge/UI-VANILLA%20TS%20%2B%20VITE-3f5f8f?style=for-the-badge&logo=typescript&logoColor=dce1e9">
</p>

<img src="docs/images/main-window.png" alt="The Mimic main window: profiles and the macro list on the left, trigger settings on the right, and the execution log below" width="760">

</div>

> [!TIP]
> If you are not sure your region is right, hit **Test Match**. It shows the best confidence score, where it matched, and a cropped preview of what Mimic found. That is usually faster than arming the macro and waiting.

> [!NOTE]
> Everything stays on your machine. Profiles, settings, captured images and the crash-recovery file all live in a `data/` folder next to the app. Nothing gets uploaded.

## What it does

Mimic is built around three simple pieces.

- **A trigger** tells it when to act. That can be a template image, some text it reads with OCR, or a plain delay.
- **An action sequence** tells it what to do. Clicks, key presses, typed text, waits, and a few timing helpers.
- **An input method** tells it how to send those actions. Some apps accept normal hardware input, some prefer background messages, and some need a little persuasion. You can change methods per macro.

You can point a macro at the whole monitor, at one window, or at just the region you captured. Profiles keep separate sets of macros and images, so one for a game and one for a workflow do not get in each other's way.

Mimic is a Tauri v2 desktop app: a Rust 2024 backend handles capture, matching, input, storage and the macro runner, and a Vanilla TypeScript + Vite frontend renders the sharp-edged workspace. It needs no Python, OpenCV or Tesseract DLL to run.

## A look at it

The screenshots below show the previous Python interface. The Tauri build keeps every feature and reorganizes the layout into a custom titlebar, a left sidebar, a two-column configuration workspace, and a docked console.

<table align="center">
<tr><td align="center">
  <img src="docs/images/trigger-config.png" alt="Trigger configuration with detection mode, region, confidence and polling" width="520"><br>
  <b>Trigger setup.</b> Pick image, text or delay, then choose where Mimic should look.
</td></tr>
<tr><td align="center">
  <img src="docs/images/actions-editor.png" alt="The action editor with a list of mouse and keyboard steps" width="311"><br>
  <b>Action editor.</b> Every step sits in a list you can read and reorder.
</td></tr>
<tr><td align="center">
  <img src="docs/images/input-methods.png" alt="The input method dropdown with all available options" width="266"><br>
  <b>Input methods.</b> Switch methods without rebuilding the macro.
</td></tr>
<tr><td align="center">
  <img src="docs/images/profiles.png" alt="The profile panel and macro list" width="296"><br>
  <b>Profiles.</b> One set of macros and images per profile.
</td></tr>
<tr><td align="center">
  <img src="docs/images/scan-overlay.png" alt="The scan visualizer drawing each macro's scan area over a game window" width="520"><br>
  <b>Scan visualizer.</b> Running macros glow green, cooldowns turn yellow, idle ones stay gray.
</td></tr>
<tr><td align="center">
  <img src="docs/images/import-export.png" alt="The export dialog with a Base64 string" width="520"><br>
  <b>Export.</b> A profile or a single macro packs into one Base64 string.
</td></tr>
<tr><td align="center">
  <img src="docs/images/execution-log.png" alt="The execution log showing trigger hits, actions and cooldowns" width="520"><br>
  <b>Execution log.</b> Every hit, action and cooldown ends up here.
</td></tr>
</table>

## Install

Download the NSIS installer from the [releases page](https://github.com/tempasta/mimic/releases) and run it. Mimic is Windows-only and installs per user.

To run from source you need [Rust](https://rustup.rs/) stable (1.85 or newer for the 2024 edition) and [Node.js](https://nodejs.org/) 20 or newer (22 recommended), plus the [WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/) that ships with Windows 11 and current Windows 10:

```powershell
git clone https://github.com/tempasta/mimic.git
cd mimic
npm install
npm run tauri dev
```

`npm run tauri dev` starts the Vite dev server and launches the desktop window. You can also run `cargo tauri dev` from `src-tauri`.

Text triggers need Tesseract OCR. It is optional for everything else. Install the [UB-Mannheim build](https://github.com/UB-Mannheim/tesseract/wiki) and make sure `tesseract` is on your `PATH`. Mimic runs the CLI, so there is no Tesseract DLL dependency.

On first launch Mimic creates a `data` folder next to the app:

```text
data/
  profiles.json        # your profiles and macros
  settings.json        # hotkeys, autosave, matching and macro defaults
  recovery.json        # unsaved-edit snapshot for crash recovery
  stats.json           # per-macro run statistics (shown in the Run Stats dialog)
  logs/mimic.log       # rotating diagnostic log
  assets/<profile>/    # captured template images
```

In a debug build the folder sits at the repository root (parent of `src-tauri`); in a release build it sits next to the executable. Set `MIMIC_DATA_DIR` to point at a different `data` folder for tests or automation.

To update a source checkout later, pull the new code and reinstall the frontend packages:

```powershell
git pull
npm install
```

Your `data/` folder is left alone, so profiles and settings come with you. Existing `data/` folders from the Python version, including `macros.json`, `macro_assets/` and `UMC1:` exports, load without migration or manual editing.

## How to use it

1. Pick a profile in the sidebar profile bar, or use **New** to make one.
2. Press **New Macro** in the macro toolbar.
3. Choose a trigger in the macro header:
   - **image**: choose the scan target, then press **Save Region** and drag a box around the thing you want to detect.
   - **text**: type the text Tesseract should look for in **Text to find**.
   - **delay**: set **Preset delay**.
4. Add steps with **Add** in the Actions panel. Double-click any step to edit it; use **Up**, **Down**, **Dup**, **Copy** and **Paste** to rearrange them.
5. Choose the window to scan, or leave it on *Full Monitor*. **Pick...** lets you click a window or target one by process name.
6. Press **Test Match** to check the trigger, then **Run Once** or **Start Macro** (or double-click the macro in the table) to arm it.
7. Open **Advanced Trigger...** when you need multiple templates, regex, fire-once, hotkeys or stop conditions. **Health Check**, **Run Stats** and **Show Scan Visualizer** live in the titlebar and are worth using before a long session. **Save All** writes your profiles.

**Start All**, **Stop All** and **Pause All** sit at the bottom of the sidebar. The docked console tells you what happened.

## What's inside

### Triggers

<details>
<summary><b>Image, text or delay, scanned where you choose</b></summary>
<br>

A macro can start when a template image appears, when OCR finds some text, or after a fixed delay. Scans can cover the whole monitor, one target window, or only the region you saved. Confidence and polling are set per macro, and you can re-pick a captured region whenever you need to.

</details>

### Actions

<details>
<summary><b>A readable list of mouse, keyboard and timing steps</b></summary>
<br>

Actions are kept in a list: mouse moves, clicks, button holds, key presses, typed text, and waits. The macro's own image can be used as a click target, with optional offsets, so the click follows the button around the screen. There is also retry-until-found with a timeout, wait-after-action, and random delays. Steps can be reordered, duplicated, copied, pasted, removed, and undone.

</details>

### Input methods

<details>
<summary><b>Seven ways to send input, picked per macro</b></summary>
<br>

| Method | What it does |
| --- | --- |
| `sendmessage_activate` | Activates the target, then posts messages to it |
| `shift_window_activate` | Moves the window under your real cursor, spoof-activates it, then restores its position |
| `postmessage_child` | Posts to a child window without taking focus |
| `focus_restore_sendinput` | Focuses the target, sends hardware input, then restores your previous focus |
| `sendinput` | Real hardware input through SendInput |
| `postmessage` | Background window messages, no activation |
| `pyautogui` | Compatibility Mode: SendInput with a failsafe corner check, move duration and click intervals, implemented natively |

Some games only listen to one of these. You can switch without rebuilding the macro.

</details>

### Shift-window activation

<details>
<summary><b>Click a background window without stealing the pointer</b></summary>
<br>

This method moves the target window under your real cursor before posting the click, spoof-activates it the same way `sendmessage_activate` does, and then puts the saved window rectangle back when the action sequence finishes. The cursor stays where it is, and your foreground window keeps focus. It also handles the `NCHITTEST`, `SETCURSOR` and `MOUSEACTIVATE` details that make spoof activation behave like a real click.

</details>

### Profiles

<details>
<summary><b>Keep one profile per game or workflow</b></summary>
<br>

Every profile has its own macros and its own folder of captured images. Use the dropdown to switch between them, and the buttons next to it to create, rename or delete one. Names can contain spaces and special characters.

</details>

### Scan visualizer

<details>
<summary><b>See what Mimic is actually looking at</b></summary>
<br>

The scan visualizer draws each macro's scan area over your screen. Running macros glow green, cooldowns turn yellow, and idle ones stay gray. Regions for window-targeted macros are translated into screen space and scaled as the window changes. Delay triggers are left out so the overlay stays readable.

</details>

### Window-relative macros

<details>
<summary><b>Follow a window as it moves and resizes</b></summary>
<br>

When a macro targets a window, its captured region and action coordinates are stored relative to that window and scaled on each run. A gentle aspect-ratio check warns you when the window shape no longer matches the capture, so you catch a stretched window before it quietly misses.

</details>

### Scan targets

<details>
<summary><b>Windows, monitors, and honest fallbacks</b></summary>
<br>

Target the whole monitor, one target window, a secondary monitor ("Default Monitor", "Monitor 2", ...), or just the region you captured. Mimic never scans or lists its own windows. "Scan entire target" widens the scan to the whole target window instead of only the captured region, and if a target window is closed, the macro will not run (you are told why) and a running macro stops itself rather than falling back to scanning the wrong area. The detection card shows a live target status indicator for whether the target is currently found.

</details>

### Sharing profiles and macros

<details>
<summary><b>One string carries the macros and every image</b></summary>
<br>

- **Export Profile** and **Export Macro** open a panel with a Base64 string. It contains the macros and every image they reference.
- **Import Base64** and **Import .txt** take that string, write the images into the right profile folder, and add the profile or macro after a trust confirmation. If the name already exists, it gets a number at the end.

The string starts with `MIMIC1:` and is just zlib-compressed JSON in Base64. It is safe to paste into chat or save as a text file. Exports from the older `UMC1:` format still import.

</details>

### Advanced triggers

<details>
<summary><b>When one template is not enough</b></summary>
<br>

- Multiple template images, matched with *any* or *all*
- Image-disappears and text-disappears modes
- Regex text matching
- A fire-once option
- A global hotkey per macro

</details>

### Conditionals and variables

<details>
<summary><b>Branch inside an action sequence</b></summary>
<br>

- **If Condition** runs one sub-list of steps when an image or text is found and an optional other list when it is not. Conditions can nest up to three levels deep.
- **Capture Text** OCRs the screen and stores the text in a variable.
- **Set Variable** stores a value (it can reference other variables).
- **Discord Webhook** sends a message to a Discord channel: configurable URL, content, username and an embed (title, description, color). `{variable}` placeholders are substituted in the content, description and URL. Failures are logged without ever printing the webhook URL.
- **Type Text** substitutes `{variable}` placeholders before typing; `{{` types a literal `{`.

</details>

### Run statistics

<details>
<summary><b>Tune confidence and cooldowns from data</b></summary>
<br>

The **Run Stats** dialog shows, per macro, how many times it ran, how many cycles succeeded or failed, the average cycle duration and the last run. Stats persist to `data/stats.json` and are kept per profile. Deleting or renaming a profile or macro keeps the table consistent.

</details>

### Multi-scale matching

<details>
<summary><b>Image triggers that survive resizes</b></summary>
<br>

Matching is normally scale-sensitive: if the target window changes size, a captured template can miss. With multi-scale matching on (on by default), Mimic retries the template at 90% and 110% after the native size misses, and keeps the best-scoring match. Turn it off in App Settings if you need the extra speed.

</details>

### Themes

<details>
<summary><b>Twelve palettes, sharp edges, immediate switching</b></summary>
<br>

Mimic ships 12 built-in themes (Default (Mimic), four Catppuccin variants, Gruvbox Dark and Light, Dracula, Nord, Tokyo Night, Solarized Dark and Light). Every surface is flat and square-cornered, every color comes from the active theme's tokens, and icons are crisp inline SVGs. Pick a theme in App Settings and it applies immediately.

</details>

### Power tools

<details>
<summary><b>For macros that run longer than a few seconds</b></summary>
<br>

- **Run Once** and **Test Match** let you try things before committing to a loop.
- **Stop conditions** can stop a run after a number of cycles or minutes.
- **Pause All** freezes every macro without losing its place.
- There is a global pause hotkey, plus hotkeys per macro.
- **Autosave** keeps edits safe, and **crash recovery** restores them from `data/recovery.json`.
- **Health Check** catches missing images, empty action lists and target windows that are not open.
- Importing shows a warning first: macros can click, type, run commands and send network requests, so only import from sources you trust.

</details>

### Small things that help

<details>
<summary><b>The quiet quality-of-life bits</b></summary>
<br>

The macro table shows an enable toggle, live state, hotkey, last run time and mode, with drag-to-reorder. **Pick...** targets a window by clicking it or by process name. **Clean Unused Images** removes files no macro references any more. The console filters by level, searches text, and saves to a file. **App Settings** covers grayscale matching, capture interval, defaults, themes and autosave.

</details>

## Requirements

<details>
<summary><b>What it needs</b></summary>
<br>

**To run the installed app:** Windows 10 or 11 (x64) and the WebView2 Runtime, which ships with Windows 11 and current Windows 10.

**To build or run from source:** Rust stable 1.85 or newer (2024 edition), Node.js 20 or newer (22 recommended), and the WebView2 Runtime.

**Optional:** [Tesseract OCR](https://github.com/UB-Mannheim/tesseract/wiki) on your `PATH`. Only text triggers need it. Background input and window capture use Win32, so they are Windows-only. Python, OpenCV and PyAutoGUI are not required.

</details>

## Project layout

```text
package.json                  # frontend dependencies and scripts
package-lock.json             # pinned npm dependencies
vite.config.ts                # Vite dev server (port 1420) and build config
tsconfig.json                 # strict TypeScript config
index.html                    # main app shell
overlay.html                  # picker and scan visualizer overlay page
src/                          # Vanilla TypeScript frontend
  main.ts                     # bootstrap and event wiring
  api.ts                      # Tauri invoke wrappers
  types.ts                    # TypeScript types matching Rust IPC
  state.ts                    # frontend state
  theme.ts                    # CSS variable theme application
  icons.ts                    # inline SVG icon paths
  lib/                        # action and formatting helpers
  styles/                     # tokens.css and flat zero-radius component CSS
  ui/                         # titlebar, sidebar, table, editor, panels, dialogs
  overlay/                    # overlay picker and visualizer page code
src-tauri/                    # Rust 2024 Tauri v2 backend
  Cargo.toml
  Cargo.lock
  build.rs
  tauri.conf.json             # window, bundle and build config
  capabilities/default.json   # Tauri permissions
  icons/                      # app icons
  src/
    main.rs, lib.rs           # entry point and Tauri builder
    app_state.rs              # managed app state
    paths.rs                  # BASE_DIR and data locations
    logging.rs                # rotating file log
    error.rs                  # AppError and ApiError
    models/                   # profiles, macros, triggers, actions, settings, themes, stats, IPC
    storage/                  # JSON stores, recovery, assets, import/export, legacy migration
    vision/                   # targets, DPI, capture, matcher, OCR, visualizer, overlays
    input/                    # SendInput, background messages, shift-window input
    runner/                   # worker loop, actions, conditions, hotkeys, updater
    commands/                 # Tauri IPC commands
mimic/                        # legacy Python/Tkinter implementation (parity reference)
main.py                       # legacy Python entry point
tests/                        # legacy pytest suite
PORTING.md                    # Python to Tauri v2 migration contract
assets/logo.svg               # app logo
docs/images/                  # README screenshots (previous interface)
```

The Python implementation under `mimic/` remains in the repository as the parity reference until its removal is approved. The Tauri app is the maintained build.

## Build a Windows installer

Install the prerequisites above, then from the repository root:

```powershell
npm ci
npm run tauri build
```

Tauri runs `npm run build` (TypeScript type check plus Vite build) before compiling the Rust backend. The NSIS installer lands in `src-tauri/target/release/bundle/nsis/`, and the standalone executable is `src-tauri/target/release/mimic.exe`.

The workflow in `.github/workflows/build-windows.yml` does the same on `windows-latest`. It runs on manual dispatch and on any pushed `v*` tag, uploads the installer, the standalone exe and `Mimic-<tag>-windows.zip` as artifacts, and attaches them to the GitHub release for tag builds.

<details>
<summary><b>Legacy Python build (reference only)</b></summary>
<br>

The previous Tkinter implementation is still present under `mimic/` and can be built with Nuitka for parity checks:

```powershell
pip install -r requirements.txt
pip install nuitka ordered-set zstandard
python -m nuitka --standalone --onefile --enable-plugin=tk-inter ^
  --windows-console-mode=disable --windows-icon-from-ico=assets/logo.ico ^
  --include-data-files=assets/logo.svg=assets/logo.svg ^
  --include-data-files=assets/logo.png=assets/logo.png ^
  --output-dir=build --output-filename=Mimic.exe main.py
```

This is not the shipped build and will be removed when the Python reference is retired.

</details>

## Staying up to date

<details>
<summary><b>The updater checks on launch</b></summary>
<br>

When Mimic starts, it checks for updates and shows what it is doing. If an update is available you choose **Update** or **Skip**. Source builds fast-forward the local copy with `git pull --ff-only` (local changes are never overwritten, so a dirty tree reports failure and starts anyway). Release builds download the latest `Mimic-<tag>-windows.zip` release asset, swap the executable, and ask you to restart. Offline or on any error, Mimic simply starts. Set `MIMIC_SKIP_UPDATER=1` to bypass the check.

</details>

## If something goes wrong

<details>
<summary><b>Text triggers never fire</b></summary>
<br>

Tesseract is probably missing or not on `PATH`. Run `tesseract --version` in a terminal. If Windows cannot find it, install the UB-Mannheim build and reopen Mimic.

</details>

<details>
<summary><b>An image trigger misses by a few pixels</b></summary>
<br>

Lower the confidence a little, or open the scan visualizer and re-capture the region while it is on. Template matching is scale-sensitive; multi-scale matching (on by default) retries at 90% and 110%, but a window resized far beyond that needs a fresh capture at the resolution you plan to run at.

</details>

<details>
<summary><b>Something misfired and I don't know why</b></summary>
<br>

Open `data/logs/mimic.log`. Capture, OCR, persistence and worker-crash failures are all written there with timestamps (1 MB per file, 3 backups), even when the app itself stayed quiet.

</details>

<details>
<summary><b>A game ignores background input</b></summary>
<br>

Try another input method. `sendmessage_activate` and `postmessage_child` work with a lot of games. Some only accept `sendinput` or `focus_restore_sendinput`. `shift_window_activate` is the quietest option that still behaves like a real click.

</details>

<details>
<summary><b>A Compatibility Mode macro runs away</b></summary>
<br>

The `pyautogui` Compatibility Mode keeps the failsafe corner check. Move the mouse to a screen corner to stop it.

</details>

<details>
<summary><b>Mimic says it is already running</b></summary>
<br>

Mimic holds a single-instance lock on localhost port 48765. If a launch silently exits, a stale instance is holding the port; close it from Task Manager and try again.

</details>

## Contributing

Issues and pull requests are welcome. If you report a bug, include the execution log and your Windows version. And please use Mimic responsibly and follow the rules of whatever game or app you are automating.

## License

MIT. See [LICENSE](LICENSE). Mimic uses [Tesseract](https://github.com/tesseract-ocr/tesseract) for optional text detection and the Windows WebView2 Runtime for its interface.
