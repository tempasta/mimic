"""Core data model: actions, triggers, macros and profiles."""

from dataclasses import dataclass, field, asdict
from typing import Any, Dict, List, Optional, Tuple


#: Action type metadata: ``type -> (friendly label, icon, palette color key)``.
ACTION_INFO: Dict[str, Tuple[str, str, str]] = {
    "mouse_click": ("Click", "🖱", "action_mouse"),
    "mouse_move": ("Move Cursor", "➤", "action_mouse"),
    "mouse_down": ("Hold Mouse Button", "🖱", "action_mouse"),
    "mouse_up": ("Release Mouse Button", "🖱", "action_mouse"),
    "scroll": ("Scroll Wheel", "🖲", "action_mouse"),
    "key_press": ("Press Key", "⌨", "action_key"),
    "key_write": ("Type Text", "⌨", "action_key"),
    "wait": ("Wait", "⏱", "action_wait"),
    "window_move": ("Move Window", "▣", "action_window"),
    "window_resize": ("Resize Window", "⤢", "action_window"),
    "window_activate": ("Focus Window", "◱", "action_window"),
    "run_command": ("Run Command", "▶", "action_system"),
    "open_url": ("Open URL", "🌐", "action_system"),
    "condition": ("If Condition", "⎇", "action_system"),
    "set_variable": ("Set Variable", "{}", "action_system"),
    "capture_text": ("Capture Text", "🔍", "action_system"),
    "webhook": ("Discord Webhook", "💬", "action_system"),
}

ACTION_TYPES: List[str] = list(ACTION_INFO.keys())


#: Friendly labels for the trigger input delivery method.
INPUT_METHODS: Dict[str, str] = {
    "sendmessage_activate": "Direct Message (Recommended)",
    "shift_window_activate": "Focus and Activate Window",
    "postmessage_child": "Background (Child Controls)",
    "focus_restore_sendinput": "Foreground (Restore Focus)",
    "sendinput": "Standard System Input",
    "postmessage": "Background (Window Only)",
    "pyautogui": "Compatibility Mode",
}


def input_method_label(method: str) -> str:
    return INPUT_METHODS.get(method, method)


def input_method_key(label: str) -> str:
    for key, text in INPUT_METHODS.items():
        if text == label:
            return key
    return label


def input_method_labels() -> List[str]:
    return list(INPUT_METHODS.values())


#: Friendly labels for trigger modes.
TRIGGER_MODES: Dict[str, str] = {
    "image": "Image Found",
    "image_absent": "Image Missing",
    "text": "Text Found",
    "text_absent": "Text Missing",
    "delay": "Timer",
}


def trigger_mode_label(mode: str) -> str:
    return TRIGGER_MODES.get(mode, mode)


def trigger_mode_key(label: str) -> str:
    for key, text in TRIGGER_MODES.items():
        if text == label:
            return key
    return label


def trigger_mode_labels() -> List[str]:
    return list(TRIGGER_MODES.values())


def action_label(action_type: str) -> str:
    info = ACTION_INFO.get(action_type)
    return info[0] if info else action_type


def action_icon(action_type: str) -> str:
    info = ACTION_INFO.get(action_type)
    return info[1] if info else "•"


def action_color_key(action_type: str) -> str:
    info = ACTION_INFO.get(action_type)
    return info[2] if info else "muted"


@dataclass
class Action:
    type: str
    params: Dict[str, Any] = field(default_factory=dict)

    @property
    def label(self) -> str:
        return action_label(self.type)

    @property
    def icon(self) -> str:
        return action_icon(self.type)

    def summary(self) -> str:
        p = self.params
        if self.type == "mouse_move":
            base = f"Move to ({p.get('x')}, {p.get('y')}) over {p.get('duration', 0.1)}s"
        elif self.type == "mouse_click":
            base = f"Click {p.get('button', 'left')} x{p.get('clicks', 1)} at ({p.get('x')}, {p.get('y')})"
        elif self.type == "mouse_down":
            base = f"Hold {p.get('button', 'left')} button at ({p.get('x')}, {p.get('y')})"
        elif self.type == "mouse_up":
            base = f"Release {p.get('button', 'left')} button at ({p.get('x')}, {p.get('y')})"
        elif self.type == "scroll":
            px, py = p.get("x"), p.get("y")
            pos = f"({px}, {py})" if px is not None and py is not None else "current cursor"
            base = f"Scroll {p.get('amount', -3)} notches at {pos}"
        elif self.type == "key_press":
            base = f"Press key '{p.get('key')}'"
        elif self.type == "key_write":
            txt = p.get("text", "")
            base = f'Type text "{txt[:25]}{"..." if len(txt) > 25 else ""}"'
        elif self.type == "wait":
            if p.get("random"):
                base = f"Wait random {p.get('random_min', 0.1)}-{p.get('random_max', 1.0)}s"
            else:
                base = f"Wait {p.get('seconds', 1.0)}s"
        elif self.type == "window_move":
            base = f"Move window '{p.get('window') or 'macro target'}' to ({p.get('x', 0)}, {p.get('y', 0)})"
        elif self.type == "window_resize":
            base = (
                f"Resize window '{p.get('window') or 'macro target'}' "
                f"to {p.get('width', 0)}x{p.get('height', 0)}"
            )
        elif self.type == "window_activate":
            base = f"Activate window '{p.get('window') or 'macro target'}'"
        elif self.type == "run_command":
            cmd = str(p.get("command", ""))
            base = f'Run command "{cmd[:40]}{"..." if len(cmd) > 40 else ""}"'
        elif self.type == "open_url":
            base = f"Open URL {p.get('url', '')}"
        elif self.type == "condition":
            check = "text" if str(p.get("check") or "") == "text" else "image"
            raw_then = p.get("then")
            raw_else = p.get("else")
            then_n = len(raw_then) if isinstance(raw_then, (list, tuple)) else 0
            else_n = len(raw_else) if isinstance(raw_else, (list, tuple)) else 0
            steps = f"{then_n} step{'s' if then_n != 1 else ''}"
            base = f"If {check} found → {steps}"
            if else_n:
                base += f" (else {else_n})"
        elif self.type == "set_variable":
            base = f"Set '{p.get('var', '')}' = {p.get('value', '')}"
        elif self.type == "capture_text":
            base = f"Capture text into '{p.get('var', '')}'"
        elif self.type == "webhook":
            base = "Send Discord webhook"
            content = str(p.get("content", ""))
            if content:
                base += f' "{content[:25]}{"..." if len(content) > 25 else ""}"'
            username = str(p.get("username", "")).strip()
            if username:
                base += f" as {username}"
        else:
            base = f"{self.type}: {p}"
        if p.get("use_macro_image") and self.type in (
            "mouse_click",
            "mouse_move",
            "mouse_down",
            "mouse_up",
        ):
            base += " [on macro image]"
        if p.get("wait_after"):
            base += f" + wait {p.get('wait_after')}s"
        return base


