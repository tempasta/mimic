"""Tk dialogs: action editor, trigger advanced settings, import/export,
match preview, health report and window picker."""

import os
import time
import tkinter as tk
from dataclasses import asdict
from tkinter import ttk, filedialog

from .themed_dialogs import messagebox
from typing import Any, Dict, List, Optional, Tuple

import cv2

from .capture import ScreenCapture
from . import stats
from .actions_logic import MAX_CONDITION_DEPTH, actions_from_raw, webhook_color_int
from .models import (
    ACTION_TYPES,
    Action,
    Macro,
    action_icon,
    action_label,
    input_method_key,
    input_method_label,
    trigger_mode_key,
    trigger_mode_label,
    trigger_mode_labels,
)
from .overlays import PointPicker, RegionSelector
from .paths import abs_path, profile_asset_dir, rel_path, unique_path
from .theme import (
    DEFAULT_THEME,
    PALETTE,
    apply_dark_titlebar,
    button_text,
    center_on_parent,
    divider,
    style_listbox,
    style_text,
    theme_names,
)
from .ui_common import ToolTip


class ActionEditorDialog(tk.Toplevel):
    def __init__(
        self,
        parent,
        default_xy: Optional[Tuple[int, int]] = None,
        existing_action: Optional[Action] = None,
        macro_template_path: str = "",
        window_origin: Optional[Tuple[int, int]] = None,
        depth: int = 0,
    ):
        super().__init__(parent)
        self.configure(bg=PALETTE["bg"])
        self.title("Edit Macro Action" if existing_action else "Add Macro Action")
        self.resizable(True, True)
        self.transient(parent)
        self.grab_set()
        self.result: Optional[Action] = None
        self.existing_action = existing_action
        self.macro_template_path = macro_template_path or ""
        self._window_origin = window_origin
        # Nesting depth for condition sub-action editors (mirrors the worker's
        # executor limit so the UI never builds sequences it will ignore).
        self._depth = max(0, int(depth or 0))
        self._random_var: Optional[tk.BooleanVar] = None

        dx = default_xy[0] if default_xy else 500
        dy = default_xy[1] if default_xy else 500
        existing_params = existing_action.params if existing_action else {}

        if existing_action:
            if existing_params.get("x") is not None:
                dx = existing_params["x"]
            if existing_params.get("y") is not None:
                dy = existing_params["y"]

        ttk.Label(self, text="Action Type:").grid(row=0, column=0, sticky="w", padx=8, pady=6)
        initial_type = existing_action.type if existing_action else "mouse_click"
        type_values = list(ACTION_TYPES)
        if self._depth >= MAX_CONDITION_DEPTH and "condition" in type_values:
            type_values.remove("condition")
        if initial_type not in type_values:
            type_values.insert(0, initial_type)
        self._type_labels = {action_label(t): t for t in type_values}
        self.type_var = tk.StringVar(value=action_label(initial_type))
        type_cb = ttk.Combobox(
            self,
            textvariable=self.type_var,
            state="readonly",
            values=list(self._type_labels.keys()),
            width=22,
        )
        type_cb.grid(row=0, column=1, sticky="w", padx=8, pady=6)
        type_cb.bind("<<ComboboxSelected>>", lambda _e: self._refresh_fields())

        self.type_hint_lbl = tk.Label(
            self,
            text="",
            anchor="w",
            bg=PALETTE["bg"],
            fg=PALETTE["muted"],
            font=("Segoe UI", 8, "italic"),
        )
        self.type_hint_lbl.grid(row=0, column=2, sticky="w", padx=(0, 10))

        self.fields_frame = ttk.Frame(self)
        self.fields_frame.grid(row=1, column=0, columnspan=2, padx=8, pady=4, sticky="ew")

        self.entries: Dict[str, tk.Entry] = {}
        self.combos: Dict[str, ttk.Combobox] = {}
        self.checks: Dict[str, tk.BooleanVar] = {}
        self.texts: Dict[str, tk.Text] = {}
        self._defaults = {"x": str(dx), "y": str(dy)}
        self._use_macro_image_var = tk.BooleanVar(
            value=bool(existing_params.get("use_macro_image") or existing_params.get("scan_image"))
        )

        self._refresh_fields(populate_existing=True)

        btn_frame = ttk.Frame(self)
        btn_frame.grid(row=2, column=0, columnspan=2, pady=10)
        ttk.Button(btn_frame, text=button_text("✓", "Save Action"), command=self._save).pack(
            side=tk.LEFT, padx=6
        )
        ttk.Button(btn_frame, text=button_text("✕", "Cancel"), command=self.destroy).pack(
            side=tk.LEFT, padx=6
        )

        apply_dark_titlebar(self)
        self._ui_ready = True
        self._resize_to_content()

    def _resize_to_content(self):
        """Shrink/grow the dialog to fit the current fields, then recenter."""
        self.update_idletasks()
        self.geometry("")
        self.update_idletasks()
        center_on_parent(self)

    def _clear_fields(self):
        for w in self.fields_frame.winfo_children():
            w.destroy()
        self.entries.clear()
        self.combos.clear()
        self.checks.clear()
        self.texts.clear()
        self._random_var = None

    def _add_entry(self, row: int, label: str, key: str, default: str, width: int = 22):
        ttk.Label(self.fields_frame, text=label).grid(row=row, column=0, sticky="w", pady=3)
        ent = ttk.Entry(self.fields_frame, width=width)
        ent.insert(0, default)
        ent.grid(row=row, column=1, padx=6, pady=3, sticky="w")
        self.entries[key] = ent
        return ent

    def _add_combo(self, row: int, label: str, key: str, values: List[str], default: str):
        ttk.Label(self.fields_frame, text=label).grid(row=row, column=0, sticky="w", pady=3)
        cb = ttk.Combobox(self.fields_frame, values=values, state="readonly", width=19)
        cb.set(default)
        cb.grid(row=row, column=1, padx=6, pady=3, sticky="w")
        self.combos[key] = cb
        return cb

    def _add_check(self, row: int, label: str, key: str, value: bool):
        var = tk.BooleanVar(value=value)
        cb = ttk.Checkbutton(self.fields_frame, text=label, variable=var)
        cb.grid(row=row, column=0, columnspan=2, sticky="w", pady=3)
        self.checks[key] = var
        return cb

    def _add_text(self, row: int, label: str, key: str, default: str, height: int = 4):
        ttk.Label(self.fields_frame, text=label).grid(row=row, column=0, sticky="nw", pady=3)
        txt = tk.Text(self.fields_frame, height=height, width=34, wrap="word")
        style_text(txt)
        if default:
            txt.insert("1.0", default)
        txt.grid(row=row, column=1, padx=6, pady=3, sticky="w")
        self.texts[key] = txt
        return txt

    def _pick_screen_pos(self):
        picker = PointPicker(self)
        xy = picker.pick()
        if self.winfo_exists():
            self.deiconify()
            self.lift()
            self.grab_set()
        if xy:
            px, py = xy
            if self._window_origin is not None:
                px = int(px - self._window_origin[0])
                py = int(py - self._window_origin[1])
            self._defaults["x"] = str(px)
            self._defaults["y"] = str(py)
            if "x" in self.entries:
                self.entries["x"].delete(0, tk.END)
                self.entries["x"].insert(0, str(px))
            if "y" in self.entries:
                self.entries["y"].delete(0, tk.END)
                self.entries["y"].insert(0, str(py))

    def _current_type(self) -> str:
        return self._type_labels.get(self.type_var.get(), self.type_var.get())

    def _refresh_fields(self, populate_existing: bool = False):
        self._clear_fields()
        t = self._current_type()
        if hasattr(self, "type_hint_lbl"):
            self.type_hint_lbl.config(text=f"{action_icon(t)}  {action_label(t)}")
        p = (
            self.existing_action.params
            if (populate_existing and self.existing_action and self.existing_action.type == t)
            else {}
        )

        if t in ("mouse_click", "mouse_move", "mouse_down", "mouse_up"):
            x_val = "" if ("x" in p and p["x"] is None) else str(p.get("x", self._defaults["x"]))
            y_val = "" if ("y" in p and p["y"] is None) else str(p.get("y", self._defaults["y"]))
            self._add_entry(0, "X (blank = matched pos):", "x", x_val)
            self._add_entry(1, "Y (blank = matched pos):", "y", y_val)

            ttk.Button(
                self.fields_frame,
                text=button_text("⌖", "Select Position from Screen"),
                command=self._pick_screen_pos,
            ).grid(row=2, column=0, columnspan=2, sticky="ew", pady=4)

            next_row = 3
            if t != "mouse_move":
                self._add_combo(
                    next_row,
                    "Button:",
                    "button",
                    ["left", "right", "middle"],
                    str(p.get("button", "left")),
                )
                next_row += 1
            if t == "mouse_click":
                self._add_entry(next_row, "Clicks:", "clicks", str(p.get("clicks", 1)))
                next_row += 1
            elif t == "mouse_move":
                self._add_entry(
                    next_row, "Duration (sec):", "duration", str(p.get("duration", 0.15))
                )
                next_row += 1

            sep = divider(self.fields_frame)
            sep.grid(row=next_row, column=0, columnspan=2, sticky="ew", pady=6)
            next_row += 1

            ttk.Checkbutton(
                self.fields_frame,
                text="Scan current macro's image on screen",
                variable=self._use_macro_image_var,
            ).grid(row=next_row, column=0, columnspan=2, sticky="w", pady=2)
            next_row += 1

            macro_img_label = (
                os.path.basename(self.macro_template_path)
                if self.macro_template_path
                else "None set on macro"
            )
            ttk.Label(self.fields_frame, text=f"Macro Image: {macro_img_label}").grid(
                row=next_row, column=0, columnspan=2, sticky="w", pady=2
            )
            next_row += 1

            self._add_entry(
                next_row,
                "Confidence (%):",
                "scan_confidence",
                str(round(float(p.get("scan_confidence", 0.85)) * 100)),
            )
            next_row += 1
            self._add_entry(next_row, "Offset X:", "offset_x", str(p.get("offset_x", 0)))
            next_row += 1
            self._add_entry(next_row, "Offset Y:", "offset_y", str(p.get("offset_y", 0)))
            next_row += 1
            self._add_entry(
                next_row,
                "Retry until found (sec, 0=off):",
                "retry_timeout",
                str(p.get("retry_timeout", 0)),
            )
            next_row += 1
            self._add_entry(
                next_row,
                "Retry interval (sec):",
                "retry_interval",
                str(p.get("retry_interval", 0.25)),
            )
            next_row += 1
            self._add_entry(
                next_row, "Wait after action (sec):", "wait_after", str(p.get("wait_after", 0))
            )

        elif t == "key_press":
            self._add_entry(0, "Key name (e.g. enter, tab, p):", "key", str(p.get("key", "enter")))
            self._add_entry(
                1, "Wait after action (sec):", "wait_after", str(p.get("wait_after", 0))
            )
        elif t == "key_write":
            self._add_entry(0, "Text to type ({var} supported):", "text", str(p.get("text", "")))
            self._add_entry(1, "Char delay (sec):", "interval", str(p.get("interval", 0.02)))
            self._add_entry(
                2, "Wait after action (sec):", "wait_after", str(p.get("wait_after", 0))
            )
        elif t == "wait":
            self._random_var = tk.BooleanVar(value=bool(p.get("random")))
            self._add_entry(0, "Wait seconds:", "seconds", str(p.get("seconds", 1.0)))
            ttk.Checkbutton(self.fields_frame, text="Random delay", variable=self._random_var).grid(
                row=1, column=0, columnspan=2, sticky="w", pady=2
            )
            self._add_entry(2, "Random min (sec):", "random_min", str(p.get("random_min", 0.2)))
            self._add_entry(3, "Random max (sec):", "random_max", str(p.get("random_max", 1.2)))
        elif t == "scroll":
            x_val = "" if p.get("x") is None else str(p.get("x"))
            y_val = "" if p.get("y") is None else str(p.get("y"))
            self._add_entry(0, "X (blank = current cursor):", "x", x_val)
            self._add_entry(1, "Y (blank = current cursor):", "y", y_val)
            self._add_entry(2, "Notches (+ up / - down):", "amount", str(p.get("amount", -3)))
            self._add_entry(
                3, "Wait after action (sec):", "wait_after", str(p.get("wait_after", 0))
            )
        elif t in ("window_move", "window_resize", "window_activate"):
            self._add_entry(
                0, "Window (blank = macro target):", "window", str(p.get("window", "")), width=28
            )
            if t == "window_move":
                self._add_entry(1, "Screen X:", "x", str(p.get("x", 0)))
                self._add_entry(2, "Screen Y:", "y", str(p.get("y", 0)))
            elif t == "window_resize":
                self._add_entry(1, "Width (px):", "width", str(p.get("width", 1280)))
                self._add_entry(2, "Height (px):", "height", str(p.get("height", 720)))
            self._add_entry(
                3, "Wait after action (sec):", "wait_after", str(p.get("wait_after", 0))
            )
        elif t == "run_command":
            self._add_entry(0, "Command:", "command", str(p.get("command", "")), width=34)
            self._add_check(
                1,
                "Wait for it to finish",
                "wait",
                str(p.get("wait", "")).lower() in ("1", "true", "yes"),
            )
            self._add_check(
                2,
                "Show a console window",
                "show_window",
                str(p.get("show_window", "")).lower() in ("1", "true", "yes"),
            )
            self._add_entry(
                3, "Wait after action (sec):", "wait_after", str(p.get("wait_after", 0))
            )
        elif t == "open_url":
            self._add_entry(0, "URL:", "url", str(p.get("url", "")), width=34)
            self._add_entry(
                1, "Wait after action (sec):", "wait_after", str(p.get("wait_after", 0))
            )
        elif t == "condition":
            self._add_combo(0, "Check:", "check", ["image", "text"], str(p.get("check", "image")))
            self._add_entry(1, "Confidence (%):", "confidence", self._confidence_text(p))
            self._add_entry(
                2,
                "Text to find (check = text):",
                "target_text",
                str(p.get("target_text", "")),
                width=28,
            )
            self._add_entry(
                3,
                "Template path (blank = macro image):",
                "template_path",
                str(p.get("template_path", "")),
                width=28,
            )
            self._then_actions = actions_from_raw(p.get("then"))
            self._else_actions = actions_from_raw(p.get("else"))
            self._sub_listboxes: Dict[str, tk.Listbox] = {}
            next_row = 4
            for label_text, key in (
                ("THEN steps (when found):", "then"),
                ("ELSE steps (when missing):", "else"),
            ):
                ttk.Label(self.fields_frame, text=label_text).grid(
                    row=next_row, column=0, columnspan=2, sticky="w", pady=(6, 0)
                )
                next_row += 1
                lb = tk.Listbox(self.fields_frame, height=3)
                style_listbox(lb)
                lb.grid(row=next_row, column=0, columnspan=2, sticky="ew", pady=2)
                self._sub_listboxes[key] = lb
                next_row += 1
                btns = ttk.Frame(self.fields_frame)
                btns.grid(row=next_row, column=0, columnspan=2, sticky="ew", pady=(0, 2))
                ttk.Button(
                    btns,
                    text=button_text("＋", "Add Step"),
                    command=lambda k=key: self._add_sub_action(k),
                ).pack(side=tk.LEFT, padx=2)
                ttk.Button(
                    btns,
                    text=button_text("✎", "Edit Step"),
                    command=lambda k=key: self._edit_sub_action(k),
                ).pack(side=tk.LEFT, padx=2)
                ttk.Button(
                    btns,
                    text=button_text("✕", "Remove Step"),
                    command=lambda k=key: self._remove_sub_action(k),
                ).pack(side=tk.LEFT, padx=2)
                next_row += 1
            self._refresh_sub_listboxes()
        elif t == "set_variable":
            self._add_entry(0, "Variable name:", "var", str(p.get("var", "")))
            self._add_entry(1, "Value (may use {var}):", "value", str(p.get("value", "")), width=28)
        elif t == "capture_text":
            self._add_entry(0, "Variable name:", "var", str(p.get("var", "")))
            self._add_entry(1, "OCR confidence (%):", "confidence", self._confidence_text(p))
        elif t == "webhook":
            url_ent = self._add_entry(
                0, "Webhook URL ({var} supported):", "url", str(p.get("url", "")), width=34
            )
            ToolTip(
                url_ent,
                "Sends a message to a Discord channel via webhook. "
                "{variable} placeholders are substituted.",
            )
            self._add_text(
                1, "Message content ({var} supported):", "content", str(p.get("content", ""))
            )
            self._add_entry(
                2,
                "Override username (blank = default):",
                "username",
                str(p.get("username", "")),
                width=28,
            )
            self._add_entry(
                3, "Embed title:", "embed_title", str(p.get("embed_title", "")), width=28
            )
            self._add_text(
                4,
                "Embed description ({var} supported):",
                "embed_description",
                str(p.get("embed_description", "")),
                height=3,
            )
            color_ent = self._add_entry(
                5,
                "Embed color (hex, blank = default):",
                "embed_color",
                str(p.get("embed_color", "")),
                width=12,
            )
            swatch = tk.Label(self.fields_frame, width=4, bg=PALETTE["input_bg"], relief="solid")
            swatch.grid(row=5, column=2, padx=(0, 8), sticky="w")

            def _update_swatch(*_args):
                value = webhook_color_int(color_ent.get())
                swatch.config(bg=f"#{value:06x}" if value is not None else PALETTE["input_bg"])

            color_ent.bind("<KeyRelease>", _update_swatch)
            _update_swatch()
            self._add_entry(
                6, "Wait after action (sec):", "wait_after", str(p.get("wait_after", 0))
            )

        if getattr(self, "_ui_ready", False):
            self._resize_to_content()

    # ------------------------------------------------- condition sub-actions
    @staticmethod
    def _confidence_text(p: Dict[str, Any]) -> str:
        try:
            return str(round(float(p.get("confidence", 0.85)) * 100))
        except (TypeError, ValueError):
            return "85"

    def _sub_list(self, key: str) -> List[Action]:
        attr = "_then_actions" if key == "then" else "_else_actions"
        actions = getattr(self, attr, None)
        if actions is None:
            actions = []
            setattr(self, attr, actions)
        return actions

    def _refresh_sub_listboxes(self):
        for key, lb in (getattr(self, "_sub_listboxes", None) or {}).items():
            lb.delete(0, tk.END)
            for a in self._sub_list(key):
                try:
                    lb.insert(tk.END, a.summary())
                except Exception:
                    lb.insert(tk.END, str(getattr(a, "type", "?")))

    def _after_sub_dialog(self, dlg: "ActionEditorDialog"):
        if self.winfo_exists():
            self.deiconify()
            self.lift()
            self.grab_set()
        return dlg.result

    def _add_sub_action(self, key: str):
        dlg = ActionEditorDialog(self, depth=self._depth + 1)
        self.wait_window(dlg)
        result = self._after_sub_dialog(dlg)
        if result:
            self._sub_list(key).append(result)
            self._refresh_sub_listboxes()

    def _edit_sub_action(self, key: str):
        lb = (getattr(self, "_sub_listboxes", None) or {}).get(key)
        if lb is None or not lb.curselection():
            return
        idx = lb.curselection()[0]
        actions = self._sub_list(key)
        if not 0 <= idx < len(actions):
            return
        dlg = ActionEditorDialog(self, existing_action=actions[idx], depth=self._depth + 1)
        self.wait_window(dlg)
        result = self._after_sub_dialog(dlg)
        if result:
            actions[idx] = result
            self._refresh_sub_listboxes()

    def _remove_sub_action(self, key: str):
        lb = (getattr(self, "_sub_listboxes", None) or {}).get(key)
        if lb is None or not lb.curselection():
            return
        idx = lb.curselection()[0]
        actions = self._sub_list(key)
        if 0 <= idx < len(actions):
            del actions[idx]
            self._refresh_sub_listboxes()

    def _save(self):
        t = self._current_type()
        params: Dict[str, Any] = {}
        float_keys = {
            "duration",
            "interval",
            "seconds",
            "scan_confidence",
            "wait_after",
            "retry_timeout",
            "retry_interval",
            "random_min",
            "random_max",
        }
        try:
            for k, ent in self.entries.items():
                val = ent.get().strip()
                if k in ("x", "y"):
                    params[k] = int(val) if val != "" else None
                elif k in ("clicks", "offset_x", "offset_y", "width", "height", "amount"):
                    params[k] = int(val) if val != "" else 0
                elif k == "scan_confidence":
                    params[k] = max(0.0, min(1.0, float(val) / 100.0)) if val != "" else 0.0
                elif k == "confidence":
                    params[k] = max(0.0, min(1.0, float(val) / 100.0)) if val != "" else 0.85
                elif k in float_keys:
                    params[k] = float(val) if val != "" else 0.0
                else:
                    params[k] = ent.get()
            for k, txt in self.texts.items():
                params[k] = txt.get("1.0", "end").rstrip("\n")
            for k, cb in self.combos.items():
                params[k] = cb.get()
            for k, var in self.checks.items():
                params[k] = "yes" if var.get() else "no"
        except ValueError:
            messagebox.showerror(
                "Invalid Input", "Please enter valid numbers for numeric fields.", parent=self
            )
            return

        if t == "wait":
            if self._random_var is not None and self._random_var.get():
                params["random"] = True
            else:
                params.pop("random", None)
        else:
            for key in ("random_min", "random_max", "seconds"):
                if t != "wait":
                    params.pop(key, None)

        if t in ("mouse_click", "mouse_move", "mouse_down", "mouse_up"):
            if self._use_macro_image_var.get():
                params["use_macro_image"] = True
            else:
                params.pop("use_macro_image", None)
        else:
            for key in (
                "scan_confidence",
                "offset_x",
                "offset_y",
                "retry_timeout",
                "retry_interval",
            ):
                params.pop(key, None)

        # Drop zero-valued optional timing fields for tidier summaries.
        for key in ("wait_after", "retry_timeout"):
            if not params.get(key):
                params.pop(key, None)

        if t == "condition":
            params["then"] = [asdict(a) for a in getattr(self, "_then_actions", None) or []]
            params["else"] = [asdict(a) for a in getattr(self, "_else_actions", None) or []]
        else:
            for key in ("then", "else", "check", "target_text", "template_path"):
                params.pop(key, None)
        if t not in ("condition", "capture_text"):
            params.pop("confidence", None)
        if t not in ("set_variable", "capture_text"):
            params.pop("var", None)

        self.result = Action(type=t, params=params)
        self.destroy()


