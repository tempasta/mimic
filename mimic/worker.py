"""Macro execution worker and runner manager.

Implements cached templates (P1), shared frame cache (P2), per-cycle hwnd
caching (P4), throttled region OCR (P6), adaptive polling (P7), configurable
action delays and single focus per cycle (P8), plus retry/wait action upgrades
(U4), stop conditions (U14) and run-once / test-match helpers (U1).
"""

import json
import logging
import os
import random
import re
import subprocess
import threading
import time
import urllib.error
import urllib.request
import webbrowser
from typing import Any, Dict, List, Optional, Tuple

import cv2
import pyautogui
import pytesseract

try:
    import win32api
    import win32gui

    HAS_WIN32 = True
except ImportError:
    HAS_WIN32 = False

from . import stats
from .actions_logic import (
    MAX_CONDITION_DEPTH,
    actions_from_raw,
    branch_key,
    build_webhook_payload,
    evaluate_condition,
    substitute_variables,
)
from .capture import (
    CAPTURE_CACHE,
    FULL_MONITOR_TARGET,
    ScreenCapture,
    find_image_on_screen,
    is_monitor_target,
    is_window_target,
    load_template,
    match_template,
    scale_factors,
)
from .input_dispatchers import BackgroundInputDispatcher, HardwareInputDispatcher
from .models import Action, Macro, MacroTrigger
from .paths import abs_path

logger = logging.getLogger(__name__)

pyautogui.FAILSAFE = True

#: Actions handled by :meth:`MacroWorker._run_system_action` rather than the
#: mouse/keyboard input dispatchers.
SYSTEM_ACTIONS = {
    "window_move",
    "window_resize",
    "window_activate",
    "run_command",
    "open_url",
    "scroll",
    "webhook",
}

# Match rectangles are shown on the scan visualizer for a short time only.
MATCH_TTL = 2.5

# Minimum seconds between two "target window is not open" log lines.
MISSING_TARGET_LOG_INTERVAL = 3.0

#: Network timeout (seconds) for webhook sends.
WEBHOOK_TIMEOUT = 5.0


def send_webhook_payload(url: str, payload: Dict[str, Any], timeout: float = WEBHOOK_TIMEOUT):
    """POST *payload* as JSON to a Discord webhook *url*.

    Module-level so tests can stub it; raises on any network/HTTP failure.
    The response is drained and closed via a context manager.
    """
    data = json.dumps(payload).encode("utf-8")
    req = urllib.request.Request(
        url,
        data=data,
        headers={"Content-Type": "application/json"},
        method="POST",
    )
    with urllib.request.urlopen(req, timeout=timeout) as resp:
        resp.read()


def webhook_error_reason(exc: Exception) -> str:
    """Short, human-readable reason for a failed webhook send.

    Deliberately excludes the URL (which may embed the webhook token) and
    the request payload.
    """
    if isinstance(exc, urllib.error.HTTPError):
        return f"HTTP {exc.code}: {exc.reason}"
    reason = getattr(exc, "reason", None)
    return str(reason) if reason is not None else str(exc)


def check_target_ready(trigger: MacroTrigger) -> Optional[str]:
    """Return None when the trigger's scan target is ready, else a problem string.

    Window targets (a plain title or ``proc:<process.exe>``) must resolve to
    an open, non-Mimic window; monitor targets (``Full Monitor``,
    ``Default Monitor``, ``Monitor N``) are always ready.  Used by the UI to
    prompt before starting a macro and by the worker to stop itself when the
    target window closes mid-run.
    """
    target = (getattr(trigger, "target_window", "") or "").strip()
    if is_window_target(target):
        try:
            hwnd = ScreenCapture.find_hwnd(target)
        except Exception:
            hwnd = None
        if not hwnd:
            return f"Target window '{target}' is not open."
    return None


def _resolve_region(
    trigger: MacroTrigger, screen_shape: Tuple[int, int]
) -> Optional[Tuple[int, int, int, int]]:
    """Resolve the macro's stored region into captured-image pixel coordinates.

    Regions are stored relative to the target window's client area when the
    macro targets a window; if the window was resized since the macro was
    authored, coordinates are scaled proportionally.  Monitor targets are
    fixed-size pseudo-windows, so no scaling is applied for them.
    """
    if not trigger.region:
        return None
    try:
        rx, ry, rw, rh = (int(v) for v in trigger.region)
    except (TypeError, ValueError):
        return None
    if is_window_target(trigger.target_window):
        sx, sy = scale_factors(trigger.window_size, (int(screen_shape[1]), int(screen_shape[0])))
        rx = int(rx * sx)
        ry = int(ry * sy)
        rw = max(1, int(rw * sx))
        rh = max(1, int(rh * sy))
    return rx, ry, rw, rh


def _region_view(
    trigger: MacroTrigger, screen: "cv2.Mat", origin: Tuple[int, int]
) -> Tuple["cv2.Mat", Tuple[int, int]]:
    """Return the search image and its absolute top-left origin."""
    ox, oy = origin
    if trigger.region and not trigger.scan_whole_screen:
        resolved = _resolve_region(trigger, (screen.shape[0], screen.shape[1]))
        if resolved is not None:
            rx, ry, rw, rh = resolved
            rel_x = max(0, rx)
            rel_y = max(0, ry)
            rel_w = min(rw, screen.shape[1] - rel_x)
            rel_h = min(rh, screen.shape[0] - rel_y)
            if rel_w > 0 and rel_h > 0:
                view = screen[rel_y : rel_y + rel_h, rel_x : rel_x + rel_w]
                return view, (ox + rel_x, oy + rel_y)
    return screen, origin


