"""Tests for window/monitor scan-target handling.

Covers: Mimic self-window exclusion (pid filter), monitor-target naming and
rect resolution, the ``check_target_ready`` UI hook, missing-window => no
scan + stop behavior in the worker run loop, and the "Scan entire target"
store/display round-trip helpers.  All Windows specifics (window tables,
monitor rects, ImageGrab) are faked via monkeypatch, so no second monitor or
foreign window is required.
"""

import logging
import os

import numpy as np
import pytest
from PIL import Image

from mimic import capture, worker
from mimic.models import Macro, MacroTrigger


# ---------------------------------------------------------------------
# helpers
# ---------------------------------------------------------------------
def make_worker(target: str, **trigger_kwargs):
    """Build a MacroWorker with list-based log/state collectors."""
    params = {"mode": "image", "target_window": target, "poll_interval": 0.05}
    params.update(trigger_kwargs)
    macro = Macro(name="TestMacro", trigger=MacroTrigger(**params))
    logs = []
    states = []
    w = worker.MacroWorker(macro, logs.append, lambda _n, s: states.append(s))
    return w, logs, states


# ---------------------------------------------------------------------
# self-window exclusion (change 3)
# ---------------------------------------------------------------------
def test_filter_own_windows_drops_own_pid():
    # Unknown pids are dropped too: the filter can never accidentally keep
    # one of Mimic's own windows.
    hwnds = [101, 102, 103]
    pid_of = {101: 9999, 102: os.getpid(), 103: None}
    assert capture.filter_own_windows(hwnds, pid_of.get) == [101]


def test_filter_own_windows_empty():
    assert capture.filter_own_windows([], lambda _h: os.getpid()) == []


def test_is_own_window_uses_process_id(monkeypatch):
    assert capture.HAS_WIN32, "self-window tests require the win32 modules"
    table = {55: (7, os.getpid()), 56: (7, 4242)}
    monkeypatch.setattr(capture.win32process, "GetWindowThreadProcessId", lambda h: table[h])
    assert capture.is_own_window(55) is True
    assert capture.is_own_window(56) is False
    assert capture.is_own_window(0) is False


def test_is_own_window_without_win32(monkeypatch):
    monkeypatch.setattr(capture, "HAS_WIN32", False)
    assert capture.is_own_window(123) is False


# ---------------------------------------------------------------------
# monitor target naming and resolution (change 4)
# ---------------------------------------------------------------------
def test_target_classification():
    assert capture.is_monitor_target("Full Monitor")
    assert capture.is_monitor_target("Default Monitor")
    assert capture.is_monitor_target("Monitor 2")
    assert capture.is_monitor_target(" Monitor 12 ")
    assert not capture.is_monitor_target("Notepad")
    assert not capture.is_monitor_target("")
    # A display label is not a stable name.
    assert not capture.is_monitor_target("Monitor 2 (1920x1080)")

    assert capture.is_window_target("Notepad")
    assert capture.is_window_target("proc:game.exe")
    assert not capture.is_window_target("Full Monitor")
    assert not capture.is_window_target("Default Monitor")
    assert not capture.is_window_target("Monitor 2")
    assert not capture.is_window_target("")


def test_monitor_names_single_monitor():
    rects = [(0, 0, 1920, 1080, True)]
    assert capture.monitor_names_from_rects(rects) == ["Default Monitor"]


def test_monitor_names_two_monitors():
    rects = [(0, 0, 1920, 1080, True), (1920, 0, 2560, 1440, False)]
    assert capture.monitor_names_from_rects(rects) == ["Default Monitor", "Monitor 2"]


def test_monitor_names_sorted_by_position():
    rects = [
        (0, 0, 100, 100, True),
        (1000, 0, 100, 100, False),
        (-1000, 0, 100, 100, False),
    ]
    assert capture.monitor_names_from_rects(rects) == [
        "Default Monitor",
        "Monitor 2",
        "Monitor 3",
    ]


def test_monitor_names_degenerate_without_primary_flag():
    rects = [(500, 0, 100, 100, False), (-500, 0, 100, 100, False)]
    assert capture.monitor_names_from_rects(rects) == ["Default Monitor", "Monitor 2"]


def test_monitor_names_empty():
    assert capture.monitor_names_from_rects([]) == []


def test_monitor_rect_resolution(monkeypatch):
    rects = [(0, 0, 1920, 1080, True), (1920, 0, 2560, 1440, False)]
    monkeypatch.setattr(capture, "_monitor_rects", lambda: rects)
    assert capture.monitor_rect("Default Monitor") == (0, 0, 1920, 1080)
    assert capture.monitor_rect("Monitor 1") == (0, 0, 1920, 1080)
    assert capture.monitor_rect("Monitor 2") == (1920, 0, 2560, 1440)
    assert capture.monitor_rect("Monitor 3") is None  # not attached
    assert capture.monitor_rect("Full Monitor") is None  # legacy path
    assert capture.monitor_rect("Notepad") is None