class TriggerAdvancedDialog(tk.Toplevel):
    """U5/U2/U14: extra templates, match modes, regex, fire-once, hotkeys,
    stop conditions and action delays."""

    def __init__(self, parent, macro: Macro, profile_name: str):
        super().__init__(parent)
        self.configure(bg=PALETTE["bg"])
        self.title(f"Advanced Trigger - {macro.name}")
        self.transient(parent)
        self.grab_set()
        self.macro = macro
        self.profile_name = profile_name
        self.result = False

        trig = macro.trigger
        self._extras: List[str] = list(trig.template_paths)

        ttk.Label(self, text="Trigger mode:").grid(row=0, column=0, sticky="w", padx=10, pady=4)
        self.mode_var = tk.StringVar(value=trigger_mode_label(trig.mode))
        ttk.Combobox(
            self,
            textvariable=self.mode_var,
            state="readonly",
            width=22,
            values=trigger_mode_labels(),
        ).grid(row=0, column=1, sticky="w", padx=10, pady=4)

        ttk.Label(self, text="Match mode (multiple templates):").grid(
            row=1, column=0, sticky="w", padx=10, pady=4
        )
        self.match_var = tk.StringVar(value=trig.match_mode)
        ttk.Combobox(
            self, textvariable=self.match_var, state="readonly", width=10, values=["any", "all"]
        ).grid(row=1, column=1, sticky="w", padx=10, pady=4)

        self.regex_var = tk.BooleanVar(value=trig.regex)
        ttk.Checkbutton(self, text="Treat text trigger as regex", variable=self.regex_var).grid(
            row=2, column=0, columnspan=2, sticky="w", padx=10, pady=2
        )
        self.fire_once_var = tk.BooleanVar(value=trig.fire_once)
        ttk.Checkbutton(self, text="Fire once, then stop", variable=self.fire_once_var).grid(
            row=3, column=0, columnspan=2, sticky="w", padx=10, pady=2
        )

        ttk.Label(self, text="Extra template images:").grid(
            row=4, column=0, columnspan=2, sticky="w", padx=10, pady=(10, 2)
        )
        self.tpl_list = tk.Listbox(self, height=4)
        style_listbox(self.tpl_list)
        self.tpl_list.grid(row=5, column=0, columnspan=2, sticky="ew", padx=10)
        for p in self._extras:
            self.tpl_list.insert(tk.END, p)
        tpl_btns = ttk.Frame(self)
        tpl_btns.grid(row=6, column=0, columnspan=2, sticky="ew", padx=10, pady=(6, 4))
        ttk.Button(
            tpl_btns, text=button_text("＋", "Add Image File..."), command=self._add_image
        ).pack(side=tk.LEFT, padx=2)
        ttk.Button(
            tpl_btns, text=button_text("⬚", "Capture Region..."), command=self._capture_region
        ).pack(side=tk.LEFT, padx=2)
        ttk.Button(
            tpl_btns, text=button_text("✕", "Remove Selected"), command=self._remove_image
        ).pack(side=tk.LEFT, padx=2)

        ttk.Label(self, text="Max cycles (0 = unlimited):").grid(
            row=7, column=0, sticky="w", padx=10, pady=6
        )
        self.max_cycles_var = tk.StringVar(value=str(trig.max_cycles))
        ttk.Entry(self, textvariable=self.max_cycles_var, width=12).grid(
            row=7, column=1, sticky="w", padx=10, pady=6
        )

        ttk.Label(self, text="Stop after minutes (0 = off):").grid(
            row=8, column=0, sticky="w", padx=10, pady=6
        )
        self.stop_minutes_var = tk.StringVar(value=str(round(trig.stop_after_seconds / 60.0, 2)))
        ttk.Entry(self, textvariable=self.stop_minutes_var, width=12).grid(
            row=8, column=1, sticky="w", padx=10, pady=6
        )

        ttk.Label(self, text="Delay between actions (sec):").grid(
            row=9, column=0, sticky="w", padx=10, pady=6
        )
        self.action_delay_var = tk.StringVar(value=str(trig.action_delay))
        ttk.Entry(self, textvariable=self.action_delay_var, width=12).grid(
            row=9, column=1, sticky="w", padx=10, pady=6
        )

        ttk.Label(self, text="Macro hotkey (e.g. ctrl+shift+f8):").grid(
            row=10, column=0, sticky="w", padx=10, pady=6
        )
        self.hotkey_var = tk.StringVar(value=macro.hotkey)
        ttk.Entry(self, textvariable=self.hotkey_var, width=22).grid(
            row=10, column=1, sticky="w", padx=10, pady=6
        )

        btns = ttk.Frame(self)
        btns.grid(row=11, column=0, columnspan=2, pady=(12, 10))
        ttk.Button(btns, text=button_text("✓", "Apply"), command=self._apply).pack(
            side=tk.LEFT, padx=6
        )
        ttk.Button(btns, text=button_text("✕", "Cancel"), command=self.destroy).pack(
            side=tk.LEFT, padx=6
        )

        apply_dark_titlebar(self)
        center_on_parent(self)

    def _capture_region(self):
        """Snip a screen area and store it as an extra template image."""
        save_dir = profile_asset_dir(self.profile_name)
        res = RegionSelector(self).snip(save_prefix="extra", save_dir=abs_path(save_dir))
        if not res:
            return
        _rect, path = res
        rel = rel_path(path)
        if rel not in self._extras:
            self._extras.append(rel)
            self.tpl_list.insert(tk.END, rel)

    def _add_image(self):
        paths = filedialog.askopenfilenames(
            parent=self,
            title="Add template images",
            filetypes=[("Images", "*.png *.jpg *.jpeg *.bmp"), ("All files", "*.*")],
        )
        if not paths:
            return
        dest_dir = profile_asset_dir(self.profile_name)
        os.makedirs(dest_dir, exist_ok=True)
        for src in paths:
            try:
                target = unique_path(dest_dir, os.path.basename(src))
                with open(src, "rb") as fh_in, open(target, "wb") as fh_out:
                    fh_out.write(fh_in.read())
                rel = rel_path(target)
            except OSError:
                continue
            if rel not in self._extras:
                self._extras.append(rel)
                self.tpl_list.insert(tk.END, rel)

    def _remove_image(self):
        sel = self.tpl_list.curselection()
        if not sel:
            return
        idx = sel[0]
        self.tpl_list.delete(idx)
        del self._extras[idx]

    def _apply(self):
        trig = self.macro.trigger
        try:
            max_cycles = int(float(self.max_cycles_var.get() or 0))
            stop_minutes = float(self.stop_minutes_var.get() or 0)
            action_delay = float(self.action_delay_var.get() or 0)
        except ValueError:
            messagebox.showerror(
                "Invalid Input",
                "Max cycles, stop minutes and action delay must be numbers.",
                parent=self,
            )
            return

        trig.mode = trigger_mode_key(self.mode_var.get())
        trig.match_mode = self.match_var.get()
        trig.regex = bool(self.regex_var.get())
        trig.fire_once = bool(self.fire_once_var.get())
        trig.template_paths = list(self._extras)
        trig.max_cycles = max(0, max_cycles)
        trig.stop_after_seconds = max(0.0, stop_minutes * 60.0)
        trig.action_delay = max(0.0, action_delay)
        self.macro.hotkey = self.hotkey_var.get().strip()
        self.result = True
        self.destroy()


