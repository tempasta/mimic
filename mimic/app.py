"""Main Tk application: profiles, macro editing and runner control.

The window is assembled from focused mixins that share the MacroApp
instance; this module keeps composition, __init__ glue, app-level
settings/undo/hotkey/runner wiring and persistence.
"""

import os
import tkinter as tk
from tkinter import ttk

from .themed_dialogs import messagebox
from typing import Any, Dict, List, Optional, Tuple

from . import settings as settings_mod, stats, storage
from .actions_ui import ActionsUIMixin
from .capture import (
    CAPTURE_CACHE,
    ScreenCapture,
    aspect_ratio_matches,
    is_window_target,
    set_match_options,
    set_multi_scale,
)
from .dialogs import (
    HealthDialog,
    MatchPreviewDialog,
    SettingsDialog,
    StatsDialog,
)
from .hotkeys import HotkeyManager
from .icon import make_icon
from .log_console import LogConsoleMixin
from .macro_form import MacroFormMixin
from .macro_list import MacroListMixin
from .models import (
    Action,
    Macro,
    Profile,
    input_method_labels,
    iter_image_paths,
)
from .overlays import RegionSelector, ScanVisualizerOverlay
from .paths import abs_path, profile_asset_dir
from .profiles_ui import ProfilesUIMixin
from .theme import (
    DEFAULT_THEME,
    apply_theme,
    apply_dark_titlebar,
    button_text,
    divider,
)
from .version import __version__
from .worker import MacroRunnerManager, check_target_ready, test_macro_match


def blocked_macros(macros, check=check_target_ready) -> List[Tuple[str, str]]:
    """Pure start-blocking decision: which macros cannot run right now.

    Takes an iterable of macros (objects with ``name`` and ``trigger``) and
    returns ``(name, reason)`` pairs for every macro whose scan target is not
    ready (see :func:`mimic.worker.check_target_ready`).  Monitor targets are
    always ready.  ``check`` overrides the readiness probe for testing; a
    probe that raises counts the macro as blocked instead of raising.
    """
    blocked: List[Tuple[str, str]] = []
    for macro in macros:
        trigger = getattr(macro, "trigger", None)
        try:
            reason = check(trigger)
        except Exception:
            reason = "Could not check the scan target."
        if reason:
            blocked.append((getattr(macro, "name", "?"), reason))
    return blocked


