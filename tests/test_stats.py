"""Tests for mimic.stats: persistence round-trips, aggregation, thread safety."""

import json
import logging
import os
import threading

import pytest

from mimic import stats


@pytest.fixture()
def stats_env(tmp_path, monkeypatch):
    """Point the stats module at a temp file and start from empty state."""
    path = tmp_path / "data" / "stats.json"
    monkeypatch.setattr(stats, "STATS_FILE", str(path))
    stats._reset_for_tests()
    yield stats, path
    stats._reset_for_tests()


def test_record_flush_reload_round_trip(stats_env):
    s, path = stats_env
    s.record_run("Game", "farm", True, 1.5)
    s.record_run("Game", "farm", False, 2.5)
    s.record_run("Game", "farm", True, 0.25)
    s.record_run("Game", "quest", True, 0.25)
    s.flush()

    assert os.path.exists(path)
    # Simulate an app restart: forget memory, reload from disk.
    s._reset_for_tests()
    snapshot = s.counters()
    farm = snapshot["Game"]["farm"]
    assert farm["runs"] == 3
    assert farm["successes"] == 2
    assert farm["failures"] == 1
    assert farm["total_seconds"] == pytest.approx(4.25)
    assert farm["last_run"] > 0
    assert snapshot["Game"]["quest"]["runs"] == 1


def test_counters_reflect_recorded_runs_without_flush(stats_env):
    s, _path = stats_env
    s.record_run("Game", "farm", True, 1.0)
    s.record_run("Game", "farm", True, 3.0)
    s.record_run("Game", "farm", False, 2.0)

    snapshot = s.counters()
    farm = snapshot["Game"]["farm"]
    assert farm["runs"] == 3
    assert farm["successes"] == 2
    assert farm["failures"] == 1
    assert farm["total_seconds"] == pytest.approx(6.0)


def test_negative_duration_is_clamped(stats_env):
    s, _path = stats_env
    s.record_run("Game", "farm", True, -5.0)
    assert s.counters()["Game"]["farm"]["total_seconds"] == 0.0


def test_corrupt_file_is_tolerated(stats_env, caplog):
    s, path = stats_env
    path.parent.mkdir(parents=True)
    path.write_text("not json at all", encoding="utf-8")
    s._reset_for_tests()

    with caplog.at_level(logging.WARNING, logger="mimic.stats"):
        assert s.counters() == {}
    assert "stats" in caplog.text.lower()

    # Recording still works after a corrupt start.
    s.record_run("Game", "farm", True, 1.0)
    s.flush()
    with open(path, encoding="utf-8") as fh:
        data = json.load(fh)
    assert data["Game"]["farm"]["runs"] == 1


def test_malformed_entries_are_normalized(stats_env):
    s, path = stats_env
    path.parent.mkdir(parents=True)
    with open(path, "w", encoding="utf-8") as fh:
        json.dump({"Game": {"farm": {"runs": "x", "total_seconds": None}}}, fh)
    s._reset_for_tests()

    farm = s.counters()["Game"]["farm"]
    assert farm["runs"] == 0
    assert farm["total_seconds"] == 0.0

    s.record_run("Game", "farm", True, 2.0)
    assert s.counters()["Game"]["farm"]["runs"] == 1


def test_record_run_debounces_writes(stats_env, monkeypatch):
    s, path = stats_env
    calls = []
    real_write = stats.atomic_write_json

    def counting_write(p, data):
        calls.append(p)
        real_write(p, data)

    monkeypatch.setattr(s, "atomic_write_json", counting_write)

    for _ in range(10):
        s.record_run("Game", "farm", True, 0.1)
    # Only the first event hits the disk; the rest stay within the debounce.
    assert calls == [str(path)]

    s.flush()
    assert len(calls) == 2


def test_reset_clears_one_profile_only(stats_env):
    s, _path = stats_env
    s.record_run("Game", "farm", True, 1.0)
    s.record_run("Other", "quest", True, 1.0)

    s.reset("Game")

    snapshot = s.counters()
    assert "Game" not in snapshot
    assert snapshot["Other"]["quest"]["runs"] == 1


def test_rename_profile_moves_counters(stats_env):
    s, _path = stats_env
    s.record_run("Old", "farm", True, 1.0)
    s.record_run("New", "quest", True, 1.0)

    s.rename_profile("Old", "New")

    snapshot = s.counters()
    assert "Old" not in snapshot
    assert snapshot["New"]["farm"]["runs"] == 1
    assert snapshot["New"]["quest"]["runs"] == 1


def test_rename_macro_moves_counters(stats_env):
    s, _path = stats_env
    s.record_run("Game", "old", True, 1.0)

    s.rename_macro("Game", "old", "new")

    snapshot = s.counters()
    assert "old" not in snapshot["Game"]
    assert snapshot["Game"]["new"]["runs"] == 1


def test_forget_profile_and_macro(stats_env):
    s, _path = stats_env
    s.record_run("Game", "farm", True, 1.0)
    s.record_run("Game", "quest", True, 1.0)

    s.forget_macro("Game", "farm")
    assert list(s.counters()["Game"]) == ["quest"]

    s.forget_profile("Game")
    assert s.counters() == {}


def test_thread_safety_smoke(stats_env):
    s, _path = stats_env
    n_threads, per_thread = 8, 50
    errors = []

    def worker(profile):
        try:
            for i in range(per_thread):
                s.record_run(profile, "farm", (i % 2 == 0), 0.01)
        except Exception as exc:  # pragma: no cover - surfaced via assertion
            errors.append(exc)

    threads = [threading.Thread(target=worker, args=(f"P{i}",)) for i in range(n_threads)]
    for t in threads:
        t.start()
    for t in threads:
        t.join()

    assert errors == []
    snapshot = s.counters()
    for i in range(n_threads):
        entry = snapshot[f"P{i}"]["farm"]
        assert entry["runs"] == per_thread
        assert entry["successes"] == per_thread // 2
        assert entry["failures"] == per_thread // 2
        assert entry["total_seconds"] == pytest.approx(per_thread * 0.01)