class MatchPreviewDialog(tk.Toplevel):
    """U1: show confidence, match position and cropped preview."""

    def __init__(self, parent, title: str, result: Dict[str, Any]):
        super().__init__(parent)
        self.configure(bg=PALETTE["bg"])
        self.title(title)
        self.transient(parent)
        self.grab_set()
        self._images = []

        found = result.get("found")
        conf = result.get("confidence", 0.0)
        status = "MATCH" if found else "NO MATCH"
        color = PALETTE["success"] if found else PALETTE["danger"]
        tk.Label(
            self,
            text=f"{status}   confidence {conf * 100:.0f}%",
            fg=color,
            bg=PALETTE["bg"],
            font=("Segoe UI", 12, "bold"),
        ).pack(anchor="w", padx=12, pady=(12, 4))

        pos = result.get("position")
        if pos:
            ttk.Label(self, text=f"Match center: {pos}").pack(anchor="w", padx=12)
        if result.get("error"):
            ttk.Label(self, text=result["error"], foreground=PALETTE["warning"]).pack(
                anchor="w", padx=12, pady=2
            )

        img_frame = ttk.Frame(self)
        img_frame.pack(fill=tk.BOTH, expand=True, padx=12, pady=8)

        template = result.get("template")
        crop = result.get("crop")
        if template is not None:
            self._add_image(img_frame, template, "Template", 0)
        if crop is not None:
            self._add_image(img_frame, crop, "Screen crop", 1)
        if template is None and crop is None:
            ttk.Label(img_frame, text="No image preview available for this trigger.").pack(pady=20)

        ttk.Button(self, text=button_text("✕", "Close"), command=self.destroy).pack(pady=10)
        apply_dark_titlebar(self)
        center_on_parent(self)

    def _add_image(self, parent, bgr, label: str, col: int):
        try:
            from PIL import Image, ImageTk

            rgb = cv2.cvtColor(bgr, cv2.COLOR_BGR2RGB)
            img = Image.fromarray(rgb)
            max_w = 320
            if img.width > max_w:
                ratio = max_w / float(img.width)
                img = img.resize((max_w, max(1, int(img.height * ratio))), Image.LANCZOS)
            photo = ImageTk.PhotoImage(img)
            self._images.append(photo)
            frame = ttk.Frame(parent)
            frame.grid(row=0, column=col, padx=8)
            ttk.Label(frame, text=label).pack()
            tk.Label(frame, image=photo, bg=PALETTE["input_bg"]).pack(pady=4)
        except Exception:
            pass


