"""Dark-themed replacements for tkinter's native messagebox/simpledialog.

The stock Windows dialogs are always light-themed, so Mimic uses these thin
Toplevel wrappers instead. They expose the same function names and signatures
as ``tkinter.messagebox`` / ``tkinter.simpledialog`` for drop-in use.
"""

import tkinter as tk
from tkinter import ttk

from .theme import PALETTE, apply_dark_titlebar, button_text, center_on_parent

_BUTTON_ICONS = {
    "OK": "\u2713",
    "Yes": "\u2713",
    "No": "\u2715",
    "Cancel": "\u2715",
    "Close": "\u2715",
}

_KIND_STYLE = {
    "info": ("i", "accent"),
    "question": ("?", "accent_soft"),
    "warning": ("!", "warning"),
    "error": ("\u2716", "danger"),
}


class _BaseDialog(tk.Toplevel):
    def __init__(self, parent, title: str, message: str, kind: str = "info"):
        super().__init__(parent)
        self.configure(bg=PALETTE["bg"])
        self.title(title)
        self.resizable(False, False)
        self.transient(parent)
        self.result = None
        apply_dark_titlebar(self)

        glyph, color_key = _KIND_STYLE.get(kind, _KIND_STYLE["info"])
        body = ttk.Frame(self, padding=16)
        body.pack(fill=tk.BOTH, expand=True)

        top = ttk.Frame(body)
        top.pack(fill=tk.X)
        tk.Label(
            top,
            text=glyph,
            bg=PALETTE["bg"],
            fg=PALETTE[color_key],
            font=("Segoe UI", 20, "bold"),
        ).pack(side=tk.LEFT, padx=(0, 12))
        ttk.Label(
            top,
            text=message,
            wraplength=380,
            justify=tk.LEFT,
            font=("Segoe UI", 9),
        ).pack(side=tk.LEFT, fill=tk.X, expand=True)

        self._button_row = ttk.Frame(body)
        self._button_row.pack(fill=tk.X, pady=(16, 0))

    def _finish(self, value):
        self.result = value
        self.destroy()

    def _add_button(self, text: str, value, primary: bool = False):
        style = "Accent.TButton" if primary else "TButton"
        label = button_text(_BUTTON_ICONS.get(text, ""), text)
        try:
            btn = ttk.Button(
                self._button_row, text=label, style=style, command=lambda v=value: self._finish(v)
            )
        except tk.TclError:
            btn = ttk.Button(self._button_row, text=label, command=lambda v=value: self._finish(v))
        btn.pack(side=tk.RIGHT, padx=(8, 0))
        return btn

    def _show(self):
        center_on_parent(self)
        self.grab_set()
        self.wait_window()
        return self.result


class _MessageDialog(_BaseDialog):
    def __init__(self, parent, title, message, kind="info"):
        super().__init__(parent, title, message, kind)
        btn = self._add_button("OK", True, primary=True)
        btn.focus_set()
        self.bind("<Return>", lambda _e: self._finish(True))
        self.bind("<Escape>", lambda _e: self._finish(True))


class _ConfirmDialog(_BaseDialog):
    def __init__(
        self,
        parent,
        title,
        message,
        kind="question",
        buttons=(("Yes", True), ("No", False)),
        default=True,
    ):
        super().__init__(parent, title, message, kind)
        self._default = default
        for i, (text, value) in enumerate(reversed(buttons)):
            self._add_button(text, value, primary=(value == default))
        self.bind("<Return>", lambda _e: self._finish(default))
        self.bind("<Escape>", lambda _e: self._finish(None))


class _InputDialog(_BaseDialog):
    def __init__(self, parent, title, message, initialvalue=""):
        super().__init__(parent, title, message, "question")
        self.var = tk.StringVar(value=str(initialvalue))
        entry = ttk.Entry(self._button_row, textvariable=self.var, width=32)
        entry.pack(side=tk.LEFT, fill=tk.X, expand=True, padx=(0, 8))
        entry.select_range(0, tk.END)
        entry.focus_set()
        self._add_button("Cancel", None)
        ok = self._add_button("OK", None, primary=True)
        ok.configure(command=self._submit)
        self.bind("<Return>", lambda _e: self._submit())
        self.bind("<Escape>", lambda _e: self._finish(None))

    def _submit(self):
        text = self.var.get()
        self._finish(text if text.strip() else None)


# ------------------------------------------------------------------ public API
def showinfo(title, message, parent=None, **kwargs):
    return _MessageDialog(_root(parent), title, message, "info")._show()


def showwarning(title, message, parent=None, **kwargs):
    return _MessageDialog(_root(parent), title, message, "warning")._show()


def showerror(title, message, parent=None, **kwargs):
    return _MessageDialog(_root(parent), title, message, "error")._show()


def askyesno(title, message, parent=None, **kwargs):
    return bool(
        _ConfirmDialog(
            _root(parent), title, message, buttons=(("Yes", True), ("No", False)), default=True
        )._show()
    )


def askokcancel(title, message, parent=None, **kwargs):
    return bool(
        _ConfirmDialog(
            _root(parent), title, message, buttons=(("OK", True), ("Cancel", False)), default=True
        )._show()
    )


def askyesnocancel(title, message, parent=None, **kwargs):
    return _ConfirmDialog(
        _root(parent),
        title,
        message,
        buttons=(("Yes", True), ("No", False), ("Cancel", None)),
        default=True,
    )._show()


def askstring(title, prompt, initialvalue="", parent=None, **kwargs):
    return _InputDialog(_root(parent), title, prompt, initialvalue)._show()


def _root(parent):
    return parent if parent is not None else tk._default_root


class _Namespace:
    pass


messagebox = _Namespace()
messagebox.showinfo = showinfo
messagebox.showwarning = showwarning
messagebox.showerror = showerror
messagebox.askyesno = askyesno
messagebox.askokcancel = askokcancel
messagebox.askyesnocancel = askyesnocancel

simpledialog = _Namespace()
simpledialog.askstring = askstring
