"""Actions list box and action editing operations (mixin for MacroApp)."""

import copy
import tkinter as tk
from tkinter import ttk

from .dialogs import ActionEditorDialog
from .models import action_color_key
from .theme import PALETTE, style_listbox


class ActionsUIMixin:
    def _build_actions_box(self, right):
        act_box = ttk.LabelFrame(right, text="Actions", padding=8)
        act_box.pack(fill=tk.BOTH, expand=True, pady=(8, 6))

        a_btns = ttk.Frame(act_box)
        a_btns.pack(fill=tk.X, pady=(0, 4))
        for label, cmd in (
            ("＋ Add", self._add_action),
            ("✎ Edit", self._edit_action),
            ("✕ Remove", self._remove_action),
            ("▲ Up", lambda: self._move_action(-1)),
            ("▼ Down", lambda: self._move_action(1)),
            ("⧉ Dup", self._duplicate_action),
            ("⎘ Copy", self._copy_action),
            ("⎗ Paste", self._paste_action),
        ):
            ttk.Button(a_btns, text=label, command=cmd).pack(
                side=tk.LEFT, expand=True, fill=tk.X, padx=1
            )

        self.action_listbox = tk.Listbox(act_box, height=4)
        style_listbox(self.action_listbox, font=("Consolas", 9))
        self.action_listbox.configure(bg=PALETTE["log_bg"], activestyle="none", selectborderwidth=0)
        self.action_listbox.pack(fill=tk.BOTH, expand=True)
        self.action_listbox.bind("<Double-1>", lambda _e: self._edit_action())
        self.action_listbox.bind("<Delete>", lambda _e: self._remove_action())

    def _refresh_action_list(self):
        lb = self.action_listbox
        lb.delete(0, tk.END)
        if not self.current_macro:
            lb.insert(tk.END, "  No macro selected")
            lb.itemconfig(0, foreground=PALETTE["muted"], background=PALETTE["log_bg"])
            return
        actions = self.current_macro.actions
        if not actions:
            lb.insert(tk.END, "  No actions yet. Click “+ Add Action”")
            lb.itemconfig(0, foreground=PALETTE["muted"], background=PALETTE["log_bg"])
            return
        for i, a in enumerate(actions, start=1):
            label = f" {i:>2}  {a.icon}  {a.label:<16} {a.summary()}"
            lb.insert(tk.END, label)
            color = PALETTE.get(action_color_key(a.type), PALETTE["text"])
            bg = PALETTE["row_alt"] if i % 2 == 0 else PALETTE["log_bg"]
            lb.itemconfig(i - 1, foreground=color, background=bg)

    # ------------------------------------------------------------- Actions
    def _add_action(self):
        if not self.current_macro:
            return
        default_xy = None
        if self.current_macro.trigger.region:
            rx, ry, rw, rh = self.current_macro.trigger.region
            default_xy = (rx + rw // 2, ry + rh // 2)
        dlg = ActionEditorDialog(
            self,
            default_xy=default_xy,
            existing_action=None,
            macro_template_path=self.current_macro.trigger.template_path,
            window_origin=self._window_origin(),
        )
        self.wait_window(dlg)
        if dlg.result:
            self._push_undo()
            self.current_macro.actions.append(dlg.result)
            self._refresh_action_list()
            self._mark_dirty(True)

    def _edit_action(self):
        if not self.current_macro:
            return
        sel = self.action_listbox.curselection()
        if not sel:
            return
        idx = sel[0]
        existing = self.current_macro.actions[idx]
        default_xy = None
        if existing.params.get("x") is not None and existing.params.get("y") is not None:
            default_xy = (existing.params["x"], existing.params["y"])
        elif self.current_macro.trigger.region:
            rx, ry, rw, rh = self.current_macro.trigger.region
            default_xy = (rx + rw // 2, ry + rh // 2)
        dlg = ActionEditorDialog(
            self,
            default_xy=default_xy,
            existing_action=existing,
            macro_template_path=self.current_macro.trigger.template_path or "",
            window_origin=self._window_origin(),
        )
        self.wait_window(dlg)
        if dlg.result:
            self._push_undo()
            self.current_macro.actions[idx] = dlg.result
            self._refresh_action_list()
            self.action_listbox.selection_set(idx)
            self._mark_dirty(True)

    def _remove_action(self):
        if not self.current_macro:
            return
        sel = self.action_listbox.curselection()
        if not sel:
            return
        self._push_undo()
        del self.current_macro.actions[sel[0]]
        self._refresh_action_list()
        self._mark_dirty(True)

    def _move_action(self, delta: int):
        if not self.current_macro:
            return
        sel = self.action_listbox.curselection()
        if not sel:
            return
        idx = sel[0]
        new_idx = idx + delta
        acts = self.current_macro.actions
        if 0 <= new_idx < len(acts):
            self._push_undo()
            acts[idx], acts[new_idx] = acts[new_idx], acts[idx]
            self._refresh_action_list()
            self.action_listbox.selection_set(new_idx)
            self._mark_dirty(True)

    def _duplicate_action(self):
        if not self.current_macro:
            return
        sel = self.action_listbox.curselection()
        if not sel:
            return
        idx = sel[0]
        self._push_undo()
        clone = copy.deepcopy(self.current_macro.actions[idx])
        self.current_macro.actions.insert(idx + 1, clone)
        self._refresh_action_list()
        self.action_listbox.selection_set(idx + 1)
        self._mark_dirty(True)

    def _copy_action(self):
        if not self.current_macro:
            return
        sel = self.action_listbox.curselection()
        if not sel:
            return
        self._action_clipboard = copy.deepcopy(self.current_macro.actions[sel[0]])
        self.log("Action copied.")

    def _paste_action(self):
        if not self.current_macro or self._action_clipboard is None:
            return
        self._push_undo()
        sel = self.action_listbox.curselection()
        pos = (sel[0] + 1) if sel else len(self.current_macro.actions)
        self.current_macro.actions.insert(pos, copy.deepcopy(self._action_clipboard))
        self._refresh_action_list()
        self.action_listbox.selection_set(pos)
        self._mark_dirty(True)