class HealthDialog(tk.Toplevel):
    """U6: pre-run validation report."""

    def __init__(self, parent, title: str, issues: List[str]):
        super().__init__(parent)
        self.configure(bg=PALETTE["bg"])
        self.title(title)
        self.geometry("560x320")
        self.transient(parent)
        self.grab_set()

        if issues:
            tk.Label(
                self,
                text=f"{len(issues)} issue(s) found",
                fg=PALETTE["warning"],
                bg=PALETTE["bg"],
                font=("Segoe UI", 11, "bold"),
            ).pack(anchor="w", padx=12, pady=(12, 4))
        else:
            tk.Label(
                self,
                text="No issues found. This macro looks healthy.",
                fg=PALETTE["success"],
                bg=PALETTE["bg"],
                font=("Segoe UI", 11, "bold"),
            ).pack(anchor="w", padx=12, pady=(12, 4))

        box = tk.Listbox(self)
        style_listbox(box)
        box.pack(fill=tk.BOTH, expand=True, padx=12, pady=8)
        for issue in issues or ["All checks passed."]:
            box.insert(tk.END, f"• {issue}")

        ttk.Button(self, text=button_text("✕", "Close"), command=self.destroy).pack(pady=10)
        apply_dark_titlebar(self)
        center_on_parent(self, 560, 320)


