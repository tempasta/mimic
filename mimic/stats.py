"""Per-macro run statistics, persisted to ``data/stats.json``.

Statistics live outside the profile schema on purpose: ``profiles.json`` and
the ``MIMIC1:`` export format never contain counters, so this file can be
deleted at any time without affecting macros.

All counters are guarded by a module lock and are safe to update from the
daemon worker threads. Disk writes are debounced
(:data:`SAVE_DEBOUNCE_SECONDS`) plus explicit :func:`flush` calls, never one
write per recorded event.

File layout: ``{profile: {macro: entry}}`` where each entry is::

    {"runs": int, "successes": int, "failures": int,
     "total_seconds": float, "last_run": float}
"""

import json
import logging
import os
import threading
import time
from typing import Any, Dict, Optional

from .paths import DATA_DIR, atomic_write_json

logger = logging.getLogger(__name__)

STATS_FILE = os.path.join(DATA_DIR, "stats.json")

#: Minimum seconds between disk writes triggered by :func:`record_run`.
SAVE_DEBOUNCE_SECONDS = 5.0

_INT_KEYS = ("runs", "successes", "failures")

_lock = threading.Lock()
_data: Dict[str, Dict[str, Dict[str, Any]]] = {}
_loaded = False
_dirty = False
_last_save = 0.0


def _new_entry() -> Dict[str, Any]:
    return {
        "runs": 0,
        "successes": 0,
        "failures": 0,
        "total_seconds": 0.0,
        "last_run": 0.0,
    }


def _load_locked() -> None:
    """Load the stats file once on first use.

    A missing file is fine; a corrupt one is reported and ignored so a broken
    stats file can never keep the app from starting.
    """
    global _loaded, _data
    if _loaded:
        return
    _loaded = True
    if not os.path.exists(STATS_FILE):
        return
    try:
        with open(STATS_FILE, "r", encoding="utf-8") as fh:
            raw = json.load(fh)
        if not isinstance(raw, dict):
            raise ValueError("stats file is not an object")
        _data = raw
    except Exception as exc:
        logger.warning("Ignoring unreadable stats file %s: %s", STATS_FILE, exc)
        _data = {}


def _entry_locked(profile: str, macro_name: str) -> Dict[str, Any]:
    """Return the normalized counter dict for one macro, creating it."""
    macros = _data.setdefault(profile, {})
    if not isinstance(macros, dict):
        macros = _data[profile] = {}
    entry = macros.setdefault(macro_name, _new_entry())
    if not isinstance(entry, dict):
        entry = macros[macro_name] = _new_entry()
    for key in _INT_KEYS:
        if not isinstance(entry.get(key), int):
            entry[key] = 0
    if not isinstance(entry.get("total_seconds"), (int, float)):
        entry["total_seconds"] = 0.0
    else:
        entry["total_seconds"] = float(entry["total_seconds"])
    if not isinstance(entry.get("last_run"), (int, float)):
        entry["last_run"] = 0.0
    else:
        entry["last_run"] = float(entry["last_run"])
    return entry


def _save_locked() -> None:
    global _dirty, _last_save
    try:
        atomic_write_json(STATS_FILE, _data)
        _dirty = False
        _last_save = time.time()
    except OSError as exc:
        logger.warning("Failed to write stats file: %s", exc)


def _maybe_save_locked(now: float) -> None:
    global _dirty, _last_save
    if not _dirty or now - _last_save < SAVE_DEBOUNCE_SECONDS:
        return
    _save_locked()


def record_run(profile: str, macro_name: str, ok: bool, seconds: float) -> None:
    """Record one completed action cycle for ``profile/macro_name``.

    ``ok`` marks whether the action cycle finished without an exception and
    ``seconds`` is its wall-clock duration. Safe to call from worker threads.
    """
    global _dirty
    profile = (profile or "").strip() or "Default"
    macro_name = (macro_name or "").strip() or "Unknown"
    now = time.time()
    with _lock:
        _load_locked()
        entry = _entry_locked(profile, macro_name)
        entry["runs"] += 1
        if ok:
            entry["successes"] += 1
        else:
            entry["failures"] += 1
        try:
            entry["total_seconds"] += max(0.0, float(seconds))
        except (TypeError, ValueError):
            pass
        entry["last_run"] = now
        _dirty = True
        _maybe_save_locked(now)