@dataclass
class MacroTrigger:
    mode: str = "image"
    template_path: str = ""
    template_paths: List[str] = field(default_factory=list)
    region: Optional[Tuple[int, int, int, int]] = None
    # True = scan the entire target (whole target-window client area when a
    # window is targeted; the whole monitor only for monitor targets).
    # Legacy key name kept for schema compatibility with stored profiles.
    scan_whole_screen: bool = False
    # Scan target: a window title, "proc:<process.exe>", "Full Monitor",
    # "Default Monitor" or "Monitor N" (a fixed monitor pseudo-window).
    target_window: str = "Full Monitor"
    # Client-area size of the target window when the macro was authored.
    # Coordinates (region + action x/y) are stored relative to this size.
    window_size: Optional[Tuple[int, int]] = None
    input_method: str = "sendmessage_activate"
    confidence: float = 0.85
    target_text: str = ""
    regex: bool = False
    match_mode: str = "any"
    delay_seconds: float = 1.0
    poll_interval: float = 0.25
    cooldown_seconds: float = 2.0
    loop_enabled: bool = True
    loop_delay: float = 0.5
    action_delay: float = 0.0
    fire_once: bool = False
    max_cycles: int = 0
    stop_after_seconds: float = 0.0

    def all_templates(self) -> List[str]:
        paths: List[str] = []
        if self.template_path:
            paths.append(self.template_path)
        for p in self.template_paths or []:
            if p and p not in paths:
                paths.append(p)
        return paths


@dataclass
class Macro:
    name: str
    trigger: MacroTrigger = field(default_factory=MacroTrigger)
    actions: List[Action] = field(default_factory=list)
    enabled: bool = True
    hotkey: str = ""
    last_run: float = 0.0

    def to_dict(self) -> Dict[str, Any]:
        return {
            "name": self.name,
            "enabled": self.enabled,
            "hotkey": self.hotkey,
            "last_run": self.last_run,
            "trigger": asdict(self.trigger),
            "actions": [asdict(a) for a in self.actions],
        }

    @staticmethod
    def from_dict(data: Dict[str, Any]) -> "Macro":
        trig_data = data.get("trigger", {}) or {}
        valid_keys = MacroTrigger.__dataclass_fields__.keys()
        filtered_trig = {k: v for k, v in trig_data.items() if k in valid_keys}
        if not filtered_trig.get("mode"):
            filtered_trig["mode"] = "image"
        if not isinstance(filtered_trig.get("template_paths"), list):
            filtered_trig["template_paths"] = []
        trig = MacroTrigger(**filtered_trig)
        if trig.region is not None:
            trig.region = tuple(trig.region)
        if trig.window_size is not None:
            try:
                ws = tuple(int(v) for v in trig.window_size)
                trig.window_size = ws if len(ws) == 2 else None
            except (TypeError, ValueError):
                trig.window_size = None
        acts = [Action(**a) for a in data.get("actions", [])]
        return Macro(
            name=data["name"],
            trigger=trig,
            actions=acts,
            enabled=data.get("enabled", True),
            hotkey=data.get("hotkey", ""),
            last_run=float(data.get("last_run", 0.0) or 0.0),
        )


@dataclass
class Profile:
    """A named collection of macros with its own set of images."""

    name: str
    macros: List[Macro] = field(default_factory=list)

    def to_dict(self) -> Dict[str, Any]:
        return {"name": self.name, "macros": [m.to_dict() for m in self.macros]}

    @staticmethod
    def from_dict(data: Dict[str, Any]) -> "Profile":
        return Profile(
            name=data["name"],
            macros=[Macro.from_dict(m) for m in data.get("macros", [])],
        )


def _iter_param_image_paths(params: Dict[str, Any], _add) -> None:
    """Collect image paths from an action's params, recursing into condition branches."""
    for key in ("template_path", "scan_image"):
        _add(params.get(key))
    for branch in ("then", "else"):
        subs = params.get(branch)
        if isinstance(subs, list):
            for sub in subs:
                if isinstance(sub, dict) and isinstance(sub.get("params"), dict):
                    _iter_param_image_paths(sub["params"], _add)


def iter_image_paths(macros: List[Macro]) -> List[str]:
    """Return every distinct template image path referenced by *macros*."""
    seen: List[str] = []

    def _add(path: str):
        if path and path not in seen:
            seen.append(path)

    for macro in macros:
        for path in macro.trigger.all_templates():
            _add(path)
        for action in macro.actions:
            _iter_param_image_paths(action.params, _add)
    return seen
