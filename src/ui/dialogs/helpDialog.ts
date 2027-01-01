// Multi-page Help dialog with left page navigation and a replayable tour.

import { button, el, setChildren, type Child } from "../../lib/dom";
import { icon } from "../../icons";
import { openModal } from "./modal";
import { startTour } from "../tour";

interface HelpPage {
  id: string;
  title: string;
  icon: string;
  render: () => Child;
}

function textBlock(text: string): HTMLElement {
  return el("p", { class: "help-text", text });
}

function bulletList(items: Child[]): HTMLElement {
  return el(
    "ul",
    { class: "help-list" },
    items.map((item) => el("li", {}, item)),
  );
}

function defList(entries: Array<[string, string]>): HTMLElement {
  return el(
    "div",
    { class: "help-defs" },
    entries.map(([term, description]) =>
      el(
        "div",
        { class: "help-def" },
        el("span", { class: "help-term", text: term }),
        el("span", { class: "help-desc", text: description }),
      ),
    ),
  );
}

function section(title: string, ...children: Child[]): HTMLElement {
  return el(
    "section",
    { class: "help-section" },
    el("h3", { class: "help-section-title", text: title }),
    ...children,
  );
}

const HELP_PAGES: HelpPage[] = [
  {
    id: "getting-started",
    title: "Getting Started",
    icon: "lightbulb",
    render: () => [
      textBlock(
        "Mimic watches a screen region or window for a visual or text trigger, then runs a list of actions. Profiles group related macros.",
      ),
      section(
        "First macro",
        bulletList([
          "Pick or create a profile in the sidebar profile bar.",
          "Click New Macro, then select it in the macro table.",
          "Choose a Trigger Type in the macro header.",
          "In Detection & Target, choose the scan target and input method.",
          "Capture a template with Save Region, or type the text to find. Use Test Match to verify detection.",
          "Add actions in the Actions panel, then click Start Macro, Run Once, or Start All.",
          "Click Save All or press Ctrl+S. Autosave also runs periodically.",
        ]),
      ),
      section(
        "Quick interactions",
        bulletList([
          "Right-click a macro row or an action row for a context menu with common commands.",
          "Double-click a macro row to toggle its runner. Double-click an action row to edit it.",
          "Drag macro rows to reorder them. Drag the splitter to resize the sidebar.",
          "Notifications appear bottom-right. Click one to dismiss it, or use its action button when present.",
          "The Help toolbar button reopens this guide and can replay the guided tour.",
        ]),
      ),
      section(
        "Editor shortcuts",
        defList([
          ["Ctrl+S", "Save all profiles and macros."],
          ["Ctrl+Z", "Undo the last edit."],
          ["Ctrl+Y or Ctrl+Shift+Z", "Redo the last undone edit."],
          ["Delete", "Remove the selected action when the action list is focused."],
          ["Enter", "Edit the selected action when the action list is focused."],
        ]),
      ),
    ],
  },
  {
    id: "input-methods",
    title: "Input Methods",
    icon: "keyboard",
    render: () => [
      textBlock(
        "The input method controls how mouse and keyboard actions are delivered to the target. Set it per macro in Detection & Target, or choose a default in App Settings.",
      ),
      section(
        "Available methods",
        defList([
          [
            "Direct Message (Recommended)",
            "Sends window messages to the target and its child controls and spoofs activation. Works in the background for most applications and games.",
          ],
          [
            "Focus and Activate Window",
            "Temporarily shifts the target window so the real cursor lines up with the action point, sends input, then restores the window position. Useful when a game ignores background messages.",
          ],
          [
            "Background (Child Controls)",
            "Posts window messages directly to child controls without activating the target. Works well for standard Win32 dialogs and edit boxes.",
          ],
          [
            "Foreground (Restore Focus)",
            "Focuses the target, sends standard system input, then restores the previous window and cursor position.",
          ],
          [
            "Standard System Input",
            "Sends real SendInput events to the foreground desktop. The target may need focus, and another window can receive input if focus changes.",
          ],
          [
            "Background (Window Only)",
            "Posts messages to the top-level window only. Use when child controls are not exposed.",
          ],
          [
            "Compatibility Mode",
            "Uses the legacy hardware-style input path with a failsafe check. Slower, but helpful when other methods do not register.",
          ],
        ]),
      ),
      section(
        "Choosing a method",
        bulletList([
          "Start with Direct Message. It works for the largest number of windows.",
          "If actions are ignored, try Focus and Activate Window, then Compatibility Mode.",
          "Standard System Input and Foreground (Restore Focus) move the real cursor and can affect whichever window has focus.",
          "Text triggers and Capture Text need the tesseract CLI on PATH. They are not tied to the input method.",
        ]),
      ),
    ],
  },
  {
    id: "visual-detection",
    title: "Visual Detection",
    icon: "image",
    render: () => [
      textBlock(
        "Visual triggers compare a template image against the scan target. Text triggers use OCR instead.",
      ),
      section(
        "Scan target",
        bulletList([
          "Full Monitor scans all monitors combined. Default Monitor scans the primary monitor. Monitor N scans a specific monitor.",
          "A window title or proc:<process.exe> targets one window. Mimic never scans its own windows.",
          "A missing window target returns no scan and blocks starting the macro. It never falls back to a monitor.",
          "Use Refresh to reload open windows and Pick... to click a window on screen.",
        ]),
      ),
      section(
        "Template and region",
        bulletList([
          "Save Region opens a region picker. The crop becomes the trigger template and is stored under data/assets/<profile>/.",
          "Clear removes the saved region and template path.",
          "Scan entire target ignores the saved region and scans the whole target window.",
          "Confidence (%) sets the match threshold. Higher values are stricter. The default comes from App Settings.",
          "Template Preview shows the saved image, its pixel size and filename. If the file is missing it reports Preview unavailable.",
        ]),
      ),
      section(
        "Verifying detection",
        bulletList([
          "Test Match runs the current trigger against the target and shows MATCH or NO MATCH, confidence, match center, and template and crop previews.",
          "The Scan Visualizer button in the titlebar overlays live scan rectangles and labels while macros run.",
          "App Settings controls grayscale matching (faster, recommended) and multi-scale matching (retries at 90% and 110% when the window was resized).",
          "Advanced Trigger adds extra template images and chooses whether multiple templates match any or all.",
        ]),
      ),
    ],
  },
  {
    id: "triggers-timing",
    title: "Triggers & Timing",
    icon: "timer",
    render: () => [
      section(
        "Trigger types",
        defList([
          ["Image Found", "Fires when the template image is detected in the scan target."],
          ["Image Missing", "Fires when the template image is not detected."],
          ["Text Found", "Fires when the text to find is detected by OCR."],
          ["Text Missing", "Fires when the text to find is not detected."],
          ["Timer", "Fires after the preset delay. Useful for simple timed loops."],
        ]),
      ),
      section(
        "Timing fields",
        defList([
          ["Cooldown (s)", "Minimum time between two successful runs of the macro."],
          ["Loop delay (s)", "Pause between scan loops while the macro is armed."],
          ["Loop continuously", "Keep re-checking the trigger instead of stopping after one cycle."],
          ["Preset delay", "Seconds to wait before a Timer trigger fires."],
        ]),
      ),
      section(
        "Advanced Trigger",
        bulletList([
          "Trigger mode and match mode (any or all) for multiple templates.",
          "Extra template images added from files or captured regions.",
          "Treat text trigger as regex, and fire once then stop.",
          "Max cycles (0 = unlimited), stop after minutes (0 = off), and delay between actions (sec).",
          "Macro hotkey used to start or stop the macro from anywhere.",
        ]),
      ),
      section(
        "Runner states",
        defList([
          ["OFF", "Stopped or not enabled."],
          ["ON", "Armed and waiting for the trigger."],
          ["RUN", "Executing actions."],
          ["CD", "Cooling down before the next run."],
        ]),
      ),
      textBlock(
        "Start Macro, Stop Macro, Run Once, Start All, Stop All and Pause All control execution. Pause is checked between actions and while polling for the trigger, but it does not interrupt an in-progress wait, input dispatch, OCR call or webhook.",
      ),
    ],
  },
  {
    id: "hotkeys",
    title: "Hotkeys",
    icon: "activity",
    render: () => [
      textBlock(
        "Hotkeys are polled globally on a 40 ms interval and fire on the rising edge only.",
      ),
      section(
        "Global and macro hotkeys",
        defList([
          ["Pause hotkey", "Toggles Pause All and Resume All. Default is F9. Change it in App Settings."],
          ["Macro hotkey", "Starts or stops that macro. Set it in Advanced Trigger for each macro."],
          ["Blocked target", "A macro hotkey does not start a macro whose scan target is missing. The failure is logged instead of opening a dialog."],
        ]),
      ),
      section(
        "Syntax",
        bulletList([
          "Modifiers: ctrl or control, alt, shift, win.",
          "Special keys: space, tab, enter or return, esc or escape, backspace, delete, insert, home, end, pageup, pagedown, up, down, left, right, pause, f1 to f24.",
          "Single alphanumeric keys are allowed. Join parts with +, for example ctrl+shift+f8.",
          "Invalid hotkey specs are ignored. Invalid values are reported when validating in dialogs.",
        ]),
      ),
      section(
        "Conflicts",
        textBlock(
          "The pause hotkey binds first, then macro hotkeys in macro list order. A later binding overwrites an earlier binding for the same key combination.",
        ),
      ),
    ],
  },
  {
    id: "actions",
    title: "Actions",
    icon: "list",
    render: () => [
      textBlock(
        "Actions run from top to bottom after a trigger fires. Use the Actions toolbar or right-click an action row to edit, duplicate, move, copy, paste or delete it.",
      ),
      section(
        "Action types",
        defList([
          ["Mouse", "Click, Move Cursor, Hold Mouse Button, Release Mouse Button, Scroll Wheel."],
          ["Keyboard", "Press Key, Type Text."],
          ["Timing", "Wait, with optional random minimum and maximum seconds."],
          ["Window", "Move Window, Resize Window, Focus Window."],
          ["System", "Run Command, Open URL, If Condition, Set Variable, Capture Text, Discord Webhook."],
        ]),
      ),
      section(
        "Common parameters",
        bulletList([
          "Blank X and Y use the matched trigger position. Mouse actions can instead locate the macro image with a scan confidence, offsets, retry timeout and retry interval.",
          "wait_after adds a pause after the action. Zero values are omitted from the summary.",
          "Scroll amount is positive upward. The default is -3.",
          "For window actions, blank, target or macro target means the macro's scan target.",
          "Run Command accepts wait and show_window as yes or no.",
        ]),
      ),
      section(
        "Variables and conditions",
        bulletList([
          "Variables use the pattern {name}. They are substituted in Set Variable values, Type Text, and webhook URL, content, username and embed fields.",
          "Use {{ for a literal {. Unknown variables become an empty string. Variables reset each cycle.",
          "If Condition checks an image or text. Text checks are case-insensitive substrings, not regex.",
          "Conditions can contain nested action lists in then and else branches up to depth 3. At depth 3 the condition type is hidden.",
        ]),
      ),
      section(
        "System actions",
        defList([
          ["Set Variable", "Stores a value for later {name} substitution in the same cycle."],
          ["Capture Text", "Runs OCR and stores the result in a variable. Default confidence is 85%."],
          ["Discord Webhook", "Sends a message and optional embed title, description and color to a webhook URL."],
          ["Open URL", "Opens a URL. https:// is added when the URL has no scheme."],
        ]),
      ),
    ],
  },
  {
    id: "settings-themes",
    title: "Settings & Themes",
    icon: "settings",
    render: () => [
      section(
        "App Settings",
        defList([
          ["Grayscale image matching", "Faster matching, recommended for most templates."],
          ["Multi-scale matching", "Retries at 90% and 110% when a template misses at native size. Helps after a window resize."],
          ["Confirm before deleting", "Asks for confirmation before deleting profiles or macros."],
          ["Capture interval (sec)", "Delay between screen captures. Minimum is 0.02."],
          ["Default confidence (%)", "Initial confidence for new macros and actions."],
          ["Default cooldown (sec)", "Initial cooldown for new macros."],
          ["Default loop delay (sec)", "Initial loop delay for new macros."],
          ["Pause hotkey", "Global hotkey that toggles Pause All. Default is F9."],
          ["Autosave interval (sec)", "Periodic autosave delay. Minimum is 5."],
          ["Max log entries", "Maximum number of log entries kept in memory."],
          ["Default input method", "Input method used when creating new macros."],
          ["Theme", "Color theme for the whole application."],
        ]),
      ),
      section(
        "Themes",
        textBlock(
          "Mimic ships with 12 built-in themes: Default (Mimic), Catppuccin Mocha, Catppuccin Macchiato, Catppuccin Frappe, Catppuccin Latte, Gruvbox Dark, Gruvbox Light, Dracula, Nord, Tokyo Night, Solarized Dark and Solarized Light.",
        ),
        bulletList([
          "Selecting a theme in App Settings previews it immediately.",
          "Save applies the theme and persists it. Cancel restores the previous theme.",
          "All colors come from theme tokens, so every panel, dialog and overlay updates together.",
        ]),
      ),
      section(
        "Files and import/export",
        bulletList([
          "Runtime data lives in data/ next to the repository in debug builds and next to the executable in release builds. MIMIC_DATA_DIR can point at another data folder.",
          "Files include profiles.json, recovery.json, settings.json, stats.json, assets/ and logs/.",
          "The sidebar profile menu has Import Base64, Import .txt, Export Profile, Export Macro and Clean Unused Images.",
          "Exports use the MIMIC1: prefix with compressed JSON. Legacy UMC1:, raw JSON and uncompressed Base64 imports are also accepted.",
          "Importing asks for confirmation because imported macros can click, type, run commands and send webhooks.",
        ]),
      ),
    ],
  },
  {
    id: "troubleshooting",
    title: "Troubleshooting",
    icon: "wrench",
    render: () => [
      section(
        "The macro will not start",
        bulletList([
          "A missing scan target blocks startup and shows a dialog. Fix the target or pick the window again.",
          "Enable the macro in the table Enable column, then use Start Macro, Start All or a hotkey.",
          "Check the Console for blocked or validation messages.",
        ]),
      ),
      section(
        "Test Match finds nothing",
        bulletList([
          "Capture the region again so the template matches the current window size and theme.",
          "Lower the confidence slightly, or enable multi-scale matching in App Settings.",
          "Confirm Scan entire target is set as intended and the target window is open.",
          "Check that the template file still exists in the profile asset folder.",
        ]),
      ),
      section(
        "Actions have no effect",
        bulletList([
          "Try a different input method, starting with Direct Message (Recommended).",
          "Standard System Input requires the target to have focus. Another window may steal input.",
          "Text triggers and Capture Text need the tesseract CLI on PATH.",
          "Review the Console for errors, retries and action summaries.",
        ]),
      ),
      section(
        "Diagnostics",
        defList([
          ["Health Check", "Checks the selected macro for missing templates, bad targets and empty action lists."],
          ["Run Stats", "Shows runs, successes, failures, average time and last run per macro. Stats can be reset."],
          ["Console", "Live log with level filter, find box, Save Log and Clear. Logs also rotate in data/logs/mimic.log."],
          ["Notifications", "Bottom-right stack with severity icons. Click to dismiss. Errors stay longer than info messages."],
          ["Recovery", "If unsaved changes are found at startup, Mimic offers to recover or discard them."],
          ["Updater", "Runs on start. Set MIMIC_SKIP_UPDATER=1 to skip update checks."],
          ["Clean Unused Images", "Deletes files in the current profile asset folder that no macro references."],
        ]),
      ),
    ],
  },
];

