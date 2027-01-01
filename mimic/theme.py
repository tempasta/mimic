"""Central dark theme for the Tkinter UI.

Keeps every color and ttk style in one place so the app, dialogs and future
widgets stay consistent.
"""

import ctypes
import os
import tkinter as tk
from tkinter import ttk
from typing import Optional

DARK = {
    "bg": "#11151c",
    "surface": "#1a2029",
    "surface2": "#232b36",
    "input_bg": "#0d1117",
    "border": "#303a48",
    "text": "#e6edf3",
    "muted": "#8b98a9",
    "accent": "#3b82f6",
    "accent_hover": "#2563eb",
    "accent_pressed": "#1d4ed8",
    "selection": "#2f4f7f",
    "success": "#34d399",
    "success_bg": "#123b2b",
    "success_fg": "#6ee7b7",
    "warning": "#fbbf24",
    "warning_bg": "#3a2d0b",
    "warning_fg": "#fcd34d",
    "armed_bg": "#102a43",
    "armed_fg": "#93c5fd",
    "danger": "#f87171",
    "danger_bg": "#3b1414",
    "tree_bg": "#161b22",
    "log_bg": "#0b0f14",
    "white": "#ffffff",
    "accent_soft": "#60a5fa",
    "cyan": "#22d3ee",
    "purple": "#c084fc",
    "action_mouse": "#7dd3fc",
    "action_key": "#c4b5fd",
    "action_wait": "#94a3b8",
    "action_window": "#fcd34d",
    "action_system": "#6ee7b7",
    "row_alt": "#141a22",
}

PALETTE = dict(DARK)

FONT = "Segoe UI"
MONO_FONT = "Consolas"


def _blend(color_a: str, color_b: str, t: float) -> str:
    """Blend two hex colors, ``t=0`` -> a, ``t=1`` -> b."""
    a = color_a.lstrip("#")
    b = color_b.lstrip("#")
    channels = []
    for i in (0, 2, 4):
        ca = int(a[i : i + 2], 16)
        cb = int(b[i : i + 2], 16)
        channels.append(round(ca + (cb - ca) * t))
    return "#%02x%02x%02x" % tuple(channels)


def _make_theme(
    bg,
    surface,
    surface2,
    input_bg,
    text,
    muted,
    accent,
    success,
    warning,
    danger,
    cyan,
    purple,
    light=False,
):
    """Build a complete palette from a handful of core colors."""
    white = "#ffffff"
    ink = "#000000"
    p = {
        "bg": bg,
        "surface": surface,
        "surface2": surface2,
        "input_bg": input_bg,
        "border": _blend(surface2, text, 0.18),
        "text": text,
        "muted": muted,
        "accent": accent,
        "accent_hover": _blend(accent, ink if light else white, 0.15),
        "accent_pressed": _blend(accent, ink, 0.2),
        "selection": _blend(accent, bg, 0.45),
        "success": success,
        "success_bg": _blend(success, bg, 0.82),
        "success_fg": _blend(success, bg, 0.25) if light else success,
        "warning": warning,
        "warning_bg": _blend(warning, bg, 0.82),
        "warning_fg": _blend(warning, bg, 0.25) if light else warning,
        "armed_bg": _blend(accent, bg, 0.82),
        "armed_fg": _blend(accent, text, 0.35),
        "danger": danger,
        "danger_bg": _blend(danger, bg, 0.82),
        "tree_bg": input_bg,
        "log_bg": _blend(bg, white if light else ink, 0.35) if light else _blend(bg, ink, 0.3),
        "white": white,
        "accent_soft": _blend(accent, text, 0.35),
        "cyan": cyan,
        "purple": purple,
        "action_mouse": cyan,
        "action_key": purple,
        "action_wait": muted,
        "action_window": warning,
        "action_system": success,
        "row_alt": _blend(bg, surface, 0.5),
    }
    return p