class StatsDialog(tk.Toplevel):
    """Proposal #14: per-macro run statistics for the current profile."""

    def __init__(self, parent, profile_name: str, macros: List[Macro]):
        super().__init__(parent)
        self.configure(bg=PALETTE["bg"])
        self.title(f"Run Statistics - {profile_name}")
        self.geometry("620x360")
        self.transient(parent)
        self.grab_set()
        self._profile_name = profile_name
        self._macros = macros

        self.tree = ttk.Treeview(
            self,
            columns=("name", "runs", "ok", "fail", "avg", "last"),
            show="headings",
            selectmode="none",
        )
        for col, text, width, anchor in (
            ("name", "Macro", 200, "w"),
            ("runs", "Runs", 60, "center"),
            ("ok", "OK", 60, "center"),
            ("fail", "Fail", 60, "center"),
            ("avg", "Avg (s)", 70, "center"),
            ("last", "Last Run", 80, "center"),
        ):
            self.tree.heading(col, text=text)
            self.tree.column(col, width=width, anchor=anchor)
        scroll = ttk.Scrollbar(self, orient=tk.VERTICAL, command=self.tree.yview)
        self.tree.configure(yscrollcommand=scroll.set)
        scroll.pack(side=tk.RIGHT, fill=tk.Y, padx=(0, 8), pady=8)
        self.tree.pack(fill=tk.BOTH, expand=True, padx=8, pady=8)

        btns = ttk.Frame(self)
        btns.pack(fill=tk.X, padx=8, pady=(0, 10))
        ttk.Button(btns, text=button_text("↻", "Refresh"), command=self._load).pack(
            side=tk.LEFT, padx=2
        )
        ttk.Button(btns, text=button_text("⌫", "Reset Stats"), command=self._reset).pack(
            side=tk.LEFT, padx=2
        )
        ttk.Button(btns, text=button_text("✕", "Close"), command=self.destroy).pack(
            side=tk.RIGHT, padx=2
        )

        self._load()
        apply_dark_titlebar(self)
        center_on_parent(self, 620, 360)

    @staticmethod
    def _fmt_last(ts: float) -> str:
        if not ts:
            return "—"
        delta = max(0.0, time.time() - ts)
        if delta < 60:
            return f"{int(delta)}s"
        if delta < 3600:
            return f"{int(delta // 60)}m"
        if delta < 86400:
            return f"{int(delta // 3600)}h"
        return f"{int(delta // 86400)}d"

    def _load(self):
        snapshot = stats.counters().get(self._profile_name, {})
        self.tree.delete(*self.tree.get_children())
        for macro in self._macros:
            entry = snapshot.get(macro.name, {})
            runs = int(entry.get("runs", 0) or 0)
            ok = int(entry.get("successes", 0) or 0)
            fail = int(entry.get("failures", 0) or 0)
            total = float(entry.get("total_seconds", 0.0) or 0.0)
            avg = f"{total / runs:.2f}" if runs else "—"
            last = self._fmt_last(float(entry.get("last_run", 0.0) or 0.0))
            self.tree.insert("", tk.END, values=(macro.name, runs, ok, fail, avg, last))

    def _reset(self):
        if not messagebox.askyesno(
            "Reset Stats",
            f"Clear run statistics for profile '{self._profile_name}'?",
            parent=self,
        ):
            return
        stats.reset(self._profile_name)
        self._load()


