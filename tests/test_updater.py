"""Tests for mimic.updater (pure logic only, no network calls)."""

import sys

from mimic import updater
from mimic.version import __version__


def test_is_frozen(monkeypatch):
    monkeypatch.setattr(sys, "frozen", True, raising=False)
    assert updater.is_frozen() is True
    monkeypatch.delattr(sys, "frozen")
    monkeypatch.setattr(updater, "__compiled__", True, raising=False)
    assert updater.is_frozen() is True
    monkeypatch.delattr(updater, "__compiled__")
    assert updater.is_frozen() is False


def test_compare_versions():
    assert updater.compare_versions("1.2.0", "1.2.0") == 0
    assert updater.compare_versions("1.2.0", "1.10.0") == -1
    assert updater.compare_versions("1.10.0", "1.2.0") == 1
    assert updater.compare_versions("1.2", "1.2.0") == 0
    assert updater.compare_versions("v1.2.0", "1.2.0") == 0
    assert updater.compare_versions("0.9.9", "1.0.0") == -1
    assert updater.compare_versions("", "1.0.0") == -1


def test_current_version_label_frozen(monkeypatch):
    monkeypatch.setattr(updater, "is_frozen", lambda: True)
    assert updater.current_version_label() == f"v{__version__}"


def test_current_version_label_source(monkeypatch):
    monkeypatch.setattr(updater, "is_frozen", lambda: False)
    monkeypatch.setattr(updater, "_git_short_sha", lambda: "83368f6")
    assert updater.current_version_label() == f"v{__version__}-83368f6"
    monkeypatch.setattr(updater, "_git_short_sha", lambda: "")
    assert updater.current_version_label() == f"v{__version__}"


def test_source_update_available():
    remote = {"sha": "83368f6abcdef0123456789abcdef0123456789"}
    assert updater.source_update_available(remote, "83368f6") is False
    assert (
        updater.source_update_available(
            {"sha": "deadbeefabcdef0123456789abcdef0123456789"}, "83368f6"
        )
        is True
    )
    assert updater.source_update_available({}, "83368f6") is False
    assert updater.source_update_available(remote, "") is False
    assert updater.source_update_available(None, "83368f6") is False


def test_parse_release_assets():
    release = {
        "tag_name": "v1.3.0",
        "assets": [
            {"name": "docs.zip", "browser_download_url": "https://x/docs.zip"},
            {
                "name": "Mimic-v1.3.0-windows.zip",
                "browser_download_url": "https://x/mimic.zip",
            },
        ],
    }
    assert updater.parse_release_assets(release) == {
        "tag": "v1.3.0",
        "version": "1.3.0",
        "asset_name": "Mimic-v1.3.0-windows.zip",
        "url": "https://x/mimic.zip",
    }
    assert updater.parse_release_assets({"tag_name": "v1.3.0", "assets": []}) is None
    assert (
        updater.parse_release_assets(
            {
                "tag_name": "v1.3.0",
                "assets": [{"name": "mimic.tar.gz", "browser_download_url": "u"}],
            }
        )
        is None
    )
    assert updater.parse_release_assets(None) is None


def test_exe_update_available():
    assert updater.exe_update_available({"tag_name": "v1.3.0"}, "1.2.0") is True
    assert updater.exe_update_available({"tag_name": "v1.2.0"}, "1.2.0") is False
    assert updater.exe_update_available({"tag_name": "v1.1.9"}, "1.2.0") is False
    assert updater.exe_update_available({"tag_name": "v1.10.0"}, "1.2.0") is True
    assert updater.exe_update_available({}, "1.2.0") is False


def test_cleanup_old_exe(tmp_path):
    exe = tmp_path / "Mimic.exe"
    exe.write_bytes(b"")
    old = tmp_path / "Mimic.exe.old"
    old.write_bytes(b"")
    assert updater.cleanup_old_exe(str(exe)) is True
    assert not old.exists()
    assert updater.cleanup_old_exe(str(exe)) is False


def test_run_updater_skips_when_env_set(monkeypatch):
    monkeypatch.setenv("MIMIC_SKIP_UPDATER", "1")

    class _Boom:
        def __init__(self) -> None:
            raise AssertionError("updater window must not be created")

    monkeypatch.setattr(updater, "UpdateWindow", _Boom)
    assert updater.run_updater() is True


def test_updater_window_follows_app_theme_and_icon():
    import inspect

    source = inspect.getsource(updater.UpdateWindow)
    # The window must use the theme saved in App Settings, not a fixed one.
    assert "apply_theme(self" in source
    assert 'load_settings().get("theme"' in source
    # It must carry the app icon.
    assert "make_icon(self)" in source


def test_no_em_dashes_anywhere_in_the_package():
    import pathlib

    package = pathlib.Path(__file__).resolve().parent.parent / "mimic"
    assert package.is_dir()
    offenders = [
        py.name for py in sorted(package.glob("*.py")) if "\u2014" in py.read_text(encoding="utf-8")
    ]
    assert offenders == [], f"em dashes found in: {offenders}"
