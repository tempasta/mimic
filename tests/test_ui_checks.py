"""Unit tests for the pure UI check helpers.

Covers the scan-target status label decision (macro_form.target_status_for),
the start-blocking decision (app.blocked_macros) and the monitor-target
routing the pre-start / health checks rely on.  No Tk widgets are created;
the readiness probe is injected so tests never touch real window lookups.
"""

from types import SimpleNamespace

from mimic.app import blocked_macros
from mimic.capture import FULL_MONITOR_TARGET, is_window_target
from mimic.macro_form import TARGET_STATUS_TEXT, preview_info_text, target_status_for
from mimic.worker import check_target_ready


def _trigger(target):
    return SimpleNamespace(target_window=target)


def _macro(name, target):
    return SimpleNamespace(name=name, trigger=_trigger(target))


OK = (TARGET_STATUS_TEXT["ok"], "ok")
ERR = (TARGET_STATUS_TEXT["err"], "err")

MISSING = "Target window 'Ghost Window' is not open."


class TestTargetStatusFor:
    def test_no_trigger_gives_empty_label(self):
        assert target_status_for(None) == ("", "")

    def test_monitor_targets_are_always_found(self):
        for target in (FULL_MONITOR_TARGET, "Default Monitor", "Monitor 2", "Monitor 3"):
            assert target_status_for(_trigger(target)) == OK

    def test_ready_window_is_found(self):
        assert target_status_for(_trigger("Ghost Window"), check=lambda _t: None) == OK

    def test_missing_window_is_not_found(self):
        status = target_status_for(_trigger("Ghost Window"), check=lambda _t: MISSING)
        assert status == ERR

    def test_lookup_exception_is_treated_as_not_found(self):
        def boom(_trigger):
            raise RuntimeError("win32 exploded")

        assert target_status_for(_trigger("Ghost Window"), check=boom) == ERR

    def test_default_probe_is_worker_check_target_ready(self):
        # "Full Monitor" never resolves a window, so the real probe is safe.
        assert target_status_for(_trigger(FULL_MONITOR_TARGET)) == OK


class TestBlockedMacros:
    def test_no_macros_no_blocks(self):
        assert blocked_macros([]) == []

    def test_monitor_targets_never_block(self):
        macros = [
            _macro("full", FULL_MONITOR_TARGET),
            _macro("second", "Monitor 2"),
            _macro("default", "Default Monitor"),
        ]
        assert blocked_macros(macros) == []

    def test_missing_window_blocks_with_reason(self):
        assert blocked_macros([_macro("A", "Ghost Window")], check=lambda _t: MISSING) == [
            ("A", MISSING)
        ]

    def test_ready_window_does_not_block(self):
        assert blocked_macros([_macro("A", "Ghost Window")], check=lambda _t: None) == []

    def test_probe_exception_blocks_instead_of_raising(self):
        def boom(_trigger):
            raise OSError("window enumeration failed")

        blocked = blocked_macros([_macro("A", "Ghost Window")], check=boom)
        assert len(blocked) == 1
        assert blocked[0][0] == "A"
        assert blocked[0][1]  # some human-readable reason

    def test_mixed_macros_report_only_blocked(self):
        def probe(trigger):
            if is_window_target(trigger.target_window):
                return MISSING
            return None

        macros = [_macro("ready", "Monitor 2"), _macro("broken", "Ghost Window")]
        assert blocked_macros(macros, check=probe) == [("broken", MISSING)]


class TestHealthCheckMonitorRouting:
    """The health check must classify monitor targets as ready, not as
    missing windows (they are not window titles)."""

    def test_monitor_targets_are_not_window_targets(self):
        assert not is_window_target(FULL_MONITOR_TARGET)
        assert not is_window_target("Default Monitor")
        assert not is_window_target("Monitor 2")

    def test_window_titles_are_window_targets(self):
        assert is_window_target("Untitled - Notepad")
        assert is_window_target("proc:notepad.exe")

    def test_real_check_ready_for_monitor_targets(self):
        for target in (FULL_MONITOR_TARGET, "Default Monitor", "Monitor 2"):
            assert check_target_ready(_trigger(target)) is None


def test_preview_info_text_truncates_long_names():
    # Long file names are truncated so the fixed-width caption never wraps
    # and the form never changes size between macros.
    short = preview_info_text("btn.png", 120, 40)
    assert short == "btn.png\n120x40px"
    name = "a_very_long_template_file_name.png"
    long = preview_info_text(name, 640, 480)
    assert long.startswith(name[:17] + "…")
    assert long.endswith("\n640x480px")
    assert len(long.splitlines()[0]) <= 18
