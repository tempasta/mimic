"""Macro list tree, status ticking and macro CRUD (mixin for MacroApp)."""

import time
import tkinter as tk
from tkinter import ttk

from .themed_dialogs import messagebox, simpledialog
from typing import Tuple

from . import importexport, stats
from .models import Macro, MacroTrigger, trigger_mode_label
from .theme import PALETTE, button_text


class MacroListMixin:
    def _build_macro_list(self, left):
        # search_row = ttk.Frame(left)
        # search_row.pack(fill=tk.X, pady=(2, 2))
        # ttk.Label(search_row, text="Search:").pack(side=tk.LEFT)
        # self.macro_filter_var = tk.StringVar()
        # self.macro_filter_var.trace_add("write", lambda *_a: self._refresh_macro_list())
        # ttk.Entry(search_row, textvariable=self.macro_filter_var).pack(side=tk.LEFT, fill=tk.X, expand=True, padx=4)

        ttk.Label(left, text="Macros", font=("Segoe UI", 9, "bold")).pack(anchor="w")

        tree_frame = ttk.Frame(left)
        tree_frame.pack(fill=tk.BOTH, expand=True, pady=4)

        self.macro_tree = ttk.Treeview(
            tree_frame,
            columns=("on", "status", "name", "hotkey", "last", "mode"),
            show="headings",
            selectmode="browse",
            height=8,
        )
        for col, text, width, anchor in (
            ("on", "On", 32, "center"),
            ("status", "State", 66, "center"),
            ("name", "Macro Name", 118, "w"),
            ("hotkey", "Hotkey", 66, "center"),
            ("last", "Last Run", 62, "center"),
            ("mode", "Mode", 60, "center"),
        ):
            self.macro_tree.heading(col, text=text)
            self.macro_tree.column(col, width=width, anchor=anchor)

        self.macro_tree.tag_configure(
            "running", foreground=PALETTE["success_fg"], background=PALETTE["success_bg"]
        )
        self.macro_tree.tag_configure(
            "armed", foreground=PALETTE["armed_fg"], background=PALETTE["armed_bg"]
        )
        self.macro_tree.tag_configure(
            "cooldown", foreground=PALETTE["warning_fg"], background=PALETTE["warning_bg"]
        )
        self.macro_tree.tag_configure("stopped", foreground=PALETTE["muted"])
        self.macro_tree.tag_configure("disabled", foreground="#5b6675")

        tree_scroll = ttk.Scrollbar(tree_frame, orient=tk.VERTICAL, command=self.macro_tree.yview)
        self.macro_tree.configure(yscrollcommand=tree_scroll.set)
        tree_scroll.pack(side=tk.RIGHT, fill=tk.Y)

        self.macro_tree.pack(side=tk.LEFT, fill=tk.BOTH, expand=True)
        self.macro_tree.bind("<<TreeviewSelect>>", self._on_select_macro)
        self.macro_tree.bind("<Double-1>", lambda _e: self._toggle_selected())
        self.macro_tree.bind("<Button-1>", self._on_tree_press)
        self.macro_tree.bind("<B1-Motion>", self._on_tree_motion)
        self.macro_tree.bind("<ButtonRelease-1>", self._on_tree_release)

        toggle_card = ttk.LabelFrame(left, text="Selected Macro Control", padding=6)
        toggle_card.pack(fill=tk.X, pady=(4, 6))

        self.status_indicator_lbl = tk.Label(
            toggle_card,
            text="● OFF",
            fg=PALETTE["muted"],
            bg=PALETTE["bg"],
            font=("Segoe UI", 10, "bold"),
            anchor="w",
        )
        self.status_indicator_lbl.pack(side=tk.LEFT, padx=4)

        self.toggle_btn = ttk.Button(
            toggle_card, text=button_text("▶", "Start Macro"), command=self._toggle_selected
        )
        self.toggle_btn.pack(side=tk.RIGHT, padx=4)

    # --------------------------------------------------------- Tree / status
    def _on_tree_press(self, event):
        col = self.macro_tree.identify_column(event.x)
        row = self.macro_tree.identify_row(event.y)
        if col == "#1" and row:
            idx = int(row)
            if 0 <= idx < len(self.macros):
                self._push_undo()
                self.macros[idx].enabled = not self.macros[idx].enabled
                self._mark_dirty(True)
                self._refresh_macro_list()
                self._refresh_hotkeys()
            return "break"
        self._drag_item = row or None
        self._drag_y = event.y
        self._dragging = False

    def _on_tree_motion(self, event):
        if self._drag_item and abs(event.y - self._drag_y) > 10:
            self._dragging = True

    def _on_tree_release(self, event):
        if not self._dragging or not self._drag_item:
            self._drag_item = None
            return
        self._dragging = False
        src_row = self._drag_item
        self._drag_item = None
        dst_row = self.macro_tree.identify_row(event.y)
        if not dst_row or dst_row == src_row:
            return
        try:
            src = int(src_row)
            dst = int(dst_row)
        except ValueError:
            return
        if not (0 <= src < len(self.macros) and 0 <= dst < len(self.macros)):
            return
        self._push_undo()
        macro = self.macros.pop(src)
        self.macros.insert(dst, macro)
        self._mark_dirty(True)
        self._refresh_macro_list()

    def _tick_status_ui(self):
        try:
            for idx, m in enumerate(self.macros):
                iid = str(idx)
                if not self.macro_tree.exists(iid):
                    continue
                state = self.manager.get_state(m.name)
                cd = self.manager.cooldown_remaining(m.name)
                status_txt, tag = self._status_for(m, state, cd)
                last = m.last_run or self.manager.last_run_time(m.name)
                values = (
                    "✓" if m.enabled else "✗",
                    status_txt,
                    m.name,
                    m.hotkey or "—",
                    self._fmt_last(last),
                    trigger_mode_label(m.trigger.mode),
                )
                if self.macro_tree.item(iid, "values") != values:
                    self.macro_tree.item(iid, values=values, tags=(tag,))
            self._update_selected_indicator()
        except tk.TclError:
            pass
        self.after(250, self._tick_status_ui)

    @staticmethod
    def _fmt_last(ts: float) -> str:
        if not ts:
            return "—"
        try:
            delta = max(0.0, time.time() - ts)
        except Exception:
            return "—"
        if delta < 60:
            return f"{int(delta)}s"
        if delta < 3600:
            return f"{int(delta // 60)}m"
        if delta < 86400:
            return f"{int(delta // 3600)}h"
        return f"{int(delta // 86400)}d"

    def _status_for(self, m: Macro, state: str, cd: float) -> Tuple[str, str]:
        if not m.enabled:
            return "— off", "disabled"
        if state == "RUN":
            return "● RUN", "running"
        if state == "CD":
            return f"⏳ CD {cd:.1f}s", "cooldown"
        if state == "ON":
            return "● ON", "armed"
        return "○ OFF", "stopped"

    def _on_macro_ran(self, name: str):
        for m in self.macros:
            if m.name == name:
                m.last_run = time.time()
                break

    def _on_macro_state_change(self, _macro_name: str, _executing: bool):
        self.after(0, self._update_selected_indicator)

    def _update_selected_indicator(self):
        if not self.current_macro:
            self.status_indicator_lbl.config(text="● OFF", fg=PALETTE["muted"])
            self.toggle_btn.config(text=button_text("▶", "Start Macro"))
            return
        state = self.manager.get_state(self.current_macro.name)
        cd = self.manager.cooldown_remaining(self.current_macro.name)
        if state == "RUN":
            self.status_indicator_lbl.config(text="● RUN", fg=PALETTE["success"])
            self.toggle_btn.config(text=button_text("■", "Stop Macro"))
        elif state == "CD":
            self.status_indicator_lbl.config(text=f"⏳ CD ({cd:.1f}s)", fg=PALETTE["warning"])
            self.toggle_btn.config(text=button_text("■", "Stop Macro"))
        elif state == "ON":
            self.status_indicator_lbl.config(text="● ON", fg=PALETTE["accent"])
            self.toggle_btn.config(text=button_text("■", "Stop Macro"))
        else:
            self.status_indicator_lbl.config(text="● OFF", fg=PALETTE["muted"])
            self.toggle_btn.config(text=button_text("▶", "Start Macro"))

    def _refresh_macro_list(self):
        selected_idx = None
        if self.current_macro and self.current_macro in self.macros:
            selected_idx = self.macros.index(self.current_macro)
        query = (
            self.macro_filter_var.get().strip().lower() if hasattr(self, "macro_filter_var") else ""
        )

        for item in self.macro_tree.get_children():
            self.macro_tree.delete(item)

        for idx, m in enumerate(self.macros):
            if (
                query
                and query not in m.name.lower()
                and query not in trigger_mode_label(m.trigger.mode).lower()
            ):
                continue
            state = self.manager.get_state(m.name)
            cd = self.manager.cooldown_remaining(m.name)
            status_txt, tag = self._status_for(m, state, cd)
            last = m.last_run or self.manager.last_run_time(m.name)
            self.macro_tree.insert(
                "",
                tk.END,
                iid=str(idx),
                values=(
                    "✓" if m.enabled else "✗",
                    status_txt,
                    m.name,
                    m.hotkey or "—",
                    self._fmt_last(last),
                    trigger_mode_label(m.trigger.mode),
                ),
                tags=(tag,),
            )

        if selected_idx is not None and self.macro_tree.exists(str(selected_idx)):
            self.macro_tree.selection_set(str(selected_idx))

    # ----------------------------------------------------------- Macro CRUD
    def _new_macro(self):
        if not self.current_profile:
            messagebox.showinfo("No Profile", "Create or select a profile first.", parent=self)
            return
        name = simpledialog.askstring("New Macro", "Enter macro name:", parent=self)
        if not name or not name.strip():
            return
        self._push_undo()
        m = Macro(
            name=name.strip(),
            trigger=MacroTrigger(
                mode="image",
                confidence=float(self.settings.get("default_confidence", 0.85)),
                cooldown_seconds=float(self.settings.get("default_cooldown", 2.0)),
                loop_delay=float(self.settings.get("default_loop_delay", 0.5)),
                input_method=self.settings.get("default_input_method", "sendmessage_activate"),
            ),
        )
        self.macros.append(m)
        self.current_macro = m
        self._refresh_macro_list()
        self._load_macro_to_form(m)
        self._mark_dirty(True)

    def _duplicate_macro(self):
        if not self.current_macro:
            return
        self._push_undo()
        copy_macro = Macro.from_dict(self.current_macro.to_dict())
        existing = [m.name for m in self.macros]
        copy_macro.name = importexport.unique_macro_name(copy_macro.name, existing)
        idx = self.macros.index(self.current_macro)
        self.macros.insert(idx + 1, copy_macro)
        self.current_macro = copy_macro
        self._refresh_macro_list()
        self._load_macro_to_form(copy_macro)
        self._refresh_hotkeys()
        self._mark_dirty(True)
        self.log(f"Duplicated macro as '{copy_macro.name}'.")

    def _delete_macro(self):
        if not self.current_macro:
            return
        if self.settings.get("confirm_delete", True) and not messagebox.askyesno(
            "Delete Macro", f"Delete macro '{self.current_macro.name}'?", parent=self
        ):
            return
        self._push_undo()
        self.manager.stop(self.current_macro.name)
        if self.current_profile:
            stats.forget_macro(self.current_profile.name, self.current_macro.name)
        self.macros.remove(self.current_macro)
        self.current_macro = self.macros[0] if self.macros else None
        self._refresh_macro_list()
        if self.current_macro:
            self._load_macro_to_form(self.current_macro)
        else:
            self._clear_form()
        self._refresh_hotkeys()
        self._mark_dirty(True)

    def _on_select_macro(self, _event):
        sel = self.macro_tree.selection()
        if not sel:
            return
        try:
            idx = int(sel[0])
        except ValueError:
            return
        if 0 <= idx < len(self.macros):
            self.current_macro = self.macros[idx]
            self._load_macro_to_form(self.current_macro)
