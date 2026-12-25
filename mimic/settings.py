"""Persistent application settings (window geometry, hotkeys, timers)."""

import json
import logging
from typing import Any, Dict

from .paths import SETTINGS_FILE, atomic_write_json, ensure_dirs

DEFAULTS: Dict[str, Any] = {
    "geometry": "1040x720",
    "pause_hotkey": "f9",
    "autosave_seconds": 20,
    # Global matching / macro defaults
    "grayscale_matching": True,
    "multi_scale_matching": True,
    "capture_interval": 0.12,
    "default_confidence": 0.85,
    "default_input_method": "sendmessage_activate",
    "default_cooldown": 2.0,
    "default_loop_delay": 0.5,
    "confirm_delete": True,
    "max_log_entries": 3000,
    "theme": "Default (Mimic)",
}

logger = logging.getLogger(__name__)


def load_settings() -> Dict[str, Any]:
    data = dict(DEFAULTS)
    try:
        with open(SETTINGS_FILE, "r", encoding="utf-8") as fh:
            stored = json.load(fh)
        if isinstance(stored, dict):
            data.update(stored)
    except Exception:
        logger.warning("Failed to load settings; using defaults", exc_info=True)
    return data


def save_settings(data: Dict[str, Any]) -> None:
    ensure_dirs()
    try:
        atomic_write_json(SETTINGS_FILE, data)
    except OSError as exc:
        logger.warning("Failed to save settings: %s", exc)