def _fallback_point(trigger: MacroTrigger) -> Tuple[int, int]:
    frame = CAPTURE_CACHE.get(trigger.target_window)
    if frame is None:
        return (0, 0)
    screen, (ox, oy) = frame
    resolved = _resolve_region(trigger, (screen.shape[0], screen.shape[1]))
    if resolved is not None:
        rx, ry, rw, rh = resolved
        return (ox + rx + rw // 2, oy + ry + rh // 2)
    return (ox + screen.shape[1] // 2, oy + screen.shape[0] // 2)


class MacroWorker:
    def __init__(
        self,
        macro: Macro,
        log_callback,
        on_state_change,
        on_run=None,
        profile_name: str = "",
    ):
        self.macro = macro
        self.log = log_callback
        self.on_state_change = on_state_change
        self.on_run = on_run
        self.profile_name = profile_name
        self._stop_event = threading.Event()
        self._thread: Optional[threading.Thread] = None
        self._state_lock = threading.Lock()
        self._running_actions: bool = False
        self._paused: bool = False
        self._once: bool = False
        self._last_ocr = 0.0
        self._last_missing_target_log = 0.0
        self._regex_cache: Dict[str, "re.Pattern"] = {}
        self.cooldown_until: float = 0.0
        self._match_lock = threading.Lock()
        self._last_match: Optional[Tuple[Tuple[int, int, int, int], float, float]] = None
        # Per-run variable scope (fresh for every action run, see _run_loop).
        self._variables: Dict[str, str] = {}

    @property
    def is_enabled(self) -> bool:
        return (
            self._thread is not None and self._thread.is_alive() and not self._stop_event.is_set()
        )

    @property
    def is_running_actions(self) -> bool:
        with self._state_lock:
            return self.is_enabled and self._running_actions

    @property
    def cooldown_remaining(self) -> float:
        if not self.is_enabled:
            return 0.0
        return max(0.0, self.cooldown_until - time.time())

    @property
    def is_on_cooldown(self) -> bool:
        return self.cooldown_remaining > 0.0

    def get_state_code(self) -> str:
        if not self.is_enabled:
            return "OFF"
        if self.is_running_actions:
            return "RUN"
        if self.is_on_cooldown:
            return "CD"
        return "ON"

    def _set_running_actions(self, active: bool):
        with self._state_lock:
            if self._running_actions == active:
                return
            self._running_actions = active
        self.on_state_change(self.macro.name, self.get_state_code())

    def _record_match(self, rect: Tuple[int, int, int, int], score: float = 1.0):
        with self._match_lock:
            self._last_match = (rect, float(score), time.time())

    def _clear_match(self):
        with self._match_lock:
            self._last_match = None

    def last_match(self) -> Optional[Tuple[Tuple[int, int, int, int], float]]:
        """Return the most recent on-screen match rect and score, if fresh."""
        with self._match_lock:
            entry = self._last_match
        if not entry:
            return None
        rect, score, ts = entry
        if time.time() - ts > MATCH_TTL:
            return None
        return rect, score

    def start(self, once: bool = False):
        if self.is_enabled:
            if once:
                self._once = True
            return
        self._stop_event.clear()
        self._paused = False
        self._once = once
        with self._state_lock:
            self._running_actions = False
        self.cooldown_until = 0.0
        self._thread = threading.Thread(target=self._run_loop, daemon=True)
        self._thread.start()
        self.on_state_change(self.macro.name, self.get_state_code())

    def stop(self):
        self._stop_event.set()
        with self._state_lock:
            self._running_actions = False
        self.cooldown_until = 0.0
        self.on_state_change(self.macro.name, "OFF")

    def pause(self):
        self._paused = True

    def resume(self):
        self._paused = False

    # ------------------------------------------------- target readiness
    def check_target_ready(self, trigger: Optional[MacroTrigger] = None) -> Optional[str]:
        """None when the trigger's scan target is ready, else a problem string.

        Delegates to the module-level :func:`check_target_ready`; pass no
        trigger to check this worker's own macro target.
        """
        return check_target_ready(trigger or self.macro.trigger)

    def _report_missing_target(self, problem: str) -> None:
        """Log a missing-target problem, throttled, to UI log and module logger."""
        now = time.time()
        if now - self._last_missing_target_log < MISSING_TARGET_LOG_INTERVAL:
            return
        self._last_missing_target_log = now
        self.log(f"[{self.macro.name}] {problem} Stopping.")
        logger.warning("[%s] %s Stopping.", self.macro.name, problem)

    def _target_missing(self, trigger: MacroTrigger) -> bool:
        """True (after throttled logging) when the scan target is not ready."""
        problem = check_target_ready(trigger)
        if problem is None:
            return False
        self._report_missing_target(problem)
        return True

    def _wait_with_stop(self, seconds: float) -> bool:
        deadline = time.time() + max(0.0, seconds)
        while time.time() < deadline:
            if self._stop_event.is_set():
                return False
            time.sleep(min(0.05, max(0.0, deadline - time.time())))
        return True

    def _template(self, path: str):
        return load_template(abs_path(path)) if path else None

    def _capture(self, trigger: MacroTrigger):
        """Capture the trigger's target; None when the target cannot be resolved."""
        return CAPTURE_CACHE.get(trigger.target_window)

    def _view(self, trigger: MacroTrigger):
        """Return the search image and its absolute top-left origin.

        Returns ``None`` when the target cannot be captured (e.g. a window
        target that is not open) — callers must not scan in that case.
        """
        frame = self._capture(trigger)
        if frame is None:
            return None
        screen, origin = frame
        view, base = _region_view(trigger, screen, origin)
        return view, base

    def find_image(self, trigger: MacroTrigger) -> Optional[Tuple[int, int]]:
        paths = trigger.all_templates()
        if not paths:
            self.log(f"[{self.macro.name}] No template image configured.")
            return None
        try:
            view = self._view(trigger)
        except Exception as exc:
            self.log(f"[{self.macro.name}] Capture failed: {exc}")
            logger.warning("[%s] Capture failed: %s", self.macro.name, exc)
            return None
        if view is None:
            # Missing target window; the run loop reports/stops separately.
            self._clear_match()
            return None
        view, base = view

        matches: List[Tuple[Tuple[int, int, float], Any]] = []
        for path in paths:
            template = self._template(path)
            if template is None:
                self.log(f"[{self.macro.name}] Template missing: {os.path.basename(path)}")
                matches.append((None, None))
                continue
            match = match_template(view, template, trigger.confidence)
            matches.append((match, template))

        if trigger.match_mode == "all":
            if not matches or any(m is None for m, _ in matches):
                self._clear_match()
                return None
            match, template = matches[0]
        else:
            best = None
            for match, template in matches:
                if match is not None and (best is None or match[2] > best[0][2]):
                    best = (match, template)
            if best is None:
                self._clear_match()
                return None
            match, template = best

        x, y, score = match
        th, tw = template.shape[:2]
        self._record_match((base[0] + x, base[1] + y, tw, th), float(score))
        return (base[0] + x + tw // 2, base[1] + y + th // 2)

    def _regex(self, pattern: str) -> Optional["re.Pattern"]:
        if pattern not in self._regex_cache:
            try:
                self._regex_cache[pattern] = re.compile(pattern, re.IGNORECASE)
            except re.error:
                return None
        return self._regex_cache[pattern]

    def find_text(self, trigger: MacroTrigger) -> Optional[Tuple[int, int]]:
        target = trigger.target_text.strip()
        if not target:
            return None

        now = time.time()
        throttle = max(0.4, trigger.poll_interval * 2)
        if now - self._last_ocr < throttle:
            return None
        self._last_ocr = now

        try:
            view = self._view(trigger)
        except Exception as exc:
            logger.warning("[%s] Capture failed during OCR: %s", self.macro.name, exc)
            return None
        if view is None:
            self._clear_match()
            return None
        view, base = view

        gray = cv2.cvtColor(view, cv2.COLOR_BGR2GRAY)
        if gray.shape[1] < 400:
            gray = cv2.resize(gray, None, fx=1.5, fy=1.5, interpolation=cv2.INTER_CUBIC)
            scale = 1.5
        else:
            scale = 1.0
        try:
            data = pytesseract.image_to_data(gray, output_type=pytesseract.Output.DICT)
        except Exception as exc:
            self.log(f"[{self.macro.name}] OCR failed: {exc}")
            logger.warning("[%s] OCR failed: %s", self.macro.name, exc)
            return None

        pattern = self._regex(target) if trigger.regex else None
        if trigger.regex and pattern is None:
            self.log(f"[{self.macro.name}] Invalid regex: {target}")
            return None
        target_lower = target.lower()

        for i in range(len(data["text"])):
            word = (data["text"][i] or "").strip()
            if not word:
                continue
            if pattern is not None:
                hit = pattern.search(word) is not None
            else:
                wl = word.lower()
                hit = target_lower in wl or wl in target_lower
            if hit:
                left = int(data["left"][i] / scale)
                top = int(data["top"][i] / scale)
                width = int(data["width"][i] / scale)
                height = int(data["height"][i] / scale)
                self._record_match(
                    (base[0] + left, base[1] + top, max(1, width), max(1, height)), 1.0
                )
                cx = base[0] + int((data["left"][i] + data["width"][i] / 2) / scale)
                cy = base[1] + int((data["top"][i] + data["height"][i] / 2) / scale)
                return (cx, cy)
        self._clear_match()
        return None

    def wait_for_trigger(self, trigger: MacroTrigger) -> Optional[Tuple[int, int]]:
        if trigger.mode == "delay":
            ok = self._wait_with_stop(trigger.delay_seconds)
            return (0, 0) if ok else None

        poll = max(0.05, trigger.poll_interval)
        max_poll = max(poll, 2.0)
        while not self._stop_event.is_set():
            if self._paused:
                if not self._wait_with_stop(0.1):
                    return None
                continue
            # A window target that closed mid-run stops the macro: re-check
            # the target on every poll cycle.
            if self._target_missing(trigger):
                return None

            found = None
            if trigger.mode == "image":
                found = self.find_image(trigger)
            elif trigger.mode == "image_absent":
                if self.find_image(trigger) is None:
                    return _fallback_point(trigger)
            elif trigger.mode == "text":
                found = self.find_text(trigger)
            elif trigger.mode == "text_absent":
                if self.find_text(trigger) is None:
                    return _fallback_point(trigger)

            if found:
                return found

            if not self._wait_with_stop(poll):
                return None
            poll = min(max_poll, poll * 1.4)
        return None

    # ------------------------------------------------------------ actions
    def _locate_for_action(
        self, params: Dict[str, Any], target_win: str
    ) -> Optional[Tuple[int, int]]:
        template_path = abs_path(self.macro.trigger.template_path)
        if not template_path:
            return None
        confidence = float(params.get("scan_confidence", self.macro.trigger.confidence))
        timeout = float(params.get("retry_timeout", 0.0) or 0.0)
        interval = max(0.05, float(params.get("retry_interval", 0.25) or 0.25))
        deadline = time.time() + timeout
        while True:
            pos = find_image_on_screen(template_path, target_win, confidence)
            if pos:
                return pos
            if timeout <= 0 or time.time() >= deadline or self._stop_event.is_set():
                return None
            if not self._wait_with_stop(interval):
                return None

    def _dispatch_action(
        self,
        act: Action,
        x: int,
        y: int,
        target_hwnd: Optional[int],
        method: str,
        focus: bool = True,
        origin: Tuple[int, int] = (0, 0),
    ):
        p = act.params

        if method == "shift_window_activate" and target_hwnd is not None and os.name == "nt":
            # Move the window under the real cursor, then post the messages.
            rx = int(x - origin[0])
            ry = int(y - origin[1])
            if act.type == "mouse_move":
                BackgroundInputDispatcher.mouse_move_window(target_hwnd, rx, ry, sync=True)
            elif act.type == "mouse_click":
                BackgroundInputDispatcher.mouse_click_window(
                    target_hwnd,
                    rx,
                    ry,
                    button=p.get("button", "left"),
                    clicks=int(p.get("clicks", 1)),
                    interval=float(p.get("interval", 0.05)),
                    sync=True,
                )
            elif act.type == "mouse_down":
                BackgroundInputDispatcher.mouse_down_window(
                    target_hwnd, rx, ry, button=p.get("button", "left"), sync=True
                )
            elif act.type == "mouse_up":
                BackgroundInputDispatcher.mouse_up_window(
                    target_hwnd, rx, ry, button=p.get("button", "left"), sync=True
                )
            elif act.type == "key_press":
                BackgroundInputDispatcher.key_press(
                    target_hwnd, p.get("key", "enter"), sync=True, spoof_active=True, use_child=True
                )
            elif act.type == "key_write":
                BackgroundInputDispatcher.key_write(
                    target_hwnd,
                    p.get("text", ""),
                    interval=float(p.get("interval", 0.02)),
                    sync=True,
                    spoof_active=True,
                    use_child=True,
                )
            return

        if method == "sendinput" and os.name == "nt":
            if focus and target_hwnd is not None:
                HardwareInputDispatcher.ensure_window_focused(target_hwnd)
            if act.type == "mouse_move":
                HardwareInputDispatcher.mouse_move(x, y)
            elif act.type == "mouse_click":
                HardwareInputDispatcher.mouse_click(
                    x,
                    y,
                    button=p.get("button", "left"),
                    clicks=int(p.get("clicks", 1)),
                    interval=float(p.get("interval", 0.05)),
                )
            elif act.type == "mouse_down":
                HardwareInputDispatcher.mouse_down(x, y, button=p.get("button", "left"))
            elif act.type == "mouse_up":
                HardwareInputDispatcher.mouse_up(x, y, button=p.get("button", "left"))
            elif act.type == "key_press":
                HardwareInputDispatcher.key_press(p.get("key", "enter"))
            elif act.type == "key_write":
                HardwareInputDispatcher.key_write(
                    p.get("text", ""), interval=float(p.get("interval", 0.02))
                )
            return

        if method == "focus_restore_sendinput" and os.name == "nt":
            prev_hwnd = win32gui.GetForegroundWindow() if HAS_WIN32 else None
            prev_cursor = win32api.GetCursorPos() if HAS_WIN32 else None
            try:
                if focus and target_hwnd is not None:
                    HardwareInputDispatcher.ensure_window_focused(target_hwnd)
                if act.type == "mouse_move":
                    HardwareInputDispatcher.mouse_move(x, y)
                elif act.type == "mouse_click":
                    HardwareInputDispatcher.mouse_click(
                        x,
                        y,
                        button=p.get("button", "left"),
                        clicks=int(p.get("clicks", 1)),
                        interval=float(p.get("interval", 0.05)),
                    )
                elif act.type == "mouse_down":
                    HardwareInputDispatcher.mouse_down(x, y, button=p.get("button", "left"))
                elif act.type == "mouse_up":
                    HardwareInputDispatcher.mouse_up(x, y, button=p.get("button", "left"))
                elif act.type == "key_press":
                    HardwareInputDispatcher.key_press(p.get("key", "enter"))
                elif act.type == "key_write":
                    HardwareInputDispatcher.key_write(
                        p.get("text", ""), interval=float(p.get("interval", 0.02))
                    )
            finally:
                if HAS_WIN32 and prev_cursor:
                    try:
                        win32api.SetCursorPos(prev_cursor)
                    except Exception:
                        pass
                if HAS_WIN32 and prev_hwnd and prev_hwnd != target_hwnd:
                    try:
                        win32gui.SetForegroundWindow(prev_hwnd)
                    except Exception:
                        pass
            return

        if (
            method in ("sendmessage_activate", "postmessage_child", "postmessage")
            and target_hwnd is not None
            and HAS_WIN32
        ):
            sync = method == "sendmessage_activate"
            spoof_active = method == "sendmessage_activate"
            use_child = method in ("sendmessage_activate", "postmessage_child")

            if act.type == "mouse_move":
                BackgroundInputDispatcher.mouse_move(
                    target_hwnd, x, y, sync=sync, spoof_active=spoof_active, use_child=use_child
                )
            elif act.type == "mouse_click":
                BackgroundInputDispatcher.mouse_click(
                    target_hwnd,
                    x,
                    y,
                    button=p.get("button", "left"),
                    clicks=int(p.get("clicks", 1)),
                    interval=float(p.get("interval", 0.05)),
                    sync=sync,
                    spoof_active=spoof_active,
                    use_child=use_child,
                )
            elif act.type == "mouse_down":
                BackgroundInputDispatcher.mouse_down(
                    target_hwnd,
                    x,
                    y,
                    button=p.get("button", "left"),
                    sync=sync,
                    spoof_active=spoof_active,
                    use_child=use_child,
                )
            elif act.type == "mouse_up":
                BackgroundInputDispatcher.mouse_up(
                    target_hwnd,
                    x,
                    y,
                    button=p.get("button", "left"),
                    sync=sync,
                    spoof_active=spoof_active,
                    use_child=use_child,
                )
            elif act.type == "key_press":
                BackgroundInputDispatcher.key_press(
                    target_hwnd,
                    p.get("key", "enter"),
                    sync=sync,
                    spoof_active=spoof_active,
                    use_child=use_child,
                )
            elif act.type == "key_write":
                BackgroundInputDispatcher.key_write(
                    target_hwnd,
                    p.get("text", ""),
                    interval=float(p.get("interval", 0.02)),
                    sync=sync,
                    spoof_active=spoof_active,
                    use_child=use_child,
                )
            return

        if act.type == "mouse_move":
            pyautogui.moveTo(x, y, duration=float(p.get("duration", 0.1)))
        elif act.type == "mouse_click":
            pyautogui.click(
                x=x,
                y=y,
                clicks=int(p.get("clicks", 1)),
                interval=float(p.get("interval", 0.05)),
                button=p.get("button", "left"),
            )
        elif act.type == "mouse_down":
            pyautogui.mouseDown(x=x, y=y, button=p.get("button", "left"))
        elif act.type == "mouse_up":
            pyautogui.mouseUp(x=x, y=y, button=p.get("button", "left"))
        elif act.type == "key_press":
            pyautogui.press(p.get("key", "enter"))
        elif act.type == "key_write":
            pyautogui.write(p.get("text", ""), interval=float(p.get("interval", 0.02)))

    # ----------------------------------------------------- system actions
    def _resolve_window(self, target_win: str, explicit: str = "") -> Optional[int]:
        title = (explicit or "").strip()
        if not title or title.lower() in ("macro target", "target"):
            title = target_win or ""
        if HAS_WIN32:
            # Monitor targets have no window handle; window actions fall back
            # to the foreground window, same as "Full Monitor".
            if not title or is_monitor_target(title):
                try:
                    return win32gui.GetForegroundWindow()
                except Exception:
                    return None
            return ScreenCapture.find_hwnd(title)
        return None

    def _run_system_action(self, act: Action, target_win: str) -> bool:
        """Execute window / shell / URL / wheel actions.

        Returns False when the action could not be performed (bad window,
        missing value, unsupported platform).
        """
        p = act.params
        try:
            if act.type in ("window_move", "window_resize", "window_activate"):
                if not HAS_WIN32:
                    self.log(f"[{self.macro.name}] Window actions require Windows.")
                    return False
                hwnd = self._resolve_window(target_win, p.get("window", ""))
                if not hwnd:
                    self.log(
                        f"[{self.macro.name}]   Window not found: {p.get('window') or target_win}"
                    )
                    return False
                if act.type == "window_activate":
                    win32gui.SetForegroundWindow(hwnd)
                    return True
                left, top, right, bot = win32gui.GetWindowRect(hwnd)
                SWP_NOZORDER, SWP_NOACTIVATE = 0x0004, 0x0010
                if act.type == "window_move":
                    x = int(p.get("x", left) or 0)
                    y = int(p.get("y", top) or 0)
                    win32gui.SetWindowPos(
                        hwnd, 0, x, y, 0, 0, 0x0001 | SWP_NOZORDER | SWP_NOACTIVATE
                    )
                else:
                    w = max(1, int(p.get("width", right - left) or 1))
                    h = max(1, int(p.get("height", bot - top) or 1))
                    win32gui.SetWindowPos(
                        hwnd, 0, 0, 0, w, h, 0x0002 | SWP_NOZORDER | SWP_NOACTIVATE
                    )
                return True

            if act.type == "scroll":
                amount = int(p.get("amount", -3) or 0)
                if p.get("x") is not None and p.get("y") is not None:
                    pyautogui.moveTo(int(p["x"]), int(p["y"]))
                pyautogui.scroll(amount)
                return True

            if act.type == "run_command":
                command = str(p.get("command", "")).strip()
                if not command:
                    self.log(f"[{self.macro.name}]   Empty command, skipping.")
                    return False
                show_window = str(p.get("show_window", "")).lower() in ("1", "true", "yes")
                creationflags = 0 if show_window else getattr(subprocess, "CREATE_NO_WINDOW", 0)
                if str(p.get("wait", "")).lower() in ("1", "true", "yes"):
                    subprocess.run(command, shell=True, check=False, creationflags=creationflags)
                else:
                    subprocess.Popen(command, shell=True, creationflags=creationflags)
                return True

            if act.type == "open_url":
                url = str(p.get("url", "")).strip()
                if not url:
                    self.log(f"[{self.macro.name}]   Empty URL, skipping.")
                    return False
                if "://" not in url:
                    url = "https://" + url
                webbrowser.open(url)
                return True

            if act.type == "webhook":
                # {var} substitution in the URL too (a token may live in a
                # variable) — but the URL never appears in any log line.
                url = substitute_variables(str(p.get("url", "")), self._variables).strip()
                if not url:
                    self.log(f"[{self.macro.name}]   Empty webhook URL, skipping.")
                    return False
                payload = build_webhook_payload(p, self._variables)
                if not payload:
                    self.log(f"[{self.macro.name}]   Webhook has no content or embed; skipping.")
                    return False
                try:
                    send_webhook_payload(url, payload, timeout=WEBHOOK_TIMEOUT)
                except Exception as exc:
                    reason = webhook_error_reason(exc)
                    self.log(f"[{self.macro.name}]   Webhook send failed: {reason}")
                    logger.warning("[%s] webhook send failed: %s", self.macro.name, reason)
                    return False
                self.log(f"[{self.macro.name}]   Discord webhook sent.")
                return True
        except Exception as exc:
            self.log(f"[{self.macro.name}]   System action failed: {exc}")
            logger.warning("[%s] System action %s failed: %s", self.macro.name, act.type, exc)
            return False
        return False

    def _apply_action_delay(self, act: Action) -> bool:
        wait_after = float(act.params.get("wait_after", 0.0) or 0.0)
        if wait_after > 0:
            return self._wait_with_stop(wait_after)
        if self.macro.trigger.action_delay > 0:
            return self._wait_with_stop(self.macro.trigger.action_delay)
        return True

    def _execute_actions(self, matched_pos: Tuple[int, int], target_win: str, method: str):
        m = self.macro
        # Monitor targets (Full Monitor / Default Monitor / Monitor N) have no
        # hwnd; mouse/keyboard actions fall through the dispatchers to the
        # SendInput-style absolute-coordinate path.
        hwnd = ScreenCapture.find_hwnd(target_win) if is_window_target(target_win) else None
        # P8: focus the target once per cycle for hardware input.
        if method == "sendinput" and hwnd:
            HardwareInputDispatcher.ensure_window_focused(hwnd)
        focus_each = method not in ("sendinput", "shift_window_activate")

        # Target-relative action coordinates: convert stored coordinates into
        # screen space using the live capture origin, scaling if the window
        # size changed since the macro was authored.  Monitor targets have a
        # fixed rect (window_size is None), so no scaling applies to them.
        origin = (0, 0)
        scale = (1.0, 1.0)
        if target_win != FULL_MONITOR_TARGET:
            frame = self._capture(m.trigger)
            if frame is not None:
                screen, origin = frame
                scale = scale_factors(m.trigger.window_size, (screen.shape[1], screen.shape[0]))
            else:
                logger.warning(
                    "[%s] Capture failed; actions use absolute screen coordinates.",
                    m.name,
                )
                origin, scale = (0, 0), (1.0, 1.0)

        def to_screen(vx, vy):
            return int(origin[0] + vx * scale[0]), int(origin[1] + vy * scale[1])

        saved_rect = None
        if method == "shift_window_activate" and hwnd and HAS_WIN32:
            try:
                saved_rect = win32gui.GetWindowRect(hwnd)
            except Exception as exc:
                logger.warning("[%s] Could not query window rect: %s", m.name, exc)
                saved_rect = None

        try:
            ctx = {
                "matched_pos": matched_pos,
                "target_win": target_win,
                "method": method,
                "hwnd": hwnd,
                "focus_each": focus_each,
                "origin": origin,
                "scale": scale,
                "to_screen": to_screen,
            }
            self._run_action_list(m.actions, ctx)
        finally:
            if saved_rect is not None and hwnd and HAS_WIN32:
                try:
                    BackgroundInputDispatcher.restore_window_position(hwnd, saved_rect)
                except Exception as exc:
                    logger.warning("[%s] Window position restore failed: %s", m.name, exc)

    def _run_action_list(self, actions: List[Action], ctx: Dict[str, Any], depth: int = 0):
        """Run a list of actions (top-level sequence or a condition branch)."""
        total = len(actions)
        for idx, act in enumerate(actions, start=1):
            if self._stop_event.is_set():
                break
            while self._paused and not self._stop_event.is_set():
                time.sleep(0.05)
            if not self._run_single_action(act, idx, total, ctx, depth):
                break

    def _run_single_action(
        self,
        act: Action,
        idx: int,
        total: int,
        ctx: Dict[str, Any],
        depth: int = 0,
    ) -> bool:
        """Execute one action.  Returns False when the action loop must stop."""
        m = self.macro
        p = act.params

        if act.type == "condition":
            self._run_condition(act, ctx, depth)
            return True

        if act.type == "set_variable":
            var = str(p.get("var") or "").strip()
            if var:
                value = substitute_variables(str(p.get("value", "")), self._variables)
                self._variables[var] = value
                self.log(f"[{m.name}]   [{idx}/{total}] Set '{var}' = {value}")
            return True

        if act.type == "capture_text":
            self.log(f"[{m.name}]   [{idx}/{total}] {act.summary()}")
            var = str(p.get("var") or "").strip()
            if var:
                text = self._capture_ocr_text()
                self._variables[var] = text
                self.log(f"[{m.name}]   Captured {len(text)} char(s) into '{var}'.")
            return True

        if act.type == "wait":
            if act.params.get("random"):
                lo = float(act.params.get("random_min", 0.1))
                hi = float(act.params.get("random_max", 1.0))
                secs = random.uniform(min(lo, hi), max(lo, hi))
            else:
                secs = float(act.params.get("seconds", 1.0))
            return self._wait_with_stop(secs)

        if act.type in SYSTEM_ACTIONS:
            self.log(f"[{m.name}]   [{idx}/{total}] {act.summary()}")
            self._run_system_action(act, ctx["target_win"])
            return self._apply_action_delay(act)

        if act.type == "key_write":
            text = substitute_variables(str(p.get("text", "")), self._variables)
            if text != p.get("text", ""):
                act = Action(type=act.type, params={**p, "text": text})

        x, y = ctx["matched_pos"]
        if p.get("x") is not None and p.get("y") is not None:
            x, y = ctx["to_screen"](p.get("x"), p.get("y"))

        if act.type in ("mouse_click", "mouse_move", "mouse_down", "mouse_up") and p.get(
            "use_macro_image"
        ):
            found_pos = self._locate_for_action(p, ctx["target_win"])
            if found_pos is None:
                self.log(f"[{m.name}]   [{idx}/{total}] Macro image not found, skipping.")
                return True
            x = found_pos[0] + int(int(p.get("offset_x", 0)) * ctx["scale"][0])
            y = found_pos[1] + int(int(p.get("offset_y", 0)) * ctx["scale"][1])

        self.log(f"[{m.name}]   [{idx}/{total}] ({ctx['method']}) {act.summary()}")
        self._dispatch_action(
            act,
            int(x),
            int(y),
            ctx["hwnd"],
            ctx["method"],
            focus=ctx["focus_each"],
            origin=ctx["origin"],
        )

        wait_after = float(p.get("wait_after", 0.0) or 0.0)
        if wait_after > 0:
            return self._wait_with_stop(wait_after)
        if m.trigger.action_delay > 0:
            return self._wait_with_stop(m.trigger.action_delay)
        return True

    # ------------------------------------------- conditions and variables
    def _run_condition(self, act: Action, ctx: Dict[str, Any], depth: int):
        """Evaluate a ``condition`` action and run the matching branch."""
        m = self.macro
        p = act.params
        if depth >= MAX_CONDITION_DEPTH:
            logger.warning(
                "[%s] Condition nested deeper than %d levels; ignoring it.",
                m.name,
                MAX_CONDITION_DEPTH,
            )
            return
        context = {
            "template_path": m.trigger.template_path or "",
            "confidence": m.trigger.confidence,
        }
        try:
            found, _info = evaluate_condition(p, context, self._condition_finder)
        except Exception as exc:
            logger.warning("[%s] Condition check failed: %s", m.name, exc)
            found = False
        self.log(
            f"[{m.name}]   Condition {'matched' if found else 'not matched'}; "
            f"running '{branch_key(found)}' branch."
        )
        self._run_sub_actions(p.get(branch_key(found)), ctx, depth + 1)

    def _run_sub_actions(self, raw_actions: Any, ctx: Dict[str, Any], depth: int):
        """Convert raw sub-action dicts to Action objects and execute them."""
        self._run_action_list(actions_from_raw(raw_actions), ctx, depth=depth)

    def _condition_finder(self, check, template_path, target_text, confidence, context):
        """Real screen lookup behind evaluate_condition (injectable in tests).

        Returns ``(found, info)`` where info is the match tuple for image
        checks or the recognized OCR text for text checks.
        """
        try:
            view = self._view(self.macro.trigger)
        except Exception as exc:
            logger.warning("[%s] Condition capture failed: %s", self.macro.name, exc)
            return False, None
        if view is None:
            # Missing target window: conditions simply do not match.
            return False, None
        view, _base = view
        if check == "text":
            text = self._ocr_view_text(view)
            if not target_text:
                return False, text
            return (target_text.lower() in text.lower()), text
        path = template_path or self.macro.trigger.template_path
        template = self._template(path) if path else None
        if template is None:
            self.log(f"[{self.macro.name}] Condition template missing: {path or '(none)'}.")
            return False, None
        match = match_template(view, template, confidence)
        return (match is not None), match

    def _capture_ocr_text(self) -> str:
        """OCR the macro's current view and return the recognized text."""
        try:
            view = self._view(self.macro.trigger)
        except Exception as exc:
            logger.warning("[%s] Capture failed during text capture: %s", self.macro.name, exc)
            return ""
        if view is None:
            return ""
        return self._ocr_view_text(view[0])

    def _ocr_view_text(self, view: "cv2.Mat") -> str:
        """Run OCR over a captured view, mirroring find_text preprocessing."""
        gray = cv2.cvtColor(view, cv2.COLOR_BGR2GRAY)
        if gray.shape[1] < 400:
            gray = cv2.resize(gray, None, fx=1.5, fy=1.5, interpolation=cv2.INTER_CUBIC)
        try:
            return pytesseract.image_to_string(gray) or ""
        except Exception as exc:
            self.log(f"[{self.macro.name}] OCR failed: {exc}")
            logger.warning("[%s] OCR failed: %s", self.macro.name, exc)
            return ""

    def _run_loop(self):
        m = self.macro
        trig = m.trigger
        target_win = trig.target_window
        method = trig.input_method
        iteration = 0
        start_time = time.time()

        self.log(
            f"[{m.name}] ON (loop={'ON' if trig.loop_enabled else 'OFF'}, "
            f"cooldown={trig.cooldown_seconds}s, input={method})."
        )

        try:
            while not self._stop_event.is_set():
                if trig.max_cycles and iteration >= trig.max_cycles:
                    self.log(f"[{m.name}] Reached max cycles ({trig.max_cycles}).")
                    break
                if trig.stop_after_seconds and time.time() - start_time >= trig.stop_after_seconds:
                    self.log(f"[{m.name}] Reached time limit ({trig.stop_after_seconds}s).")
                    break
                # Re-resolve the target every cycle: a window-targeted macro
                # whose window is gone stops itself (monitor targets, unlike
                # windows, always exist and are never checked).
                if self._target_missing(trig):
                    break

                iteration += 1
                matched_pos = self.wait_for_trigger(trig)
                if self._stop_event.is_set() or matched_pos is None:
                    break

                self._set_running_actions(True)
                self.log(f"[{m.name}] RUN cycle #{iteration} ({len(m.actions)} action(s))...")
                cycle_start = time.perf_counter()
                try:
                    self._variables = {}  # fresh per-run variable scope
                    self._execute_actions(matched_pos, target_win, method)
                except BaseException:
                    stats.record_run(
                        self.profile_name,
                        m.name,
                        ok=False,
                        seconds=time.perf_counter() - cycle_start,
                    )
                    raise
                else:
                    stats.record_run(
                        self.profile_name,
                        m.name,
                        ok=True,
                        seconds=time.perf_counter() - cycle_start,
                    )
                finally:
                    self._set_running_actions(False)

                if self.on_run:
                    try:
                        self.on_run(m.name)
                    except Exception:
                        logger.exception("[%s] on_run callback failed.", m.name)

                if self._stop_event.is_set():
                    break
                if trig.fire_once:
                    self.log(f"[{m.name}] Fire-once trigger matched; stopping.")
                    break
                if self._once:
                    self.log(f"[{m.name}] Run-once complete.")
                    break

                cd = max(0.0, float(trig.cooldown_seconds))
                if cd > 0:
                    self.cooldown_until = time.time() + cd
                    self.on_state_change(m.name, "CD")
                    self.log(f"[{m.name}] CD for {cd}s...")
                    if not self._wait_with_stop(cd):
                        break
                    self.cooldown_until = 0.0
                    self.on_state_change(m.name, "ON")

                if not trig.loop_enabled or self._stop_event.is_set():
                    break
                if not self._wait_with_stop(max(0.05, trig.loop_delay)):
                    break
        except Exception:
            # Daemon threads crash quietly by default; keep the traceback in
            # the log file, then re-raise so the thread ends as before.
            logger.exception("[%s] Run loop crashed.", m.name)
            raise
        finally:
            self.cooldown_until = 0.0
            with self._state_lock:
                self._running_actions = False
            self._stop_event.set()
            self.log(f"[{m.name}] OFF.")
            self.on_state_change(self.macro.name, "OFF")


class MacroRunnerManager:
    def __init__(self, log_callback, on_state_change, on_run=None, profile_provider=None):
        self.log = log_callback
        self.on_state_change = on_state_change
        self.on_run = on_run
        self.profile_provider = profile_provider
        self.workers: Dict[str, MacroWorker] = {}
        self.last_run: Dict[str, float] = {}

    def _current_profile_name(self) -> str:
        if not self.profile_provider:
            return ""
        try:
            return self.profile_provider() or ""
        except Exception:
            return ""

    def _new_worker(self, macro: Macro, once: bool = False) -> MacroWorker:
        macro_copy = Macro.from_dict(macro.to_dict())
        return MacroWorker(
            macro_copy,
            self.log,
            self.on_state_change,
            on_run=self._handle_run,
            profile_name=self._current_profile_name(),
        )

    def _handle_run(self, name: str):
        self.last_run[name] = time.time()
        if self.on_run:
            self.on_run(name)

    def get_state(self, macro_name: str) -> str:
        w = self.workers.get(macro_name)
        return w.get_state_code() if w else "OFF"

    def is_enabled(self, macro_name: str) -> bool:
        w = self.workers.get(macro_name)
        return w.is_enabled if w else False

    def is_running_actions(self, macro_name: str) -> bool:
        w = self.workers.get(macro_name)
        return w.is_running_actions if w else False

    def cooldown_remaining(self, macro_name: str) -> float:
        w = self.workers.get(macro_name)
        return w.cooldown_remaining if w else 0.0

    def last_run_time(self, macro_name: str) -> float:
        return self.last_run.get(macro_name, 0.0)

    def last_match(self, macro_name: str):
        """Return ``(rect, score)`` for the macro's most recent fresh match."""
        w = self.workers.get(macro_name)
        return w.last_match() if w else None

    def check_target_ready(self, trigger: MacroTrigger) -> Optional[str]:
        """None when the trigger's scan target is ready, else a problem string.

        UI hook: call this before starting a macro to prompt the user when
        e.g. the target window is not open (see :func:`check_target_ready`).
        """
        return check_target_ready(trigger)

    def start(self, macro: Macro):
        self.stop(macro.name)
        worker = self._new_worker(macro)
        self.workers[macro.name] = worker
        worker.start()

    def run_once(self, macro: Macro):
        self.stop(macro.name)
        worker = self._new_worker(macro, once=True)
        self.workers[macro.name] = worker
        worker.start(once=True)

    def stop(self, macro_name: str):
        w = self.workers.get(macro_name)
        if w:
            w.stop()

    def toggle(self, macro: Macro):
        if self.is_enabled(macro.name):
            self.stop(macro.name)
        else:
            self.start(macro)

    def start_all(self, macros: List[Macro]):
        for m in macros:
            if m.enabled:
                self.start(m)

    def stop_all(self):
        for w in list(self.workers.values()):
            w.stop()

    def pause_all(self):
        for w in self.workers.values():
            w.pause()

    def resume_all(self):
        for w in self.workers.values():
            w.resume()


def test_macro_match(macro: Macro) -> Dict[str, Any]:
    """U1: run the trigger once and return match details for a preview dialog."""
    trig = macro.trigger
    result: Dict[str, Any] = {
        "mode": trig.mode,
        "found": False,
        "confidence": 0.0,
        "position": None,
        "crop": None,
        "template": None,
        "error": "",
    }
    if trig.mode == "delay":
        result["found"] = True
        result["error"] = "Delay triggers always fire."
        return result

    try:
        frame = CAPTURE_CACHE.get(trig.target_window)
    except Exception as exc:
        result["error"] = f"Capture failed: {exc}"
        return result
    if frame is None:
        result["error"] = f"Target window '{trig.target_window}' is not open."
        return result
    screen, origin = frame

    view, base = _region_view(trig, screen, origin)

    if trig.mode in ("image", "image_absent"):
        paths = trig.all_templates()
        if not paths:
            result["error"] = "No template image configured."
            return result
        best = None
        for path in paths:
            template = load_template(abs_path(path))
            if template is None:
                continue
            match = match_template(view, template, 0.0)
            if match and (best is None or match[2] > best[0][2]):
                best = (match, template)
        if best is None:
            result["error"] = "Template could not be matched."
            return result
        match, template = best
        x, y, score = match
        th, tw = template.shape[:2]
        result["confidence"] = float(score)
        result["template"] = template
        result["found"] = score >= trig.confidence
        result["position"] = (base[0] + x + tw // 2, base[1] + y + th // 2)
        pad = 30
        cx0 = max(0, x - pad)
        cy0 = max(0, y - pad)
        cx1 = min(view.shape[1], x + tw + pad)
        cy1 = min(view.shape[0], y + th + pad)
        result["crop"] = view[cy0:cy1, cx0:cx1].copy()
        return result

    # text / text_absent
    target = trig.target_text.strip()
    if not target:
        result["error"] = "No text configured."
        return result
    gray = cv2.cvtColor(view, cv2.COLOR_BGR2GRAY)
    try:
        data = pytesseract.image_to_data(gray, output_type=pytesseract.Output.DICT)
    except Exception as exc:
        result["error"] = f"OCR failed: {exc}"
        return result
    pattern = None
    if trig.regex:
        try:
            pattern = re.compile(target, re.IGNORECASE)
        except re.error as exc:
            result["error"] = f"Invalid regex: {exc}"
            return result
    for i in range(len(data["text"])):
        word = (data["text"][i] or "").strip()
        if not word:
            continue
        if pattern is not None:
            hit = pattern.search(word) is not None
        else:
            hit = target.lower() in word.lower() or word.lower() in target.lower()
        if hit:
            result["found"] = True
            result["confidence"] = 1.0
            result["position"] = (
                base[0] + data["left"][i] + data["width"][i] // 2,
                base[1] + data["top"][i] + data["height"][i] // 2,
            )
            break
    if trig.mode == "text_absent":
        result["found"] = not result["found"]
    if not result["error"] and not result["found"] and trig.mode == "text":
        result["error"] = "Text not found on screen."
    return result