THEMES = {
    "Default (Mimic)": dict(DARK),
    "Catppuccin Mocha": _make_theme(
        "#181825",
        "#1e1e2e",
        "#313244",
        "#11111b",
        "#cdd6f4",
        "#a6adc8",
        "#89b4fa",
        "#a6e3a1",
        "#f9e2af",
        "#f38ba8",
        "#89dceb",
        "#cba6f7",
    ),
    "Catppuccin Macchiato": _make_theme(
        "#24273a",
        "#363a4f",
        "#494d64",
        "#1e2030",
        "#cad3f5",
        "#a5adcb",
        "#8aadf4",
        "#a6da95",
        "#eed49f",
        "#ed8796",
        "#91d7e3",
        "#c6a0f6",
    ),
    "Catppuccin Frappe": _make_theme(
        "#303446",
        "#414559",
        "#51576d",
        "#292c3c",
        "#c6d0f5",
        "#a5adce",
        "#8caaee",
        "#a6d189",
        "#e5c890",
        "#e78284",
        "#99d1db",
        "#ca9ee6",
    ),
    "Catppuccin Latte": _make_theme(
        "#eff1f5",
        "#e6e9ef",
        "#ccd0da",
        "#ffffff",
        "#4c4f69",
        "#6c6f85",
        "#1e66f5",
        "#40a02b",
        "#df8e1d",
        "#d20f39",
        "#04a5e5",
        "#8839ef",
        light=True,
    ),
    "Gruvbox Dark": _make_theme(
        "#282828",
        "#3c3836",
        "#504945",
        "#1d2021",
        "#ebdbb2",
        "#a89984",
        "#89b0ae",
        "#b8bb26",
        "#fabd2f",
        "#fb4934",
        "#8ec07c",
        "#d3869b",
    ),
    "Gruvbox Light": _make_theme(
        "#fbf1c7",
        "#ebdbb2",
        "#d5c4a1",
        "#f2e5bc",
        "#3c3836",
        "#7c6f64",
        "#458588",
        "#79740e",
        "#b57614",
        "#9d0006",
        "#427b58",
        "#8f3f71",
        light=True,
    ),
    "Dracula": _make_theme(
        "#282a36",
        "#44475a",
        "#6272a4",
        "#21222c",
        "#f8f8f2",
        "#8b96b8",
        "#bd93f9",
        "#50fa7b",
        "#f1fa8c",
        "#ff5555",
        "#8be9fd",
        "#ff79c6",
    ),
    "Nord": _make_theme(
        "#2e3440",
        "#3b4252",
        "#434c5e",
        "#242933",
        "#eceff4",
        "#aeb6c4",
        "#88c0d0",
        "#a3be8c",
        "#ebcb8b",
        "#bf616a",
        "#8fbcbb",
        "#b48ead",
    ),
    "Tokyo Night": _make_theme(
        "#1a1b26",
        "#292e42",
        "#414868",
        "#16161e",
        "#c0caf5",
        "#7a86b8",
        "#7aa2f7",
        "#9ece6a",
        "#e0af68",
        "#f7768e",
        "#7dcfff",
        "#bb9af7",
    ),
    "Solarized Dark": _make_theme(
        "#002b36",
        "#073642",
        "#586e75",
        "#00212b",
        "#93a1a1",
        "#657b83",
        "#268bd2",
        "#859900",
        "#b58900",
        "#dc322f",
        "#2aa198",
        "#6c71c4",
    ),
    "Solarized Light": _make_theme(
        "#fdf6e3",
        "#eee8d5",
        "#d5cfba",
        "#ffffff",
        "#586e75",
        "#93a1a1",
        "#268bd2",
        "#859900",
        "#b58900",
        "#dc322f",
        "#2aa198",
        "#6c71c4",
        light=True,
    ),
}

DEFAULT_THEME = "Default (Mimic)"


def theme_names() -> list:
    return list(THEMES.keys())