def counters() -> Dict[str, Dict[str, Dict[str, Any]]]:
    """Return a snapshot of all statistics, keyed by profile then macro."""
    with _lock:
        _load_locked()
        snapshot: Dict[str, Dict[str, Dict[str, Any]]] = {}
        for profile, macros in list(_data.items()):
            if not isinstance(macros, dict):
                continue
            for macro_name in list(macros.keys()):
                entry = _entry_locked(profile, macro_name)
                snapshot.setdefault(profile, {})[macro_name] = dict(entry)
        return snapshot


def flush() -> None:
    """Write pending statistics to disk immediately (used at app close)."""
    with _lock:
        _load_locked()
        if _dirty:
            _save_locked()


def reset(profile: Optional[str] = None) -> None:
    """Clear statistics for one profile, or everything when profile is None."""
    with _lock:
        _load_locked()
        if profile is None:
            _data.clear()
        else:
            _data.pop((profile or "").strip(), None)
        _save_locked()


def rename_profile(old: str, new: str) -> None:
    """Move a profile's counters when the profile is renamed."""
    old, new = (old or "").strip(), (new or "").strip()
    if not old or not new or old == new:
        return
    with _lock:
        _load_locked()
        if old not in _data:
            return
        if new in _data:
            # Merge into whatever already exists under the new name.
            merged = _data[new]
            for macro_name, entry in _data[old].items():
                if macro_name not in merged:
                    merged[macro_name] = entry
            _data.pop(old)
        else:
            _data[new] = _data.pop(old)
        _save_locked()


def rename_macro(profile: str, old: str, new: str) -> None:
    """Move one macro's counters when the macro is renamed."""
    profile, old, new = (profile or "").strip(), (old or "").strip(), (new or "").strip()
    if not profile or not old or not new or old == new:
        return
    with _lock:
        _load_locked()
        macros = _data.get(profile)
        if not isinstance(macros, dict) or old not in macros:
            return
        if new in macros:
            merged = macros[new]
            entry = macros.pop(old)
            if isinstance(merged, dict) and isinstance(entry, dict):
                for key in _INT_KEYS:
                    merged[key] = int(merged.get(key, 0) or 0) + int(entry.get(key, 0) or 0)
                merged["total_seconds"] = float(merged.get("total_seconds", 0.0) or 0.0) + float(
                    entry.get("total_seconds", 0.0) or 0.0
                )
                merged["last_run"] = max(
                    float(merged.get("last_run", 0.0) or 0.0),
                    float(entry.get("last_run", 0.0) or 0.0),
                )
        else:
            macros[new] = macros.pop(old)
        _save_locked()


def forget_profile(profile: str) -> None:
    """Drop all counters for a deleted profile."""
    profile = (profile or "").strip()
    if not profile:
        return
    with _lock:
        _load_locked()
        if profile in _data:
            del _data[profile]
            _save_locked()


def forget_macro(profile: str, macro_name: str) -> None:
    """Drop the counters of a deleted macro."""
    profile, macro_name = (profile or "").strip(), (macro_name or "").strip()
    if not profile or not macro_name:
        return
    with _lock:
        _load_locked()
        macros = _data.get(profile)
        if isinstance(macros, dict) and macro_name in macros:
            del macros[macro_name]
            _save_locked()


def _reset_for_tests() -> None:
    """Clear in-memory state so tests can rerun against a fresh file."""
    global _loaded, _dirty, _last_save, _data
    with _lock:
        _loaded = False
        _dirty = False
        _last_save = 0.0
        _data = {}
