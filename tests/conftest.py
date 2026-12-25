"""Pytest fixtures shared across the Mimic test suite."""

import os
import sys

import pytest

# Make the repo root importable regardless of where pytest is invoked from.
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))


@pytest.fixture()
def data_dirs(tmp_path, monkeypatch):
    """Redirect every runtime data location into a temp directory.

    Patches the module-level constants in ``mimic.paths`` and the names the
    other modules imported from it, so no test ever touches the real
    ``data/`` folder.
    """
    from mimic import paths

    base = tmp_path / "app"
    base.mkdir()
    monkeypatch.setattr(paths, "BASE_DIR", str(base))
    monkeypatch.setattr(paths, "DATA_DIR", str(base / "data"))
    monkeypatch.setattr(paths, "PROFILES_FILE", str(base / "data" / "profiles.json"))
    monkeypatch.setattr(paths, "SETTINGS_FILE", str(base / "data" / "settings.json"))
    monkeypatch.setattr(paths, "RECOVERY_FILE", str(base / "data" / "recovery.json"))
    monkeypatch.setattr(paths, "ASSETS_DIR", str(base / "data" / "assets"))

    from mimic import settings as settings_mod
    from mimic import storage as storage_mod

    monkeypatch.setattr(storage_mod, "PROFILES_FILE", str(base / "data" / "profiles.json"))
    monkeypatch.setattr(storage_mod, "RECOVERY_FILE", str(base / "data" / "recovery.json"))
    monkeypatch.setattr(settings_mod, "SETTINGS_FILE", str(base / "data" / "settings.json"))
    return base