def apply_theme(root: tk.Tk, name: str = DEFAULT_THEME) -> dict:
    """Apply the named palette to the root window and all ttk widgets."""
    palette = THEMES.get(name, THEMES[DEFAULT_THEME])
    PALETTE.clear()
    PALETTE.update(palette)
    p = PALETTE

    root.configure(bg=p["bg"])
    root.option_add("*Font", (FONT, 9))

    # Combobox dropdown is a plain tk listbox, styled through the option db.
    root.option_add("*TCombobox*Listbox.background", p["input_bg"])
    root.option_add("*TCombobox*Listbox.foreground", p["text"])
    root.option_add("*TCombobox*Listbox.selectBackground", p["accent"])
    root.option_add("*TCombobox*Listbox.selectForeground", p["white"])
    root.option_add("*TCombobox*Listbox.font", (FONT, 9))

    style = ttk.Style(root)
    try:
        style.theme_use("clam")
    except tk.TclError:
        pass

    style.configure(".", background=p["bg"], foreground=p["text"], font=(FONT, 9))

    style.configure("TFrame", background=p["bg"])
    style.configure("TLabel", background=p["bg"], foreground=p["text"])
    style.configure(
        "TLabelframe",
        background=p["bg"],
        foreground=p["text"],
        bordercolor=p["border"],
        lightcolor=p["border"],
        darkcolor=p["border"],
        relief="solid",
        borderwidth=1,
    )
    style.configure(
        "TLabelframe.Label", background=p["bg"], foreground=p["text"], font=(FONT, 9, "bold")
    )

    style.configure(
        "TButton",
        background=p["surface"],
        foreground=p["text"],
        bordercolor=p["border"],
        lightcolor=p["surface"],
        darkcolor=p["surface"],
        padding=(10, 5),
        relief="flat",
    )
    style.map(
        "TButton",
        background=[
            ("pressed", p["accent_pressed"]),
            ("active", p["accent_hover"]),
            ("disabled", p["surface2"]),
        ],
        foreground=[("active", p["white"]), ("pressed", p["white"]), ("disabled", p["muted"])],
        bordercolor=[("focus", p["accent"]), ("active", p["accent"])],
        lightcolor=[("active", p["accent_hover"])],
        darkcolor=[("active", p["accent_hover"])],
    )

    style.configure(
        "TEntry",
        fieldbackground=p["input_bg"],
        background=p["input_bg"],
        foreground=p["text"],
        insertcolor=p["text"],
        bordercolor=p["border"],
        lightcolor=p["border"],
        darkcolor=p["border"],
        padding=4,
    )
    style.map(
        "TEntry",
        bordercolor=[("focus", p["accent"])],
        lightcolor=[("focus", p["accent"])],
        fieldbackground=[("disabled", p["surface2"])],
        foreground=[("disabled", p["muted"])],
    )

    style.configure(
        "TCombobox",
        fieldbackground=p["input_bg"],
        background=p["surface"],
        foreground=p["text"],
        arrowcolor=p["text"],
        bordercolor=p["border"],
        lightcolor=p["border"],
        darkcolor=p["border"],
        selectbackground=p["selection"],
        selectforeground=p["white"],
        padding=3,
    )
    style.map(
        "TCombobox",
        fieldbackground=[("readonly", p["input_bg"]), ("disabled", p["surface2"])],
        foreground=[("readonly", p["text"]), ("disabled", p["muted"])],
        background=[("active", p["accent_hover"])],
        arrowcolor=[("active", p["white"]), ("disabled", p["muted"])],
        bordercolor=[("focus", p["accent"])],
        lightcolor=[("focus", p["accent"])],
        selectbackground=[("readonly", p["selection"])],
    )

    style.configure(
        "TCheckbutton",
        background=p["bg"],
        foreground=p["text"],
        indicatorbackground=p["input_bg"],
        indicatorforeground=p["accent"],
        indicatorrelief="flat",
    )
    style.map(
        "TCheckbutton",
        background=[("active", p["bg"])],
        foreground=[("disabled", p["muted"])],
        indicatorbackground=[("selected", p["accent"]), ("active", p["surface2"])],
        indicatorforeground=[("selected", p["white"])],
    )

    style.configure(
        "Treeview",
        background=p["tree_bg"],
        fieldbackground=p["tree_bg"],
        foreground=p["text"],
        bordercolor=p["border"],
        lightcolor=p["tree_bg"],
        darkcolor=p["tree_bg"],
        rowheight=25,
        font=(FONT, 9),
    )
    style.map(
        "Treeview",
        background=[("selected", p["selection"])],
        foreground=[("selected", p["white"])],
    )
    style.configure(
        "Treeview.Heading",
        background=p["surface2"],
        foreground=p["text"],
        bordercolor=p["border"],
        lightcolor=p["surface2"],
        darkcolor=p["surface2"],
        relief="flat",
        padding=(6, 5),
        font=(FONT, 9, "bold"),
    )
    style.map(
        "Treeview.Heading",
        background=[("active", p["accent_hover"])],
        foreground=[("active", p["white"])],
    )

    for name in ("Vertical.TScrollbar", "Horizontal.TScrollbar"):
        style.configure(
            name,
            background=p["surface2"],
            troughcolor=p["bg"],
            bordercolor=p["bg"],
            arrowcolor=p["muted"],
            lightcolor=p["surface2"],
            darkcolor=p["surface2"],
        )
        style.map(
            name,
            background=[("active", p["accent_hover"]), ("pressed", p["accent_pressed"])],
            arrowcolor=[("active", p["white"])],
        )

    style.configure(
        "TSeparator",
        background=p["border"],
        lightcolor=p["border"],
        darkcolor=p["border"],
        bordercolor=p["border"],
    )
    style.configure("TScrollbar", background=p["surface2"], troughcolor=p["bg"])

    return p


