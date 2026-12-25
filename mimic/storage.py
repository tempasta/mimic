"""Loading and saving profile state to ``data/profiles.json``."""

import json
import logging
import os
import shutil
from typing import List, Optional, Tuple

from .models import Macro, Profile
from .paths import (
    LEGACY_MACROS_FILE,
    PROFILES_FILE,
    RECOVERY_FILE,
    abs_path,
    atomic_write_json,
    ensure_dirs,
    profile_asset_dir,
    rel_path,
    sanitize_filename,
)

STATE_VERSION = 1

logger = logging.getLogger(__name__)


def state_to_dict(profiles: List[Profile], active: str) -> dict:
    return {
        "version": STATE_VERSION,
        "active_profile": active,
        "profiles": [p.to_dict() for p in profiles],
    }


def _write_state(profiles: List[Profile], active: str) -> None:
    atomic_write_json(PROFILES_FILE, state_to_dict(profiles, active))


def save_state(profiles: List[Profile], active: str) -> None:
    _write_state(profiles, active)


def _migrate_legacy(profile_name: str = "Limbus Company") -> Optional[Profile]:
    """Convert the old single ``macros.json`` file into a profile."""
    if not os.path.exists(LEGACY_MACROS_FILE):
        return None

    with open(LEGACY_MACROS_FILE, "r", encoding="utf-8") as fh:
        raw = json.load(fh)
    macros = [Macro.from_dict(item) for item in raw]

    dest = profile_asset_dir(profile_name)
    os.makedirs(dest, exist_ok=True)
    for macro in macros:
        src = abs_path(macro.trigger.template_path)
        if src and os.path.exists(src):
            target = os.path.join(dest, sanitize_filename(os.path.basename(src)))
            if not os.path.exists(target) or os.path.getsize(target) != os.path.getsize(src):
                try:
                    shutil.copy2(src, target)
                except OSError:
                    continue
            macro.trigger.template_path = rel_path(target)

    return Profile(name=profile_name, macros=macros)


def save_recovery(profiles: List[Profile], active: str) -> None:
    """Write an autosave snapshot used for crash recovery."""
    ensure_dirs()
    try:
        atomic_write_json(RECOVERY_FILE, state_to_dict(profiles, active))
    except OSError as exc:
        logger.warning("Failed to write recovery snapshot: %s", exc)


def load_recovery() -> Optional[Tuple[List[Profile], str]]:
    if not os.path.exists(RECOVERY_FILE):
        return None
    try:
        with open(RECOVERY_FILE, "r", encoding="utf-8") as fh:
            data = json.load(fh)
        profiles = [Profile.from_dict(p) for p in data.get("profiles", [])]
        if not profiles:
            return None
        active = data.get("active_profile") or profiles[0].name
        if not any(p.name == active for p in profiles):
            active = profiles[0].name
        return profiles, active
    except Exception:
        logger.warning("Failed to load recovery snapshot", exc_info=True)
        return None


def clear_recovery() -> None:
    try:
        os.remove(RECOVERY_FILE)
    except OSError:
        pass


def _backup_corrupt_state() -> None:
    """Keep the unreadable profiles file around for manual inspection."""
    try:
        if os.path.exists(PROFILES_FILE):
            shutil.copy2(PROFILES_FILE, PROFILES_FILE + ".bak")
    except OSError as exc:
        logger.warning("Failed to back up corrupt state file: %s", exc)


def load_state() -> Tuple[List[Profile], str]:
    ensure_dirs()

    if not os.path.exists(PROFILES_FILE):
        migrated = _migrate_legacy()
        profiles = [migrated] if migrated else [Profile(name="Default")]
        active = profiles[0].name
        save_state(profiles, active)
        return profiles, active

    try:
        with open(PROFILES_FILE, "r", encoding="utf-8") as fh:
            data = json.load(fh)
        profiles = [Profile.from_dict(p) for p in data.get("profiles", [])]
        if not profiles:
            raise ValueError("state file contains no profiles")
        active = data.get("active_profile") or profiles[0].name
        if not any(p.name == active for p in profiles):
            active = profiles[0].name
        return profiles, active
    except Exception:
        logger.warning("Failed to load profiles state", exc_info=True)
        # Never silently wipe user data: keep the corrupt file, and try the
        # crash-recovery snapshot before starting from an empty state.
        _backup_corrupt_state()
        recovered = load_recovery()
        if recovered is not None:
            profiles, active = recovered
            save_state(profiles, active)
            return profiles, active
        return [Profile(name="Default")], "Default"