class MacroApp(
    MacroFormMixin, ActionsUIMixin, ProfilesUIMixin, MacroListMixin, LogConsoleMixin, tk.Tk
):
    def __init__(self):
        super().__init__()
        self.settings = settings_mod.load_settings()
        apply_theme(self, self.settings.get("theme", DEFAULT_THEME))
        self._apply_settings(self.settings)
        self.title(f"Mimic v{__version__}")
        self.geometry(self.settings.get("geometry", "1120x760"))
        self.minsize(1100, 780)

        self._log_entries: List[Tuple[str, str]] = []
        self._undo_stack: List[dict] = []
        self._redo_stack: List[dict] = []
        self._action_clipboard: Optional[Action] = None
        self._paused_all = False
        self._loading_form = False
        self._dirty = False
        self._drag_item: Optional[str] = None
        self._drag_y = 0
        self._dragging = False

        self.profiles: List[Profile] = []
        self.current_profile: Optional[Profile] = None
        self.macros: List[Macro] = []
        self.current_macro: Optional[Macro] = None

        self.manager = MacroRunnerManager(
            self.log,
            self._on_macro_state_change,
            on_run=self._on_macro_ran,
            profile_provider=self._current_profile_name,
        )
        self.snipper = RegionSelector(self)
        self.visualizer = ScanVisualizerOverlay(
            self,
            lambda: self.macros,
            self.manager.get_state,
            self.manager.cooldown_remaining,
            self.manager.last_match,
        )
        self.hotkeys = HotkeyManager(lambda spec: self.after(0, lambda: self._handle_hotkey(spec)))

        self._build_ui()
        apply_dark_titlebar(self)
        self._icon = make_icon(self)
        if self._icon:
            try:
                self.iconphoto(True, self._icon)
            except Exception:
                pass

        self._load_state()
        self._bind_auto_sync()
        self._bind_shortcuts()
        self._refresh_hotkeys()
        self.hotkeys.start()
        self.after(200, self._tick_status_ui)
        self._schedule_autosave()
        self.protocol("WM_DELETE_WINDOW", self._on_close)

    # ------------------------------------------------------------------ UI
    def _build_ui(self):
        left = ttk.Frame(self, width=450)
        left.pack(side=tk.LEFT, fill=tk.Y, padx=8, pady=8)
        self._build_profile_card(left)
        self._build_macro_list(left)
        self._build_commands_card(left)

        right = ttk.Frame(self)
        right.pack(side=tk.RIGHT, fill=tk.BOTH, expand=True, padx=8, pady=8)
        self._build_trigger_form(right)
        self._build_actions_box(right)
        self._build_log_console(right)

    def _build_commands_card(self, left):
        cmd_card = ttk.LabelFrame(left, text="Commands", padding=6)
        cmd_card.pack(fill=tk.X, pady=(6, 0))

        m_btns = ttk.Frame(cmd_card)
        m_btns.pack(fill=tk.X, pady=(2, 0))
        ttk.Button(m_btns, text=button_text("＋", "New"), command=self._new_macro).pack(
            side=tk.LEFT, expand=True, fill=tk.X, padx=2
        )
        ttk.Button(m_btns, text=button_text("⧉", "Duplicate"), command=self._duplicate_macro).pack(
            side=tk.LEFT, expand=True, fill=tk.X, padx=2
        )
        ttk.Button(m_btns, text=button_text("✕", "Delete"), command=self._delete_macro).pack(
            side=tk.LEFT, expand=True, fill=tk.X, padx=2
        )
        ttk.Button(m_btns, text=button_text("✓", "Save All"), command=self._save_macros).pack(
            side=tk.LEFT, expand=True, fill=tk.X, padx=2
        )

        extra_btns = ttk.Frame(cmd_card)
        extra_btns.pack(fill=tk.X, pady=(3, 0))
        ttk.Button(
            extra_btns, text=button_text("▶", "Run Once"), command=self._run_once_selected
        ).pack(side=tk.LEFT, expand=True, fill=tk.X, padx=2)
        ttk.Button(extra_btns, text=button_text("⌖", "Test Match"), command=self._test_match).pack(
            side=tk.LEFT, expand=True, fill=tk.X, padx=2
        )
        ttk.Button(
            extra_btns, text=button_text("✚", "Health Check"), command=self._health_check
        ).pack(side=tk.LEFT, expand=True, fill=tk.X, padx=2)

        divider(cmd_card).pack(fill=tk.X, pady=6)
        tools_btns = ttk.Frame(cmd_card)
        tools_btns.pack(fill=tk.X, pady=(2, 0))
        self.viz_btn = ttk.Button(
            tools_btns,
            text=button_text("◉", "Show Scan Visualizer"),
            command=self._toggle_visualizer,
        )
        self.viz_btn.pack(side=tk.LEFT, expand=True, fill=tk.X, padx=2)
        ttk.Button(
            tools_btns, text=button_text("⚙", "App Settings"), command=self._open_settings
        ).pack(side=tk.LEFT, expand=True, fill=tk.X, padx=2)
        ttk.Button(tools_btns, text=button_text("◔", "Run Stats"), command=self._show_stats).pack(
            side=tk.LEFT, expand=True, fill=tk.X, padx=2
        )

        divider(cmd_card).pack(fill=tk.X, pady=6)
        run_btns = ttk.Frame(cmd_card)
        run_btns.pack(fill=tk.X, pady=(2, 0))
        ttk.Button(run_btns, text=button_text("▶", "Start All"), command=self._start_all).pack(
            side=tk.LEFT, expand=True, fill=tk.X, padx=(2, 2)
        )
        ttk.Button(run_btns, text=button_text("■", "Stop All"), command=self._stop_all).pack(
            side=tk.LEFT, expand=True, fill=tk.X, padx=2
        )
        ttk.Button(
            run_btns, text=button_text("‖", "Pause All"), command=self._toggle_pause_all
        ).pack(side=tk.LEFT, expand=True, fill=tk.X, padx=(2, 2))

    @staticmethod
    def _short_name(path: str, max_len: int = 22) -> str:
        if not path:
            return "None"
        name = os.path.basename(path)
        return name if len(name) <= max_len else f"{name[: max_len - 3]}..."

    def _toggle_visualizer(self):
        active = self.visualizer.toggle()
        self.viz_btn.config(
            text=button_text("◉", "Hide Scan Visualizer" if active else "Show Scan Visualizer")
        )

    def _about(self):
        messagebox.showinfo(
            "About",
            f"Mimic v{__version__}\n\nScreen-detection macro tool.\n"
            "Profiles, Base64 import/export, background input.",
            parent=self,
        )

    def _apply_settings(self, data: Dict[str, Any]):
        set_match_options(grayscale=bool(data.get("grayscale_matching", True)))
        set_multi_scale(bool(data.get("multi_scale_matching", True)))
        try:
            interval = float(data.get("capture_interval", 0.12))
        except (TypeError, ValueError):
            interval = 0.12
        CAPTURE_CACHE.interval = max(0.02, interval)

    def _open_settings(self):
        dlg = SettingsDialog(self, self.settings, input_method_labels())
        self.wait_window(dlg)
        if not dlg.result:
            return
        old_theme = self.settings.get("theme", DEFAULT_THEME)
        self.settings.update(dlg.result)
        settings_mod.save_settings(self.settings)
        self._apply_settings(self.settings)
        self._refresh_hotkeys()
        self.log("App settings updated.")
        if self.settings.get("theme", DEFAULT_THEME) != old_theme:
            messagebox.showinfo(
                "Theme Changed",
                "The new theme will be applied the next time Mimic starts.",
                parent=self,
            )

    # ------------------------------------------------------------ Undo/Redo
    def _snapshot(self) -> dict:
        return {
            "profiles": [p.to_dict() for p in self.profiles],
            "active": self.current_profile.name if self.current_profile else "",
            "macro": self.current_macro.name if self.current_macro else "",
        }

    def _push_undo(self):
        if not self.profiles:
            return
        self._undo_stack.append(self._snapshot())
        if len(self._undo_stack) > 60:
            del self._undo_stack[0]
        self._redo_stack.clear()

    def _restore_snapshot(self, snap: dict):
        self.manager.stop_all()
        profiles = [Profile.from_dict(p) for p in snap.get("profiles", [])]
        if not profiles:
            return
        self.profiles = profiles
        active = snap.get("active", "")
        profile = next((p for p in profiles if p.name == active), profiles[0])
        self.current_profile = profile
        self.macros = profile.macros
        target = snap.get("macro", "")
        self.current_macro = next(
            (m for m in self.macros if m.name == target), self.macros[0] if self.macros else None
        )
        self._refresh_profile_list()
        self._refresh_macro_list()
        if self.current_macro:
            self._load_macro_to_form(self.current_macro)
        else:
            self._clear_form()
        self._refresh_hotkeys()
        self._mark_dirty(True)

    def _undo(self):
        if not self._undo_stack:
            self.log("Nothing to undo.")
            return
        self._redo_stack.append(self._snapshot())
        self._restore_snapshot(self._undo_stack.pop())
        self.log("Undo.")

    def _redo(self):
        if not self._redo_stack:
            self.log("Nothing to redo.")
            return
        self._undo_stack.append(self._snapshot())
        self._restore_snapshot(self._redo_stack.pop())
        self.log("Redo.")

    # -------------------------------------------------------------- Hotkeys
    def _refresh_hotkeys(self):
        bindings: Dict[str, object] = {}
        pause_spec = (self.settings.get("pause_hotkey") or "").strip()
        if pause_spec:
            bindings[pause_spec] = self._toggle_pause_all
        for m in self.macros:
            spec = (m.hotkey or "").strip()
            if spec:
                bindings[spec] = lambda name=m.name: self._toggle_macro_by_name(name)
        self.hotkeys.set_bindings(bindings)

    def _handle_hotkey(self, spec: str):
        pause_spec = (self.settings.get("pause_hotkey") or "").strip()
        if spec == pause_spec:
            self._toggle_pause_all()
            return
        for m in self.macros:
            if (m.hotkey or "").strip() == spec:
                self._toggle_macro_by_name(m.name)
                return

    def _toggle_macro_by_name(self, name: str):
        macro = next((m for m in self.macros if m.name == name), None)
        if macro:
            self.current_macro = macro
            self._load_macro_to_form(macro)
            # Hotkey path must never modal-dialog: log a skip instead and
            # refresh the status indicator as the (brief, non-blocking)
            # notice that the macro did not start.
            if self.manager.get_state(macro.name) == "OFF":
                blocked = blocked_macros([macro])
                if blocked:
                    _name, reason = blocked[0]
                    self.log(f"Hotkey: not starting '{name}' - {reason}")
                    self._update_selected_indicator()
                    return
            self._toggle_selected()

    def _bind_shortcuts(self):
        self.bind_all("<Control-s>", lambda _e: self._save_macros())
        self.bind_all("<Control-z>", lambda _e: self._undo())
        self.bind_all("<Control-y>", lambda _e: self._redo())
        self.bind_all("<Control-Shift-Z>", lambda _e: self._redo())

    # -------------------------------------------------------------- Running
    def _toggle_selected(self):
        if not self.current_macro:
            return
        if not self._sync_form_to_macro():
            return
        state = self.manager.get_state(self.current_macro.name)
        if state == "OFF" and self._warn_blocked(self.current_macro):
            return
        if not self.current_macro.enabled:
            self.current_macro.enabled = True
        self.manager.toggle(self.current_macro)
        self._refresh_macro_list()

    def _warn_blocked(self, macro) -> bool:
        """Show a warning and return True when the macro's target is not ready.

        Used by the interactive start paths (start button, Run Once); the
        macro is never started in that case.  Returns False when the macro
        may run.
        """
        blocked = blocked_macros([macro])
        if not blocked:
            return False
        name, reason = blocked[0]
        messagebox.showwarning(
            "Macro Not Started",
            f"'{name}' will not run because its scan target is missing:\n\n{reason}",
            parent=self,
        )
        self.log(f"Not started '{name}': {reason}")
        return True

    def _run_once_selected(self):
        if not self.current_macro:
            return
        if not self._sync_form_to_macro():
            return
        if self._warn_blocked(self.current_macro):
            return
        self.manager.run_once(self.current_macro)
        self.log(f"Run-once started for '{self.current_macro.name}'.")

    def _start_all(self):
        enabled = [m for m in self.macros if m.enabled]
        blocked = blocked_macros(enabled)
        if blocked:
            listing = "\n".join(f"• {name}: {reason}" for name, reason in blocked)
            messagebox.showwarning(
                "Macros Not Started",
                f"These macros will not run because their scan target is missing:\n\n{listing}",
                parent=self,
            )
            for name, reason in blocked:
                self.log(f"Not started '{name}': {reason}")
        blocked_names = {name for name, _ in blocked}
        runnable = [m for m in enabled if m.name not in blocked_names]
        if not runnable:
            self._refresh_macro_list()
            return
        issues = []
        for m in runnable:
            issues.extend(f"{m.name}: {i}" for i in self._health_issues(m))
        if issues:
            dlg = HealthDialog(self, "Pre-Run Health Check", issues)
            self.wait_window(dlg)
            if not messagebox.askyesno(
                "Proceed?", "Issues were found. Start all enabled macros anyway?", parent=self
            ):
                return
        self.manager.start_all(runnable)
        self._refresh_macro_list()
        self.log(f"Started {len(runnable)} of {len(enabled)} enabled macro(s).")

    def _stop_all(self):
        self.manager.stop_all()
        self._paused_all = False
        self._refresh_macro_list()
        self.log("Stopped all macros.")

    def _toggle_pause_all(self):
        self._paused_all = not self._paused_all
        if self._paused_all:
            self.manager.pause_all()
            self.log("Paused all macros.")
        else:
            self.manager.resume_all()
            self.log("Resumed all macros.")

    def _test_match(self):
        if not self.current_macro:
            return
        if not self._sync_form_to_macro(silent=True):
            return
        result = test_macro_match(self.current_macro)
        MatchPreviewDialog(self, f"Test Match - {self.current_macro.name}", result)

    # --------------------------------------------------------- Health/Assets
    def _health_issues(self, macro: Macro) -> List[str]:
        issues: List[str] = []
        trig = macro.trigger
        if not macro.actions:
            issues.append("No actions configured.")
        if trig.mode in ("image", "image_absent"):
            paths = trig.all_templates()
            if not paths:
                issues.append("No template image configured.")
            for p in paths:
                if not os.path.exists(abs_path(p)):
                    issues.append(f"Missing image: {p}")
        if trig.mode in ("text", "text_absent") and not trig.target_text.strip():
            issues.append("No target text configured.")
        if trig.target_window and is_window_target(trig.target_window):
            try:
                reason = check_target_ready(trig)
            except Exception:
                reason = f"Could not check target window '{trig.target_window}'."
            if reason:
                issues.append(reason)
            else:
                geo = ScreenCapture.window_client_geometry(trig.target_window)
                if geo is not None:
                    current = (int(geo[2]), int(geo[3]))
                    if trig.window_size and not aspect_ratio_matches(trig.window_size, current):
                        issues.append(
                            f"Window resolution changed: saved {trig.window_size[0]}x{trig.window_size[1]}, "
                            f"current {current[0]}x{current[1]} (aspect ratio differs; re-capture region)"
                        )
                elif trig.window_size:
                    issues.append("Could not read the target window client size.")
        return issues

    def _health_check(self):
        if not self.current_macro:
            return
        issues = self._health_issues(self.current_macro)
        HealthDialog(self, f"Health Check - {self.current_macro.name}", issues)

    def _current_profile_name(self) -> str:
        return self.current_profile.name if self.current_profile else ""

    def _show_stats(self):
        if not self.current_profile:
            messagebox.showinfo("No Profile", "Select a profile first.", parent=self)
            return
        StatsDialog(self, self.current_profile.name, self.macros)

    def _cleanup_assets(self):
        if not self.current_profile:
            return
        used = {os.path.normcase(abs_path(p)) for p in iter_image_paths(self.macros)}
        folder = abs_path(profile_asset_dir(self.current_profile.name))
        if not os.path.isdir(folder):
            messagebox.showinfo(
                "Nothing to Clean", "No asset folder for this profile yet.", parent=self
            )
            return
        unused = []
        for name in os.listdir(folder):
            full = os.path.join(folder, name)
            if os.path.isfile(full) and os.path.normcase(full) not in used:
                unused.append(full)
        if not unused:
            messagebox.showinfo(
                "Nothing to Clean", "All images in this profile are in use.", parent=self
            )
            return
        if not messagebox.askyesno(
            "Delete Unused Images", f"Delete {len(unused)} unused image(s)?", parent=self
        ):
            return
        removed = 0
        for path in unused:
            try:
                os.remove(path)
                removed += 1
            except OSError:
                pass
        self.log(f"Removed {removed} unused image(s) from '{self.current_profile.name}'.")

    # ------------------------------------------------------------- Autosave
    def _schedule_autosave(self):
        secs = int(self.settings.get("autosave_seconds", 20) or 20)
        self.after(max(5, secs) * 1000, self._autosave)

    def _autosave(self):
        try:
            if self._dirty and self.current_profile:
                storage.save_recovery(self.profiles, self.current_profile.name)
        except Exception:
            pass
        self._schedule_autosave()

    # ------------------------------------------------------------ Persistence
    def _mark_dirty(self, dirty: bool = True):
        self._dirty = dirty
        suffix = " *" if self._dirty else ""
        self.title(f"Mimic v{__version__}{suffix}")

    def _save_state(self) -> bool:
        if self.current_profile:
            self.current_profile.macros = self.macros
        storage.save_state(self.profiles, self.current_profile.name if self.current_profile else "")
        return True

    def _save_macros(self) -> bool:
        if self.current_macro and not self._sync_form_to_macro(silent=True):
            return False
        self._save_state()
        storage.clear_recovery()
        self._mark_dirty(False)
        self.log(
            f"Saved {len(self.profiles)} profile(s), active '{self.current_profile.name if self.current_profile else '-'}'."
        )
        return True

    def _load_state(self):
        try:
            profiles, active = storage.load_state()
            recovery = storage.load_recovery()
            if recovery is not None and messagebox.askyesno(
                "Recover Unsaved Changes",
                "Unsaved changes from a previous session were found. Recover them?",
                parent=self,
            ):
                profiles, active = recovery
                self._dirty = True
            elif recovery is not None:
                storage.clear_recovery()
            self.profiles = profiles
            profile = next((p for p in profiles if p.name == active), profiles[0])
            self.current_profile = profile
            self.macros = profile.macros
            self.current_macro = self.macros[0] if self.macros else None
            self._refresh_profile_list()
            self._refresh_macro_list()
            if self.current_macro:
                self._load_macro_to_form(self.current_macro)
            else:
                self._clear_form()
            self._mark_dirty(self._dirty)
            self.log(f"Loaded profile '{profile.name}' with {len(self.macros)} macro(s).")
        except Exception as exc:
            self.log(f"Failed to load profiles: {exc}")
            self.profiles = [Profile(name="Default", macros=[])]
            self.current_profile = self.profiles[0]
            self.macros = self.current_profile.macros
            self._refresh_profile_list()
            self._clear_form()

    def _on_close(self):
        if self._dirty:
            choice = messagebox.askyesnocancel(
                "Unsaved Changes",
                "You have unsaved macro changes. Would you like to save before exiting?",
                parent=self,
            )
            if choice is None:
                return
            if choice is True and not self._save_macros():
                return
            if choice is False:
                storage.clear_recovery()
        self.settings["geometry"] = self.geometry()
        settings_mod.save_settings(self.settings)
        self.hotkeys.stop()
        self.visualizer.hide()
        self.manager.stop_all()
        stats.flush()
        self.destroy()