export function openHelpDialog(initialPageId = "getting-started"): void {
  const navButtons = new Map<string, HTMLButtonElement>();
  const content = el("div", {
    class: "help-content",
    tabIndex: 0,
    role: "region",
    ariaLabel: "Help content",
  });
  const pageTitle = el("div", { class: "help-page-title", text: "" });

  const selectPage = (pageId: string) => {
    const page = HELP_PAGES.find((item) => item.id === pageId) ?? HELP_PAGES[0];
    if (!page) {
      return;
    }
    for (const [id, buttonNode] of navButtons) {
      const active = id === page.id;
      buttonNode.classList.toggle("active", active);
      if (active) {
        buttonNode.setAttribute("aria-current", "page");
      } else {
        buttonNode.removeAttribute("aria-current");
      }
    }
    pageTitle.textContent = page.title;
    setChildren(content, page.render());
    content.scrollTop = 0;
  };

  const nav = el(
    "nav",
    { class: "help-nav", ariaLabel: "Help pages" },
    HELP_PAGES.map((page) => {
      const navButton = el(
        "button",
        {
          type: "button",
          class: "help-nav-item",
          title: page.title,
          on: {
            click: () => selectPage(page.id),
          },
        },
        icon(page.icon, 14),
        el("span", { text: page.title }),
      );
      navButtons.set(page.id, navButton);
      return navButton;
    }),
  );

  const handle = openModal({
    title: "Help",
    size: "xl",
    className: "help-modal",
    body: el(
      "div",
      { class: "help-layout" },
      nav,
      el("div", { class: "help-main" }, pageTitle, content),
    ),
    footer: null,
  });

  handle.setFooter([
    button(
      "Replay Tour",
      () => {
        handle.close();
        startTour();
      },
      { iconName: "rotate-cw", variant: "ghost" },
    ),
    el("div", { class: "spacer" }),
    button("Close", () => handle.close(), { variant: "primary" }),
  ]);

  selectPage(initialPageId);
}