# ---------------------------------------------------------------------
# store/display round-trip for the form (changes 2 + 4)
# ---------------------------------------------------------------------
def test_monitor_label_round_trip(monkeypatch):
    rects = {"Monitor 2": (1920, 0, 2560, 1440)}
    monkeypatch.setattr(capture, "monitor_rect", lambda name: rects.get(name))
    display = capture.monitor_display_from_stable("Monitor 2")
    assert display == "Monitor 2 (2560x1440)"
    assert capture.monitor_stable_from_display(display) == "Monitor 2"


def test_monitor_stable_from_display_passthrough():
    assert capture.monitor_stable_from_display("Full Monitor") == "Full Monitor"
    assert capture.monitor_stable_from_display("Notepad") == "Notepad"
    assert capture.monitor_stable_from_display("Default Monitor (3840x2160)") == "Default Monitor"


def test_monitor_display_from_stable_ignores_non_monitors():
    assert capture.monitor_display_from_stable("Full Monitor") is None
    assert capture.monitor_display_from_stable("Notepad") is None


def test_monitor_label_falls_back_without_rect():
    assert capture.monitor_label_for_rect("Monitor 2", None) == "Monitor 2"
    assert capture.monitor_label_for_rect("Monitor 2", (0, 0, 800, 600)) == "Monitor 2 (800x600)"


# ---------------------------------------------------------------------
# check_target_ready API (change 1a)
# ---------------------------------------------------------------------
@pytest.mark.parametrize(
    "target", ["Full Monitor", "Default Monitor", "Monitor 2", "Monitor 3", ""]
)
def test_check_target_ready_monitor_targets_always_ready(target):
    assert worker.check_target_ready(MacroTrigger(target_window=target)) is None


def test_check_target_ready_open_window(monkeypatch):
    monkeypatch.setattr(capture.ScreenCapture, "find_hwnd", staticmethod(lambda t: 12345))
    assert worker.check_target_ready(MacroTrigger(target_window="Notepad")) is None


def test_check_target_ready_missing_window(monkeypatch):
    monkeypatch.setattr(capture.ScreenCapture, "find_hwnd", staticmethod(lambda t: None))
    problem = worker.check_target_ready(MacroTrigger(target_window="Ghost App"))
    assert problem is not None
    assert "Ghost App" in problem


def test_manager_check_target_ready_hook(monkeypatch):
    mgr = worker.MacroRunnerManager(lambda _m: None, lambda _n, _s: None)
    assert mgr.check_target_ready(MacroTrigger(target_window="Full Monitor")) is None
    monkeypatch.setattr(capture.ScreenCapture, "find_hwnd", staticmethod(lambda t: None))
    assert "Ghost" in mgr.check_target_ready(MacroTrigger(target_window="Ghost"))


def test_worker_check_target_ready_method(monkeypatch):
    w, _logs, _states = make_worker("Full Monitor")
    assert w.check_target_ready() is None
    monkeypatch.setattr(capture.ScreenCapture, "find_hwnd", staticmethod(lambda t: None))
    assert "Ghost App" in w.check_target_ready(MacroTrigger(target_window="Ghost App"))


# ---------------------------------------------------------------------
# missing window => no scan, worker stops itself (changes 1b + 2)
# ---------------------------------------------------------------------
def test_missing_target_log_is_throttled():
    w, logs, _states = make_worker("Ghost App")
    message = "Target window 'Ghost App' is not open."
    w._report_missing_target(message)
    w._report_missing_target(message)
    assert len(logs) == 1
    w._last_missing_target_log = 0.0
    w._report_missing_target(message)
    assert len(logs) == 2


def test_run_loop_stops_when_window_missing(monkeypatch, caplog):
    monkeypatch.setattr(
        worker,
        "check_target_ready",
        lambda trig: f"Target window '{trig.target_window}' is not open.",
    )
    scanned = []

    def fake_get(_target):
        scanned.append(_target)
        return (np.zeros((10, 10, 3), dtype=np.uint8), (0, 0))

    monkeypatch.setattr(worker.CAPTURE_CACHE, "get", fake_get)
    w, logs, states = make_worker("Ghost App")
    with caplog.at_level(logging.WARNING, logger="mimic.worker"):
        w.start()
        w._thread.join(timeout=5)
    assert not w._thread.is_alive()
    # Missing window => no scan at all (never a whole-monitor fallback).
    assert scanned == []
    assert any("not open" in msg for msg in logs)
    assert any("not open" in rec.message for rec in caplog.records)
    assert states and states[-1] == "OFF"


def test_run_loop_full_monitor_is_not_blocked(data_dirs, monkeypatch):
    """'Full Monitor' targets are always ready; the run loop proceeds normally."""
    scanned = []

    def fake_get(target):
        scanned.append(target)
        return None  # capture itself may fail; the target is still ready

    monkeypatch.setattr(worker.CAPTURE_CACHE, "get", fake_get)
    w, logs, states = make_worker("Full Monitor", mode="delay", delay_seconds=0.05, max_cycles=1)
    w.start()
    w._thread.join(timeout=5)
    assert not w._thread.is_alive()
    assert states and states[-1] == "OFF"
    assert not any("not open" in msg for msg in logs)