def button_text(icon: str, label: str) -> str:
    """Prefix a button label with a glyph icon.

    Icons are plain Unicode symbols (not emoji) so they render in the same
    colour as the label across the ttk themes used here.
    """
    return f"{icon} {label}" if icon else label


def divider(parent, **kwargs):
    """A 1px horizontal rule that follows the active theme palette."""
    return tk.Frame(
        parent,
        height=1,
        bg=PALETTE["border"],
        bd=0,
        highlightthickness=0,
        **kwargs,
    )


def apply_dark_theme(root: tk.Tk) -> dict:
    """Backwards-compatible wrapper that applies the default Mimic theme."""
    return apply_theme(root, DEFAULT_THEME)


def style_text(widget: tk.Text, font=None) -> None:
    p = PALETTE
    widget.configure(
        bg=p["input_bg"],
        fg=p["text"],
        insertbackground=p["text"],
        selectbackground=p["selection"],
        selectforeground=p["white"],
        highlightthickness=0,
        borderwidth=0,
        relief="flat",
        padx=6,
        pady=4,
    )
    if font:
        widget.configure(font=font)


def style_listbox(widget: tk.Listbox, font=None) -> None:
    p = PALETTE
    widget.configure(
        bg=p["input_bg"],
        fg=p["text"],
        selectbackground=p["selection"],
        selectforeground=p["white"],
        highlightthickness=0,
        borderwidth=0,
        relief="flat",
        activestyle="none",
    )
    if font:
        widget.configure(font=font)


def center_on_parent(
    window: tk.Misc, width: Optional[int] = None, height: Optional[int] = None
) -> None:
    """Place *window* centered over its parent (or the screen as a fallback).

    Call after widgets are created so the requested size is known.
    """
    try:
        window.update_idletasks()
        if width is None:
            current = window.winfo_width()
            width = current if current > 1 else window.winfo_reqwidth()
        if height is None:
            current = window.winfo_height()
            height = current if current > 1 else window.winfo_reqheight()
        parent = window.master if isinstance(window.master, tk.Misc) else None
        try:
            if parent is not None and parent.winfo_exists() and parent.winfo_viewable():
                px, py = parent.winfo_rootx(), parent.winfo_rooty()
                pw, ph = parent.winfo_width(), parent.winfo_height()
            else:
                px = py = 0
                pw, ph = window.winfo_screenwidth(), window.winfo_screenheight()
        except Exception:
            px = py = 0
            pw, ph = window.winfo_screenwidth(), window.winfo_screenheight()
        x = px + max(0, (pw - width) // 2)
        y = py + max(0, (ph - height) // 2)
        # Keep the window on screen if the parent sits near an edge.
        sw, sh = window.winfo_screenwidth(), window.winfo_screenheight()
        x = max(0, min(x, sw - width))
        y = max(0, min(y, sh - height))
        window.geometry(f"{int(width)}x{int(height)}+{int(x)}+{int(y)}")
    except Exception:
        pass


def apply_dark_titlebar(window: tk.Misc) -> None:
    """Ask DWM for a dark title bar on Windows 10/11."""
    if os.name != "nt":
        return
    try:
        window.update_idletasks()
        user32 = ctypes.windll.user32
        user32.GetParent.restype = ctypes.c_void_p
        hwnd = user32.GetParent(window.winfo_id()) or window.winfo_id()
        if not hwnd:
            return
        dwm = ctypes.windll.dwmapi
        dwm.DwmSetWindowAttribute.argtypes = [
            ctypes.c_void_p,
            ctypes.c_uint,
            ctypes.c_void_p,
            ctypes.c_uint,
        ]
        dwm.DwmSetWindowAttribute.restype = ctypes.c_long
        value = ctypes.c_int(1)
        for attribute in (20, 19):
            if (
                dwm.DwmSetWindowAttribute(
                    hwnd, attribute, ctypes.byref(value), ctypes.sizeof(value)
                )
                == 0
            ):
                break
    except Exception:
        pass
