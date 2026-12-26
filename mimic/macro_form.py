"""Trigger/detection/timing form, template preview and region capture (mixin for MacroApp)."""

import os
import tkinter as tk
from tkinter import ttk

from .themed_dialogs import messagebox
from typing import Optional, Tuple

from . import stats
from .capture import (
    FULL_MONITOR_TARGET,
    ScreenCapture,
    is_monitor_target,
    is_window_target,
    monitor_display_from_stable,
    monitor_rect,
    monitor_stable_from_display,
)
from .dialogs import TriggerAdvancedDialog, WindowPickerDialog
from .models import (
    Macro,
    input_method_key,
    input_method_label,
    input_method_labels,
    trigger_mode_key,
    trigger_mode_label,
    trigger_mode_labels,
)
from .paths import abs_path, profile_asset_dir, rel_path
from .theme import PALETTE, button_text, divider
from .ui_common import ToolTip
from .worker import check_target_ready

#: Status-label text by kind, as decided by :func:`target_status_for`.
TARGET_STATUS_TEXT = {"ok": "✓ target found", "err": "✗ target not found"}

#: Fixed template preview size in pixels. The preview is always composed
#: onto a canvas of exactly this size so switching macros never resizes
#: the form (the label is never allowed to size itself from the image).
PREVIEW_W = 176
PREVIEW_H = 88
#: Uniform width (in characters) of the small form labels so the entries
#: align vertically regardless of which trigger mode is shown.
FORM_LABEL_WIDTH = 13


def preview_info_text(name: str, width: int, height: int) -> str:
    """Compose the two-line preview caption, truncating long file names."""
    if len(name) > 18:
        name = name[:17] + "…"
    return f"{name}\n{width}x{height}px"


def target_status_for(trigger, check=None) -> Tuple[str, str]:
    """Decide the scan-target status label without touching any Tk widget.

    Returns ``(text, kind)`` where kind is ``"ok"`` (target ready), ``"err"``
    (target not ready) or ``""`` (no macro selected / empty label).  Monitor
    targets are always ready.  ``check`` overrides the readiness probe for
    testing; it takes a trigger and returns ``None`` when ready, else a
    problem string.  Lookup failures count as "not found", never raise.
    """
    if trigger is None:
        return "", ""
    probe = check if check is not None else check_target_ready
    try:
        reason = probe(trigger)
    except Exception:
        reason = "Could not check the scan target."
    if reason is None:
        return TARGET_STATUS_TEXT["ok"], "ok"
    return TARGET_STATUS_TEXT["err"], "err"


