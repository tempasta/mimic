"""Tests for mimic.storage: state round-trips, corruption handling, legacy migration."""

import json
import os

from mimic import storage
from mimic.models import Macro, Profile


def make_profile(name="Game", macro_name="farm"):
    return Profile(name=name, macros=[Macro(name=macro_name)])


def test_save_load_round_trip(data_dirs):
    profiles = [make_profile("Game"), make_profile("Other", "quest")]
    storage.save_state(profiles, "Other")
    assert os.path.exists(storage.PROFILES_FILE)

    loaded, active = storage.load_state()
    assert active == "Other"
    assert [p.name for p in loaded] == ["Game", "Other"]
    assert loaded[0].macros[0].name == "farm"


def test_load_state_creates_default_when_missing(data_dirs):
    profiles, active = storage.load_state()
    assert [p.name for p in profiles] == ["Default"]
    assert active == "Default"
    assert os.path.exists(storage.PROFILES_FILE)


def test_corrupt_state_recovers_from_recovery_file(data_dirs):
    storage.save_recovery([make_profile("Game", "farm")], "Game")
    with open(storage.PROFILES_FILE, "w", encoding="utf-8") as fh:
        fh.write('{"profiles": [ truncated')

    loaded, active = storage.load_state()
    assert active == "Game"
    assert loaded[0].macros[0].name == "farm"
    # The unreadable file is preserved for manual inspection.
    assert os.path.exists(storage.PROFILES_FILE + ".bak")


def test_corrupt_state_without_recovery_falls_back_to_default(data_dirs):
    storage.save_state([make_profile("X")], "X")
    with open(storage.PROFILES_FILE, "w", encoding="utf-8") as fh:
        fh.write("not json at all")

    loaded, active = storage.load_state()
    assert [p.name for p in loaded] == ["Default"]
    assert active == "Default"
    with open(storage.PROFILES_FILE + ".bak", encoding="utf-8") as fh:
        assert fh.read() == "not json at all"


def test_empty_profiles_list_is_treated_as_corrupt(data_dirs):
    storage.save_recovery([make_profile("Game")], "Game")
    with open(storage.PROFILES_FILE, "w", encoding="utf-8") as fh:
        json.dump({"version": 1, "profiles": []}, fh)

    loaded, active = storage.load_state()
    assert active == "Game"


def test_invalid_active_profile_falls_back_to_first(data_dirs):
    storage.save_state([make_profile("A"), make_profile("B")], "does-not-exist")
    _, active = storage.load_state()
    assert active == "A"


def test_recovery_round_trip(data_dirs):
    storage.save_recovery([make_profile("Game", "farm")], "Game")
    recovered = storage.load_recovery()
    assert recovered is not None
    profiles, active = recovered
    assert active == "Game"
    assert profiles[0].macros[0].name == "farm"

    storage.clear_recovery()
    assert storage.load_recovery() is None


def test_legacy_migration(data_dirs, monkeypatch):
    # Old layout: macros.json next to the app plus macro_assets/ images.
    legacy_macros = [
        Macro(
            name="old",
        ).to_dict()
    ]
    legacy_macros[0]["trigger"] = {"mode": "image", "template_path": "macro_assets/old.png"}
    with open(data_dirs / "macros.json", "w", encoding="utf-8") as fh:
        json.dump(legacy_macros, fh)
    assets = data_dirs / "macro_assets"
    assets.mkdir()
    (assets / "old.png").write_bytes(b"png")

    monkeypatch.setattr(storage, "LEGACY_MACROS_FILE", str(data_dirs / "macros.json"))

    profiles, active = storage.load_state()
    assert active == "Limbus Company"
    assert profiles[0].macros[0].name == "old"
    # The image was copied into the profile asset folder.
    copied = data_dirs / "data" / "assets" / "Limbus_Company" / "old.png"
    assert copied.read_bytes() == b"png"


def test_state_file_uses_current_version(data_dirs):
    storage.save_state([make_profile()], "Game")
    with open(storage.PROFILES_FILE, encoding="utf-8") as fh:
        data = json.load(fh)
    assert data["version"] == storage.STATE_VERSION