def test_capture_missing_window_returns_none(monkeypatch):
    """capture_target must never fall back to the whole monitor for windows."""
    monkeypatch.setattr(
        capture.ScreenCapture, "capture_window_background", staticmethod(lambda t: None)
    )
    monkeypatch.setattr(capture.ScreenCapture, "find_hwnd", staticmethod(lambda t: None))
    monkeypatch.setattr(capture.gw, "getWindowsWithTitle", lambda t: [])
    assert capture.ScreenCapture.capture_target("Ghost App") is None


def test_capture_monitor_target_uses_monitor_rect(monkeypatch):
    monkeypatch.setattr(capture, "monitor_rect", lambda name: (100, 200, 640, 480))
    grabbed = {}
    img = Image.fromarray(np.zeros((480, 640, 3), dtype=np.uint8))

    def fake_grab(bbox=None, all_screens=False):
        grabbed["bbox"] = bbox
        grabbed["all_screens"] = all_screens
        return img

    monkeypatch.setattr(capture.ImageGrab, "grab", fake_grab)
    frame = capture.ScreenCapture.capture_target("Monitor 2")
    assert frame is not None
    bgr, origin = frame
    assert grabbed["bbox"] == (100, 200, 740, 680)
    assert grabbed["all_screens"] is True
    assert origin == (100, 200)
    assert bgr.shape == (480, 640, 3)


def test_capture_full_monitor_keeps_legacy_path(monkeypatch):
    grabbed = {}
    img = Image.fromarray(np.zeros((100, 200, 3), dtype=np.uint8))

    def fake_grab(bbox=None, all_screens=False):
        grabbed["bbox"] = bbox
        return img

    monkeypatch.setattr(capture.ImageGrab, "grab", fake_grab)
    frame = capture.ScreenCapture.capture_target("Full Monitor")
    assert frame is not None
    _bgr, origin = frame
    assert grabbed["bbox"] is None  # plain whole-virtual-screen grab
    assert origin == (0, 0)


def test_capture_cache_returns_none_for_missing_target(monkeypatch):
    monkeypatch.setattr(capture.ScreenCapture, "capture_target", staticmethod(lambda t: None))
    cache = capture.CaptureCache(interval=0.01)
    assert cache.get("Ghost App") is None


# ---------------------------------------------------------------------
# region scaling rules (change 4: monitor targets never scale)
# ---------------------------------------------------------------------
def test_resolve_region_monitor_target_not_scaled():
    trig = MacroTrigger(region=(10, 20, 30, 40), target_window="Monitor 2")
    assert worker._resolve_region(trig, (1080, 1920)) == (10, 20, 30, 40)


def test_resolve_region_full_monitor_not_scaled():
    trig = MacroTrigger(
        region=(10, 20, 30, 40), target_window="Full Monitor", window_size=(100, 200)
    )
    assert worker._resolve_region(trig, (400, 200)) == (10, 20, 30, 40)


def test_resolve_region_window_target_scaled():
    trig = MacroTrigger(region=(10, 20, 30, 40), target_window="Notepad", window_size=(100, 200))
    assert worker._resolve_region(trig, (400, 200)) == (20, 40, 60, 80)


# ---------------------------------------------------------------------
# action-coordinate mapping (change 4: monitor targets have no hwnd)
# ---------------------------------------------------------------------
def test_execute_actions_monitor_target_has_no_hwnd(monkeypatch):
    resolved = []
    monkeypatch.setattr(
        capture.ScreenCapture,
        "find_hwnd",
        staticmethod(lambda t: resolved.append(t) or None),
    )

    def fake_get(_target):
        return (np.zeros((480, 640, 3), dtype=np.uint8), (1920, 0))

    monkeypatch.setattr(worker.CAPTURE_CACHE, "get", fake_get)
    w, _logs, _states = make_worker("Monitor 2")
    w._execute_actions((0, 0), "Monitor 2", "pyautogui")
    assert resolved == []  # monitor targets never resolve a window handle

    w2, _logs, _states = make_worker("Notepad")
    w2._execute_actions((0, 0), "Notepad", "pyautogui")
    assert resolved == ["Notepad"]  # window targets still do


# ---------------------------------------------------------------------
# legacy stored values keep working (schema compatibility)
# ---------------------------------------------------------------------
def test_legacy_trigger_dict_round_trip():
    trig = Macro.from_dict(
        {
            "name": "m",
            "trigger": {
                "mode": "image",
                "target_window": "Full Monitor",
                "scan_whole_screen": True,
            },
        }
    ).trigger
    assert trig.target_window == "Full Monitor"
    assert trig.scan_whole_screen is True
    assert Macro.from_dict({"name": "m", "trigger": {}}).trigger.target_window == "Full Monitor"