class MacroFormMixin:
    def _build_trigger_form(self, right):
        trig_box = ttk.LabelFrame(right, text="Macro Configuration", padding=10)
        trig_box.pack(fill=tk.X)

        header = ttk.Frame(trig_box)
        header.pack(fill=tk.X)
        header.columnconfigure(1, weight=1)
        ttk.Label(header, text="Macro Name:").grid(row=0, column=0, sticky="w")
        self.name_var = tk.StringVar()
        ttk.Entry(header, textvariable=self.name_var, width=26).grid(
            row=0, column=1, sticky="ew", padx=4
        )

        ttk.Label(header, text="Trigger Type:").grid(row=0, column=2, sticky="w", padx=(14, 0))
        self.mode_var = tk.StringVar(value=trigger_mode_label("image"))
        mode_cb = ttk.Combobox(
            header,
            textvariable=self.mode_var,
            values=trigger_mode_labels(),
            state="readonly",
            width=15,
        )
        mode_cb.grid(row=0, column=3, sticky="w", padx=4)
        mode_cb.bind("<<ComboboxSelected>>", lambda _e: self._on_trigger_mode_changed())

        det_box = ttk.LabelFrame(trig_box, text="Detection", padding=8)
        det_box.pack(fill=tk.X, pady=(8, 0))
        det_box.columnconfigure(1, weight=1)

        ttk.Label(det_box, text="Scan target:").grid(row=0, column=0, sticky="w", pady=(0, 4))
        self.win_var = tk.StringVar(value="Full Monitor")
        self.win_cb = ttk.Combobox(
            det_box, textvariable=self.win_var, values=ScreenCapture.list_windows(), width=26
        )
        self.win_cb.grid(row=0, column=1, sticky="ew", padx=(8, 12), pady=(0, 4))
        win_btns = ttk.Frame(det_box)
        win_btns.grid(row=0, column=2, sticky="w", pady=(0, 4))
        refresh_btn = ttk.Button(
            win_btns, text=button_text("↻", "Refresh"), width=10, command=self._refresh_windows
        )
        refresh_btn.pack(side=tk.LEFT)
        pick_btn = ttk.Button(
            win_btns, text=button_text("⌖", "Pick..."), width=10, command=self._pick_window
        )
        pick_btn.pack(side=tk.LEFT, padx=4)
        ToolTip(refresh_btn, "Reload the list of open windows")
        ToolTip(pick_btn, "Click a window on screen to use it as the scan target")

        self.target_status_lbl = tk.Label(
            det_box, text="", fg=PALETTE["muted"], bg=PALETTE["bg"], anchor="e"
        )
        self.target_status_lbl.grid(row=0, column=3, sticky="e", padx=(8, 0), pady=(0, 4))
        ToolTip(self.target_status_lbl, "Whether the selected scan target is currently available")

        ttk.Label(det_box, text="Input method:").grid(row=1, column=0, sticky="w", pady=(0, 4))
        self.input_method_var = tk.StringVar(value=input_method_label("sendmessage_activate"))
        input_cb = ttk.Combobox(
            det_box,
            textvariable=self.input_method_var,
            values=input_method_labels(),
            state="readonly",
            width=26,
        )
        input_cb.grid(row=1, column=1, sticky="ew", padx=(8, 12), pady=(0, 4))
        ToolTip(input_cb, "How mouse/keyboard actions are sent to the target window")
        ToolTip(self.win_cb, "Window or monitor the macro scans for its trigger")

        divider(det_box).grid(row=2, column=0, columnspan=4, sticky="ew", pady=(0, 4))

        self.dynamic_trig_frame = ttk.Frame(det_box)
        self.dynamic_trig_frame.grid(row=3, column=0, columnspan=4, sticky="ew")
        self.dynamic_trig_frame.columnconfigure(0, weight=1)

        # Left column holds the controls; the fixed-size preview hugs the
        # right edge.  sticky "new" pins the controls to the top so the tall
        # preview never centers them and leaves an empty band above.
        self.controls_col = ttk.Frame(self.dynamic_trig_frame)
        self.controls_col.grid(row=0, column=0, sticky="new")

        self.region_row = ttk.Frame(self.controls_col)
        self.snip_btn = ttk.Button(
            self.region_row, text=button_text("⬚", "Save Region"), command=self._pick_region
        )
        self.clear_region_btn = ttk.Button(
            self.region_row, text=button_text("⌫", "Clear"), command=self._clear_region
        )
        self.whole_screen_var = tk.BooleanVar(value=False)
        self.whole_screen_cb = ttk.Checkbutton(
            self.region_row,
            text="Scan entire target",
            variable=self.whole_screen_var,
        )
        # Confidence lives on the same row as the region controls so image
        # mode is a single compact line instead of a lonely second row.
        self.conf_lbl = ttk.Label(
            self.region_row, text="Confidence:", width=FORM_LABEL_WIDTH, anchor="e"
        )
        self.conf_var = tk.StringVar(value="85")
        self.conf_entry = ttk.Entry(self.region_row, textvariable=self.conf_var, width=8)
        self.conf_pct = ttk.Label(self.region_row, text="%")
        self.snip_btn.grid(row=0, column=0, sticky="w")
        self.clear_region_btn.grid(row=0, column=1, sticky="w", padx=(6, 0))
        self.whole_screen_cb.grid(row=0, column=2, sticky="w", padx=(12, 0))
        self.conf_lbl.grid(row=0, column=3, sticky="w", padx=(12, 0))
        self.conf_entry.grid(row=0, column=4, sticky="w", padx=(8, 0))
        self.conf_pct.grid(row=0, column=5, sticky="w", padx=(4, 0))
        self.region_row.grid(row=0, column=0, columnspan=2, sticky="w", pady=(0, 4))

        self.text_row = ttk.Frame(self.controls_col)
        self.text_lbl = ttk.Label(
            self.text_row, text="Text to find:", width=FORM_LABEL_WIDTH, anchor="e"
        )
        self.text_var = tk.StringVar()
        self.text_entry = ttk.Entry(self.text_row, textvariable=self.text_var, width=26)
        self.text_lbl.pack(side=tk.LEFT)
        self.text_entry.pack(side=tk.LEFT, padx=(8, 0), fill=tk.X, expand=True)
        self.text_row.grid(row=1, column=0, columnspan=2, sticky="ew", pady=(0, 4))

        self.delay_row = ttk.Frame(self.controls_col)
        self.delay_lbl = ttk.Label(
            self.delay_row, text="Preset delay:", width=FORM_LABEL_WIDTH, anchor="e"
        )
        self.delay_var = tk.StringVar(value="1.0")
        self.delay_entry = ttk.Entry(self.delay_row, textvariable=self.delay_var, width=8)
        self.delay_unit = ttk.Label(self.delay_row, text="s")
        self.delay_lbl.pack(side=tk.LEFT)
        self.delay_entry.pack(side=tk.LEFT, padx=(8, 0))
        self.delay_unit.pack(side=tk.LEFT, padx=(4, 0))
        self.delay_row.grid(row=2, column=0, columnspan=2, sticky="w", pady=(0, 4))

        self.preview_frame = ttk.LabelFrame(self.dynamic_trig_frame, text="Template", padding=8)
        self.preview_frame.grid(row=0, column=1, sticky="e", padx=(16, 0))
        # The frame's children are all fixed-size (constant photo canvas and
        # a fixed-width caption), so the frame itself never changes size and
        # the form keeps its geometry when switching macros.
        self.preview_lbl = tk.Label(self.preview_frame, bg=PALETTE["input_bg"], fg=PALETTE["muted"])
        self.preview_lbl.pack(side=tk.LEFT)
        self.preview_info = ttk.Label(
            self.preview_frame, text="", width=20, anchor="nw", justify="left"
        )
        self.preview_info.pack(side=tk.LEFT, padx=(8, 2), fill="y")
        self._preview_photo = None

        ToolTip(self.snip_btn, "Drag to capture a region; the crop becomes the template image")
        ToolTip(self.clear_region_btn, "Remove the saved region and template image")
        ToolTip(self.whole_screen_cb, "Ignore the saved region and scan the entire target")
        ToolTip(self.conf_entry, "Match threshold as a percentage (higher = stricter)")
        ToolTip(self.text_entry, "Text to look for inside the scan region")
        ToolTip(self.delay_entry, "Seconds to wait before the macro fires once")

        timing_box = ttk.LabelFrame(trig_box, text="Timing", padding=10)
        timing_box.pack(fill=tk.X, pady=(8, 0))

        # One full-width row: cooldown and loop delay on the left, the loop
        # toggle pushed to the right edge so the panel uses its whole width.
        timing_row = ttk.Frame(timing_box)
        timing_row.pack(fill=tk.X)
        ttk.Label(timing_row, text="Cooldown (s):").pack(side=tk.LEFT)
        self.cooldown_var = tk.StringVar(value="2.0")
        cooldown_entry = ttk.Entry(timing_row, textvariable=self.cooldown_var, width=10)
        cooldown_entry.pack(side=tk.LEFT, padx=(8, 0))
        ToolTip(cooldown_entry, "Minimum time between two successful runs")

        ttk.Label(timing_row, text="Loop delay (s):").pack(side=tk.LEFT, padx=(28, 0))
        self.loop_delay_var = tk.StringVar(value="0.5")
        loop_delay_entry = ttk.Entry(timing_row, textvariable=self.loop_delay_var, width=10)
        loop_delay_entry.pack(side=tk.LEFT, padx=(8, 0))
        ToolTip(loop_delay_entry, "Pause between scan loops of the macro")

        self.loop_var = tk.BooleanVar(value=True)
        loop_cb = ttk.Checkbutton(timing_row, text="Loop continuously", variable=self.loop_var)
        loop_cb.pack(side=tk.RIGHT)
        ToolTip(loop_cb, "Keep re-checking the trigger instead of firing once")

        adv_row = ttk.Frame(trig_box)
        adv_row.pack(fill=tk.X, pady=(8, 0))
        adv_btn = ttk.Button(
            adv_row, text=button_text("⚙", "Advanced Trigger..."), command=self._open_advanced
        )
        adv_btn.pack(side=tk.RIGHT)
        ToolTip(adv_btn, "Multiple templates, regex, fire-once, hotkey, stop conditions")

        self._update_trigger_fields_visibility()
        self.after(1000, self._tick_target_status)

    def _refresh_target_status(self):
        """Update the "target found" label for the currently selected macro."""
        macro = self.current_macro
        try:
            text, kind = target_status_for(macro.trigger if macro else None)
        except Exception:
            text, kind = "", ""
        colors = {"ok": PALETTE["success_fg"], "err": PALETTE["danger"], "": PALETTE["muted"]}
        try:
            self.target_status_lbl.config(text=text, fg=colors[kind])
        except tk.TclError:
            pass

    def _tick_target_status(self):
        try:
            self._refresh_target_status()
        except tk.TclError:
            return
        self.after(1000, self._tick_target_status)

    def _refresh_windows(self):
        self.win_cb["values"] = ScreenCapture.list_windows()

    def _bind_auto_sync(self):
        for var in (
            self.name_var,
            self.win_var,
            self.input_method_var,
            self.conf_var,
            self.whole_screen_var,
            self.text_var,
            self.delay_var,
            self.cooldown_var,
            self.loop_var,
            self.loop_delay_var,
        ):
            var.trace_add("write", lambda *_args: self._on_form_var_changed())
        # Registered after the sync trace above so the status label reads the
        # freshly synced trigger whenever the scan-target dropdown changes.
        self.win_var.trace_add("write", lambda *_args: self._refresh_target_status())

    def _on_form_var_changed(self):
        if self._loading_form or not self.current_macro:
            return
        self._sync_form_to_macro(silent=True)

    def _on_trigger_mode_changed(self):
        self._update_trigger_fields_visibility()
        if not self._loading_form and self.current_macro:
            self._sync_form_to_macro(silent=True)

    def _update_trigger_fields_visibility(self):
        mode = trigger_mode_key(self.mode_var.get())
        image_mode = mode in ("image", "image_absent")
        text_mode = mode in ("text", "text_absent")
        delay_mode = mode == "delay"
        # grid()/grid_remove() keep the remembered grid options, so toggling
        # rows never rebuilds or reflows the surrounding layout.
        self.snip_btn.config(text=button_text("⬚", "Save Region" if image_mode else "Scan Region"))
        (self.region_row.grid if image_mode or text_mode else self.region_row.grid_remove)()
        # Confidence shares the region row and only makes sense for image
        # matching, so its three widgets hide in text mode.
        conf_widgets = (self.conf_lbl, self.conf_entry, self.conf_pct)
        for w in conf_widgets:
            (w.grid if image_mode else w.grid_remove)()
        (self.text_row.grid if text_mode else self.text_row.grid_remove)()
        (self.delay_row.grid if delay_mode else self.delay_row.grid_remove)()
        (self.preview_frame.grid if image_mode else self.preview_frame.grid_remove)()
        if image_mode:
            self._refresh_preview()

    def _clear_form(self):
        self._loading_form = True
        try:
            self.name_var.set("")
            self.mode_var.set(trigger_mode_label("image"))
            self.win_var.set(FULL_MONITOR_TARGET)
            self.input_method_var.set(
                input_method_label(
                    self.settings.get("default_input_method", "sendmessage_activate")
                )
            )
            self.cooldown_var.set(str(self.settings.get("default_cooldown", 2.0)))
            self.conf_var.set(
                str(round(float(self.settings.get("default_confidence", 0.85)) * 100))
            )
            self.whole_screen_var.set(False)
            self.text_var.set("")
            self.delay_var.set("1.0")
            self.loop_var.set(True)
            self.loop_delay_var.set(str(self.settings.get("default_loop_delay", 0.5)))
            self._refresh_preview(macro=None)
            self._update_trigger_fields_visibility()
            self._refresh_action_list()
            self._update_selected_indicator()
        finally:
            self._loading_form = False
        self._refresh_target_status()

    def _blank_preview_photo(self):
        """A solid PREVIEW_W x PREVIEW_H placeholder matching the input bg."""
        from PIL import Image, ImageTk

        canvas = Image.new("RGB", (PREVIEW_W, PREVIEW_H), PALETTE["input_bg"])
        return ImageTk.PhotoImage(canvas)

    def _refresh_preview(self, macro=None):
        """Render the macro's template inside the fixed-size preview box.

        The label always shows an image of exactly PREVIEW_W x PREVIEW_H
        pixels (the template is letterboxed onto that canvas), so switching
        macros never resizes the form.  The caption is fixed-width too.
        """
        info = "No image saved"
        photo = None
        path = ""
        macro = macro if macro is not None else self.current_macro
        if macro is not None:
            path = macro.trigger.template_path or ""
        if path:
            try:
                import cv2
                from PIL import Image, ImageTk

                img = cv2.imread(abs_path(path))
                if img is None:
                    raise OSError("unreadable")
                h, w = img.shape[:2]
                rgb = cv2.cvtColor(img, cv2.COLOR_BGR2RGB)
                pil = Image.fromarray(rgb)
                ratio = min(1.0, PREVIEW_W / float(w), PREVIEW_H / float(h))
                if ratio < 1.0:
                    pil = pil.resize(
                        (max(1, int(w * ratio)), max(1, int(h * ratio))), Image.LANCZOS
                    )
                # Compose onto the fixed-size canvas, centered.
                canvas = Image.new("RGB", (PREVIEW_W, PREVIEW_H), PALETTE["input_bg"])
                canvas.paste(pil, ((PREVIEW_W - pil.width) // 2, (PREVIEW_H - pil.height) // 2))
                photo = ImageTk.PhotoImage(canvas)
                info = preview_info_text(os.path.basename(path), w, h)
            except Exception:
                photo = None
                info = "Preview unavailable"
        try:
            if photo is None:
                photo = self._blank_preview_photo()
            self._preview_photo = photo
            self.preview_lbl.config(image=photo)
            self.preview_info.config(text=info)
        except tk.TclError:
            pass

    def _load_macro_to_form(self, m: Macro):
        self._loading_form = True
        try:
            self.name_var.set(m.name)
            self.mode_var.set(trigger_mode_label(m.trigger.mode))
            # Monitor targets are stored under stable names but shown with
            # their live size ("Monitor 2 (1920x1080)"); window titles and
            # "Full Monitor" are stored and displayed verbatim.
            display = monitor_display_from_stable(m.trigger.target_window)
            self.win_var.set(display or m.trigger.target_window)
            self.input_method_var.set(input_method_label(m.trigger.input_method))
            self.cooldown_var.set(str(m.trigger.cooldown_seconds))
            self.conf_var.set(str(round(m.trigger.confidence * 100)))
            self.whole_screen_var.set(m.trigger.scan_whole_screen)
            self.text_var.set(m.trigger.target_text)
            self.delay_var.set(str(m.trigger.delay_seconds))
            self.loop_var.set(m.trigger.loop_enabled)
            self.loop_delay_var.set(str(m.trigger.loop_delay))
            self._refresh_preview(macro=m)
            self._update_trigger_fields_visibility()
            self._refresh_action_list()
            self._update_selected_indicator()
        finally:
            self._loading_form = False
        self._refresh_target_status()

    def _sync_form_to_macro(self, silent: bool = False) -> bool:
        if not self.current_macro:
            return False
        m = self.current_macro
        old_name = m.name
        new_name = self.name_var.get().strip() or m.name
        if old_name != new_name and self.manager.is_enabled(old_name):
            self.manager.stop(old_name)
        if old_name != new_name and self.current_profile:
            stats.rename_macro(self.current_profile.name, old_name, new_name)

        m.name = new_name
        m.trigger.mode = trigger_mode_key(self.mode_var.get())
        previous_target = m.trigger.target_window
        # The dropdown shows display labels ("Monitor 2 (1920x1080)") but
        # stable names are what get stored; window titles pass through.
        m.trigger.target_window = monitor_stable_from_display(self.win_var.get())
        if is_window_target(m.trigger.target_window):
            if previous_target != m.trigger.target_window or m.trigger.window_size is None:
                geo = ScreenCapture.window_client_geometry(m.trigger.target_window)
                if geo is not None:
                    m.trigger.window_size = (int(geo[2]), int(geo[3]))
        else:
            # Full Monitor and monitor targets are fixed-size: no scaling.
            m.trigger.window_size = None
        m.trigger.input_method = input_method_key(self.input_method_var.get())
        m.trigger.scan_whole_screen = bool(self.whole_screen_var.get())
        m.trigger.target_text = self.text_var.get()
        m.trigger.loop_enabled = bool(self.loop_var.get())

        try:
            if self.cooldown_var.get().strip():
                m.trigger.cooldown_seconds = float(self.cooldown_var.get())
            if self.conf_var.get().strip():
                m.trigger.confidence = max(0.0, min(1.0, float(self.conf_var.get()) / 100.0))
            if self.delay_var.get().strip():
                m.trigger.delay_seconds = float(self.delay_var.get())
            if self.loop_delay_var.get().strip():
                m.trigger.loop_delay = float(self.loop_delay_var.get())
        except ValueError:
            if not silent:
                messagebox.showerror(
                    "Invalid Number", "Check cooldown, confidence, delay, and loop delay values."
                )
            return False

        self._refresh_macro_list()
        self._update_selected_indicator()
        self._mark_dirty(True)
        return True

    def _open_advanced(self):
        if not self.current_macro or not self.current_profile:
            return
        if not self._sync_form_to_macro(silent=True):
            return
        self._push_undo()
        dlg = TriggerAdvancedDialog(self, self.current_macro, self.current_profile.name)
        self.wait_window(dlg)
        if dlg.result:
            self._load_macro_to_form(self.current_macro)
            self._refresh_macro_list()
            self._refresh_hotkeys()
            self._mark_dirty(True)
            self.log(f"Updated advanced trigger for '{self.current_macro.name}'.")

    def _clear_region(self):
        if not self.current_macro:
            return
        self._push_undo()
        self.current_macro.trigger.region = None
        self.current_macro.trigger.template_path = ""
        self._load_macro_to_form(self.current_macro)
        self._mark_dirty(True)

    def _pick_region(self):
        if not self.current_macro:
            messagebox.showinfo("Select Macro", "Create or select a macro first.")
            return
        if not self.current_profile:
            return
        save_dir = abs_path(profile_asset_dir(self.current_profile.name))
        res = self.snipper.snip(
            save_prefix=self.current_macro.name.replace(" ", "_"), save_dir=save_dir
        )
        if res:
            rect, path = res
            self._push_undo()
            target = monitor_stable_from_display(self.win_var.get().strip())
            if is_window_target(target):
                geo = ScreenCapture.window_client_geometry(target)
                if geo is not None:
                    cx, cy, cw, ch = geo
                    rx, ry, rw, rh = rect
                    rect = (max(0, rx - cx), max(0, ry - cy), rw, rh)
                    self.current_macro.trigger.window_size = (int(cw), int(ch))
            elif is_monitor_target(target) and target != FULL_MONITOR_TARGET:
                # Region coordinates are stored relative to the monitor rect.
                mrect = monitor_rect(target)
                if mrect is not None:
                    mx, my = mrect[0], mrect[1]
                    rx, ry, rw, rh = rect
                    rect = (max(0, rx - mx), max(0, ry - my), rw, rh)
            self.current_macro.trigger.region = rect
            self.current_macro.trigger.template_path = rel_path(path)
            self._load_macro_to_form(self.current_macro)
            self._mark_dirty(True)
            self.log(f"Captured region {rect} -> {rel_path(path)}")

    def _pick_window(self):
        dlg = WindowPickerDialog(self)
        self.wait_window(dlg)
        if dlg.result:
            self.win_var.set(dlg.result)
            self.log(f"Target window set to '{dlg.result}'.")

    def _window_origin(self) -> Optional[Tuple[int, int]]:
        """Screen origin of the selected target's scan area, or None.

        Window targets use their client-area origin; monitor targets use the
        monitor rect's top-left; "Full Monitor" has no stored origin.
        """
        target = monitor_stable_from_display(self.win_var.get().strip())
        if is_window_target(target):
            geo = ScreenCapture.window_client_geometry(target)
            if geo is None:
                return None
            return int(geo[0]), int(geo[1])
        if is_monitor_target(target) and target != FULL_MONITOR_TARGET:
            mrect = monitor_rect(target)
            if mrect is None:
                return None
            return int(mrect[0]), int(mrect[1])
        return None