class WindowPickerDialog(tk.Toplevel):
    """U10: choose a window from a list or click it on screen."""

    def __init__(self, parent):
        super().__init__(parent)
        self.configure(bg=PALETTE["bg"])
        self.title("Pick Target Window")
        self.geometry("640x420")
        self.transient(parent)
        self.grab_set()
        self.result: Optional[str] = None
        self._rows: List[Tuple[str, str]] = []

        top = ttk.Frame(self)
        top.pack(fill=tk.X, padx=10, pady=8)
        ttk.Label(top, text="Filter:").pack(side=tk.LEFT)
        self.filter_var = tk.StringVar()
        self.filter_var.trace_add("write", lambda *_a: self._render())
        ttk.Entry(top, textvariable=self.filter_var, width=30).pack(side=tk.LEFT, padx=6)
        ttk.Button(top, text=button_text("↻", "Refresh"), command=self._load).pack(
            side=tk.LEFT, padx=4
        )
        ttk.Button(top, text=button_text("⌖", "Pick on Screen"), command=self._pick_screen).pack(
            side=tk.LEFT, padx=4
        )

        self.use_process_var = tk.BooleanVar(value=False)
        ttk.Checkbutton(
            self,
            text="Target by process name (auto-detect the window later)",
            variable=self.use_process_var,
        ).pack(anchor="w", padx=10)

        self.listbox = tk.Listbox(self)
        style_listbox(self.listbox)
        self.listbox.pack(fill=tk.BOTH, expand=True, padx=10, pady=8)
        self.listbox.bind("<Double-1>", lambda _e: self._choose())

        btns = ttk.Frame(self)
        btns.pack(fill=tk.X, padx=10, pady=8)
        ttk.Button(btns, text=button_text("✓", "Use Selected"), command=self._choose).pack(
            side=tk.RIGHT, padx=4
        )
        ttk.Button(btns, text=button_text("✕", "Cancel"), command=self.destroy).pack(
            side=tk.RIGHT, padx=4
        )

        self._load()
        apply_dark_titlebar(self)
        center_on_parent(self, 640, 420)

    def _load(self):
        self._rows = ScreenCapture.list_windows_detailed()
        self._render()

    def _render(self):
        query = self.filter_var.get().strip().lower()
        self.listbox.delete(0, tk.END)
        for title, process in self._rows:
            if query and query not in title.lower() and query not in process.lower():
                continue
            self.listbox.insert(tk.END, f"{title}   [{process or 'unknown'}]")

    def _selected_row(self) -> Optional[Tuple[str, str]]:
        sel = self.listbox.curselection()
        if not sel:
            return None
        text = self.listbox.get(sel[0])
        for title, process in self._rows:
            if text.startswith(title) and (process or "unknown") in text:
                return title, process
        return None

    def _choose(self):
        row = self._selected_row()
        if not row:
            messagebox.showinfo("No Selection", "Select a window first.", parent=self)
            return
        title, process = row
        if self.use_process_var.get() and process:
            self.result = f"proc:{process}"
        else:
            self.result = title
        self.destroy()

    def _pick_screen(self):
        picker = PointPicker(self)
        xy = picker.pick()
        if self.winfo_exists():
            self.deiconify()
            self.lift()
            self.grab_set()
        if not xy:
            return
        hwnd = ScreenCapture.window_at_point(*xy)
        if not hwnd:
            messagebox.showinfo("No Window", "No window found at that point.", parent=self)
            return
        try:
            import win32gui

            title = win32gui.GetWindowText(hwnd).strip()
        except Exception:
            title = ""
        process = ScreenCapture.window_process_name(hwnd)
        if self.use_process_var.get() and process:
            self.result = f"proc:{process}"
        else:
            self.result = title
        self.destroy()


