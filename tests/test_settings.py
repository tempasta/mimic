"""Tests for mimic.settings."""

from mimic import settings


def test_defaults_when_missing(data_dirs):
    loaded = settings.load_settings()
    for key, value in settings.DEFAULTS.items():
        assert loaded[key] == value


def test_save_load_round_trip(data_dirs):
    data = dict(settings.DEFAULTS)
    data["geometry"] = "800x600"
    data["capture_interval"] = 0.2
    settings.save_settings(data)

    loaded = settings.load_settings()
    assert loaded["geometry"] == "800x600"
    assert loaded["capture_interval"] == 0.2
    assert loaded["pause_hotkey"] == "f9"


def test_stored_values_override_defaults(data_dirs):
    settings.save_settings({"pause_hotkey": "ctrl+f9"})
    loaded = settings.load_settings()
    assert loaded["pause_hotkey"] == "ctrl+f9"
    assert loaded["default_confidence"] == settings.DEFAULTS["default_confidence"]


def test_corrupt_settings_file_falls_back_to_defaults(data_dirs):
    settings.save_settings({"geometry": "800x600"})
    with open(settings.SETTINGS_FILE, "w", encoding="utf-8") as fh:
        fh.write("{ broken")

    loaded = settings.load_settings()
    assert loaded == settings.DEFAULTS
