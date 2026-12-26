<div align="center">

<img src="assets/logo.svg" width="104" alt="Mimic logo">

# Mimic

### Screen-detection macros for Windows, without writing code.

Mimic watches part of your screen for an image or some text. When that thing shows up, it clicks, types, and waits the way you told it to. Set it up once and let it run.

**[Install](#install)** &nbsp;·&nbsp;
**[How to use it](#how-to-use-it)** &nbsp;·&nbsp;
**[What's inside](#whats-inside)** &nbsp;·&nbsp;
**[Requirements](#requirements)** &nbsp;·&nbsp;
**[Build](#build-a-windows-executable)** &nbsp;·&nbsp;
**[License](#license)**

<p>
  <img alt="Version" src="https://img.shields.io/badge/VERSION-v1.3.0-2f4f7f?style=for-the-badge&labelColor=1a2029">
  <a href="https://github.com/tempasta/mimic/stargazers"><img alt="Stars" src="https://img.shields.io/github/stars/tempasta/mimic?style=for-the-badge&label=STARS&labelColor=1a2029&color=3a5f94"></a>
  <a href="https://github.com/tempasta/mimic/commits/main"><img alt="Last commit" src="https://img.shields.io/github/last-commit/tempasta/mimic?style=for-the-badge&label=LAST%20COMMIT&labelColor=1a2029&color=2f4f6e"></a>
  <a href="LICENSE"><img alt="License" src="https://img.shields.io/badge/LICENSE-MIT-2f4f7f?style=for-the-badge&labelColor=1a2029"></a>
</p>
<p>
  <img alt="Windows" src="https://img.shields.io/badge/WINDOWS%2010%20%2F%2011-2f4f7f?style=for-the-badge&logo=windows&logoColor=dce1e9">
  <a href="https://www.python.org/"><img alt="Python" src="https://img.shields.io/badge/PYTHON%203.10%2B-3a5f94?style=for-the-badge&logo=python&logoColor=dce1e9"></a>
  <a href="https://opencv.org/"><img alt="OpenCV" src="https://img.shields.io/badge/OPENCV%204.x-2f4f6e?style=for-the-badge&logo=opencv&logoColor=dce1e9"></a>
  <img alt="Tkinter" src="https://img.shields.io/badge/UI-TKINTER-3f5f8f?style=for-the-badge&logoColor=dce1e9">
</p>

<img src="docs/images/main-window.png" alt="The Mimic main window: profiles on the left, the macro list and trigger settings in the middle, and the execution log below" width="760">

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

## A look at it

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

You need Windows 10 or 11 and Python 3.10 or newer. Python 3.11 is a good choice.

```powershell
git clone https://github.com/tempasta/mimic.git
cd mimic
pip install -r requirements.txt
python main.py
```

If there is a release build available, **you can also download an executable** from the [releases page](https://github.com/tempasta/mimic/releases) and skip Python entirely.

Text triggers need Tesseract OCR. It is optional for everything else. Install the [UB-Mannheim build](https://github.com/UB-Mannheim/tesseract/wiki) and make sure `tesseract` is on your `PATH`.

On the first launch Mimic creates a `data` folder next to `main.py`:

```text
data/
  profiles.json        # your profiles and macros
  settings.json        # window size, hotkeys, autosave, matching and macro defaults
  recovery.json        # unsaved-edit snapshot for crash recovery
  stats.json           # per-macro run statistics (shown in the Run Stats dialog)
  logs/mimic.log       # rotating diagnostic log
  assets/<profile>/    # captured template images
```

To update later, pull the new code and reinstall the requirements:

```powershell
git pull
pip install -r requirements.txt
```

Your `data/` folder is left alone, so profiles and settings come with you.

## How to use it

1. Pick a profile in the top-left panel, or make a new one.
2. Press **New** under the macro list.
3. Choose a trigger:
   - **image**: click *Select Screen Region & Save Image* and drag a box around the thing you want to detect.
   - **text**: type the text Tesseract should look for.
   - **delay**: just wait a set number of seconds.
4. Add steps with **+ Add Action**. Double-click any step to edit it.
5. Choose the window to scan, or leave it on *Full Monitor*. **Pick...** lets you click a window or target one by process name.
6. Press **Test Match** to check the trigger, then **Run Once** or double-click the macro in the list to arm it.
7. Open **Advanced Trigger...** when you need multiple templates, regex, fire-once, hotkeys or stop conditions. **Health Check** is worth running before a long session.

The console at the bottom tells you what happened.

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

Actions are kept in a list: mouse moves, clicks, button holds, key presses, typed text, and waits. The macro's own image can be used as a click target, with optional offsets, so the click follows the button around the screen. There is also retry-until-found with a timeout, wait-after-action, and random delays. Steps can be reordered, duplicated, removed, and undone.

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
| `pyautogui` | The PyAutoGUI fallback |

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

The scan visualizer draws each macro's scan area over your screen. Running macros glow green, cooldowns turn yellow, and idle ones stay gray. Regions for window-targeted macros are translated into screen space and scaled as the window changes. Whole-screen macros are left out so the overlay stays readable.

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

Target the whole monitor, one target window, a secondary monitor ("Default Monitor", "Monitor 2", ...), or just the region you captured. Mimic never scans or lists its own windows. "Scan entire target" widens the scan to the whole target window instead of only the captured region — and if a target window is closed, the macro will not run (you are told why) and a running macro stops itself rather than falling back to scanning the wrong area. The form shows a live ✓/✗ indicator of whether the target is currently found.

</details>

### Sharing profiles and macros

<details>
<summary><b>One string carries the macros and every image</b></summary>
<br>

- **Export Profile** and **Export Macro** open a panel with a Base64 string. It contains the macros and every image they reference.
- **Import (Base64)** takes that string, writes the images into the right profile folder, and adds the profile or macro. If the name already exists, it gets a number at the end.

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
- Importing shows a warning first: macros can click, type, run commands and send network requests — only import from sources you trust.

</details>

### Small things that help

<details>
<summary><b>The quiet quality-of-life bits</b></summary>
<br>

The macro list has search, drag-to-reorder, an enable toggle, and each macro's hotkey and last run time. **Pick...** targets a window by clicking it or by process name. **Clean Unused Images** removes files no macro references any more. The console filters by level, searches text, and saves to a file. **App Settings** covers grayscale matching, capture interval, defaults and autosave. The whole app uses one dark theme, including the Windows title bar.

</details>

## Requirements

<details>
<summary><b>What it needs</b></summary>
<br>

**Required:** Windows 10 or 11, Python 3.10 or newer, and the packages in `requirements.txt`: `opencv-python`, `numpy`, `PyAutoGUI`, `PyGetWindow`, `Pillow`, `pytesseract` and `pywin32`.

**Optional:** [Tesseract OCR](https://github.com/UB-Mannheim/tesseract/wiki) on your `PATH`. Only text triggers need it. Background input and window capture use Win32, so they are Windows-only.

</details>

## Project layout

```text
main.py                       # entry point
assets/logo.svg               # app logo
mimic/
  app.py                      # MacroApp: composition, lifecycle, hotkeys, autosave, undo
  profiles_ui.py              # profile panel and import/export UI (mixin)
  macro_list.py               # macro tree, drag-reorder, status ticking, macro CRUD (mixin)
  macro_form.py               # macro configuration form and window/region pickers (mixin)
  actions_ui.py               # action list and editor operations (mixin)
  log_console.py              # console panel with filters (mixin)
  ui_common.py                # shared tooltip widget
  actions_logic.py            # pure condition evaluation and variable substitution
  models.py                   # Action, MacroTrigger, Macro, Profile
  storage.py                  # profiles.json load/save, recovery, legacy migration
  settings.py                 # settings.json (geometry, hotkeys, autosave)
  stats.py                    # per-macro run statistics (data/stats.json)
  importexport.py             # Base64 profile and macro import/export
  capture.py                  # shared capture cache, DPI, grayscale, multi-scale matching
  input_dispatchers.py        # SendInput and background message input
  worker.py                   # MacroWorker and MacroRunnerManager
  logs.py                     # rotating file logging (data/logs/)
  hotkeys.py                  # global hotkey polling
  overlays.py                 # region snipper, point picker, scan overlay
  dialogs.py                  # action, trigger, settings, match, health, window, import/export dialogs
  icon.py                     # app icon, rendered from assets/logo.svg
  theme.py                    # dark palette and ttk styles
  version.py                  # app version
  paths.py                    # data locations and path helpers
tests/                        # pytest suite (models, storage, paths, settings, import/export, stats, matching, actions logic)
docs/images/                  # README screenshots
```

## Build a Windows executable

You can build one locally with [Nuitka](https://nuitka.net/):

```powershell
pip install nuitka ordered-set zstandard
python -m nuitka --standalone --onefile --enable-plugin=tk-inter ^
  --windows-console-mode=disable --windows-icon-from-ico=assets/logo.ico ^
  --include-data-files=assets/logo.svg=assets/logo.svg ^
  --include-data-files=assets/logo.png=assets/logo.png ^
  --output-dir=build --output-filename=Mimic.exe main.py
```

The workflow in `.github/workflows/build-windows.yml` does the same on `windows-latest`, uploads the exe as an artifact, and attaches it to a release when you push a `v*` tag.

## Staying up to date

<details>
<summary><b>The bootstrapper checks for updates on launch</b></summary>
<br>

When Mimic starts, a small themed window checks for updates and shows what it is doing. If an update is available you choose **Update** or **Skip**. From source it fast-forwards your local copy with `git pull --ff-only` (local changes are never overwritten — a dirty tree just reports failure and starts anyway); from an exe it downloads the latest release, swaps the binary, and asks you to restart. Offline or on any error, Mimic simply starts. Set `MIMIC_SKIP_UPDATER=1` to bypass the check.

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
<summary><b>A PyAutoGUI macro runs away</b></summary>
<br>

`pyautogui.FAILSAFE` is on. Move the mouse to a screen corner to stop it.

</details>

## Contributing

Issues and pull requests are welcome. If you report a bug, include the execution log and your Windows version. And please use Mimic responsibly and follow the rules of whatever game or app you are automating.

## License

MIT. See [LICENSE](LICENSE). Mimic uses [OpenCV](https://opencv.org/) for template matching, [Tesseract](https://github.com/tesseract-ocr/tesseract) for text detection, and Tkinter for the interface.