class ImportDialog(tk.Toplevel):
    """Paste panel for a Base64 import string."""

    def __init__(self, parent):
        super().__init__(parent)
        self.configure(bg=PALETTE["bg"])
        self.title("Import Profile / Macro")
        self.geometry("640x360")
        self.transient(parent)
        self.grab_set()
        self.result: Optional[str] = None

        ttk.Label(
            self,
            text="Paste an exported Base64 string (profile or single macro):",
        ).pack(anchor="w", padx=10, pady=(10, 4))

        self.text = tk.Text(self, wrap=tk.CHAR, height=12)
        style_text(self.text, font=("Consolas", 9))
        self.text.pack(fill=tk.BOTH, expand=True, padx=10, pady=4)

        btns = ttk.Frame(self)
        btns.pack(fill=tk.X, padx=10, pady=10)
        ttk.Button(btns, text=button_text("⬇", "Import"), command=self._ok).pack(
            side=tk.RIGHT, padx=4
        )
        ttk.Button(btns, text=button_text("✕", "Cancel"), command=self.destroy).pack(
            side=tk.RIGHT, padx=4
        )

        apply_dark_titlebar(self)
        center_on_parent(self, 640, 360)

    def _ok(self):
        value = self.text.get("1.0", tk.END).strip()
        if not value:
            messagebox.showwarning("Empty", "Paste a Base64 import string first.", parent=self)
            return
        self.result = value
        self.destroy()


class ExportDialog(tk.Toplevel):
    """Shows the Base64 export with copy / save options."""

    def __init__(self, parent, title: str, content: str):
        super().__init__(parent)
        self.configure(bg=PALETTE["bg"])
        self.title(title)
        self.geometry("760x420")
        self.transient(parent)
        self.grab_set()
        self._content = content

        ttk.Label(
            self,
            text="Copy this string, or save it to a .txt file. It contains all used images.",
        ).pack(anchor="w", padx=10, pady=(10, 4))

        self.text = tk.Text(self, wrap=tk.CHAR, height=16)
        style_text(self.text, font=("Consolas", 9))
        self.text.insert("1.0", content)
        self.text.pack(fill=tk.BOTH, expand=True, padx=10, pady=4)

        btns = ttk.Frame(self)
        btns.pack(fill=tk.X, padx=10, pady=10)
        ttk.Button(btns, text=button_text("⎘", "Copy to Clipboard"), command=self._copy).pack(
            side=tk.LEFT, padx=4
        )
        ttk.Button(btns, text=button_text("⤓", "Save to File..."), command=self._save_file).pack(
            side=tk.LEFT, padx=4
        )
        ttk.Button(btns, text=button_text("✕", "Close"), command=self.destroy).pack(
            side=tk.RIGHT, padx=4
        )

        apply_dark_titlebar(self)
        center_on_parent(self, 760, 420)

    def _copy(self):
        self.clipboard_clear()
        self.clipboard_append(self._content)
        self.update()

    def _save_file(self):
        path = filedialog.asksaveasfilename(
            parent=self,
            title="Save Export",
            defaultextension=".txt",
            filetypes=[("Text file", "*.txt"), ("All files", "*.*")],
        )
        if not path:
            return
        with open(path, "w", encoding="utf-8") as fh:
            fh.write(self._content)


class SettingsDialog(tk.Toplevel):
    """Global application settings editor."""

    def __init__(self, parent, current: Dict[str, Any], input_methods: List[str]):
        super().__init__(parent)
        self.configure(bg=PALETTE["bg"])
        self.title("App Settings")
        self.resizable(False, False)
        self.transient(parent)
        self.grab_set()
        self.result: Optional[Dict[str, Any]] = None

        frame = ttk.Frame(self, padding=14)
        frame.pack(fill=tk.BOTH, expand=True)

        self.grayscale_var = tk.BooleanVar(value=bool(current.get("grayscale_matching", True)))
        ttk.Checkbutton(
            frame,
            text="Grayscale image matching (faster, recommended)",
            variable=self.grayscale_var,
        ).grid(row=0, column=0, columnspan=2, sticky="w", pady=(0, 8))

        self.multi_scale_var = tk.BooleanVar(value=bool(current.get("multi_scale_matching", True)))
        multi_scale_cb = ttk.Checkbutton(
            frame,
            text="Multi-scale matching",
            variable=self.multi_scale_var,
        )
        multi_scale_cb.grid(row=1, column=0, columnspan=2, sticky="w", pady=(0, 8))
        ToolTip(
            multi_scale_cb,
            "If a template misses at its native size, retry at 90% and 110%. "
            "Helps when the target window was resized. Slightly slower.",
        )

        self.confirm_delete_var = tk.BooleanVar(value=bool(current.get("confirm_delete", True)))
        ttk.Checkbutton(
            frame,
            text="Confirm before deleting profiles/macros",
            variable=self.confirm_delete_var,
        ).grid(row=2, column=0, columnspan=2, sticky="w", pady=(0, 8))

        self._entries: Dict[str, tk.Entry] = {}

        def add_entry(row: int, label: str, key: str, default: Any):
            ttk.Label(frame, text=label).grid(row=row, column=0, sticky="w", pady=3)
            ent = ttk.Entry(frame, width=22)
            raw = current.get(key, default)
            if key == "default_confidence":
                raw = round(float(raw) * 100)
            ent.insert(0, str(raw))
            ent.grid(row=row, column=1, sticky="w", padx=6, pady=3)
            self._entries[key] = ent

        add_entry(3, "Capture interval (sec):", "capture_interval", 0.12)
        add_entry(4, "Default confidence (%):", "default_confidence", 85.0)
        add_entry(5, "Default cooldown (sec):", "default_cooldown", 2.0)
        add_entry(6, "Default loop delay (sec):", "default_loop_delay", 0.5)
        add_entry(7, "Pause hotkey:", "pause_hotkey", "f9")
        add_entry(8, "Autosave interval (sec):", "autosave_seconds", 20)
        add_entry(9, "Max log entries:", "max_log_entries", 3000)

        ttk.Label(frame, text="Default input method:").grid(row=10, column=0, sticky="w", pady=3)
        self.method_var = tk.StringVar(
            value=input_method_label(current.get("default_input_method", "sendmessage_activate"))
        )
        ttk.Combobox(
            frame,
            textvariable=self.method_var,
            values=input_methods,
            state="readonly",
            width=26,
        ).grid(row=10, column=1, sticky="w", padx=6, pady=3)

        ttk.Label(frame, text="Theme:").grid(row=11, column=0, sticky="w", pady=3)
        self.theme_var = tk.StringVar(value=current.get("theme", DEFAULT_THEME))
        ttk.Combobox(
            frame,
            textvariable=self.theme_var,
            values=theme_names(),
            state="readonly",
            width=26,
        ).grid(row=11, column=1, sticky="w", padx=6, pady=3)

        btns = ttk.Frame(frame)
        btns.grid(row=12, column=0, columnspan=2, pady=(14, 0))
        ttk.Button(btns, text=button_text("✓", "Save"), command=self._save).pack(
            side=tk.LEFT, padx=6
        )
        ttk.Button(btns, text=button_text("✕", "Cancel"), command=self.destroy).pack(
            side=tk.LEFT, padx=6
        )

        apply_dark_titlebar(self)
        center_on_parent(self)

    def _save(self):
        data: Dict[str, Any] = {
            "grayscale_matching": bool(self.grayscale_var.get()),
            "multi_scale_matching": bool(self.multi_scale_var.get()),
            "confirm_delete": bool(self.confirm_delete_var.get()),
            "default_input_method": input_method_key(self.method_var.get()),
            "theme": self.theme_var.get(),
        }
        floats = {
            "capture_interval",
            "default_confidence",
            "default_cooldown",
            "default_loop_delay",
        }
        ints = {"autosave_seconds", "max_log_entries"}
        try:
            for key, ent in self._entries.items():
                val = ent.get().strip()
                if key == "default_confidence":
                    data[key] = max(0.0, min(1.0, float(val) / 100.0))
                elif key in floats:
                    data[key] = float(val)
                elif key in ints:
                    data[key] = int(float(val))
                else:
                    data[key] = val
        except ValueError:
            messagebox.showerror("Invalid Input", "Please enter valid numbers.", parent=self)
            return
        self.result = data
        self.destroy()
