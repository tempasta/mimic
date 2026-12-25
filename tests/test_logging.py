"""Tests for mimic.logs: rotating file logging facility (proposal #9)."""

import logging
import os

import pytest

from mimic import logs, paths


class _ListHandler(logging.Handler):
    """Collect records so tests can assert on them without reading files."""

    def __init__(self):
        super().__init__()
        self.records = []

    def emit(self, record):
        self.records.append(record)


@pytest.fixture()
def log_env(tmp_path, monkeypatch):
    """Redirect LOG_DIR into a temp dir and keep the package logger isolated."""
    log_dir = tmp_path / "logs"
    monkeypatch.setattr(paths, "LOG_DIR", str(log_dir))
    logger = logging.getLogger(logs.LOGGER_NAME)
    for handler in list(logger.handlers):
        logger.removeHandler(handler)
    yield log_dir
    for handler in list(logger.handlers):
        try:
            handler.close()
        except Exception:
            pass
        logger.removeHandler(handler)


def test_setup_logging_creates_log_file(log_env):
    logs.setup_logging()
    assert os.path.exists(str(log_env / "mimic.log"))


def test_log_record_lands_in_file(log_env):
    logs.setup_logging()
    logging.getLogger("mimic.testchild").info("hello from the file test")
    content = (log_env / "mimic.log").read_text(encoding="utf-8")
    assert "hello from the file test" in content


def test_log_format(log_env):
    logs.setup_logging()
    logging.getLogger("mimic.formatcheck").warning("boom")
    line = (log_env / "mimic.log").read_text(encoding="utf-8").strip().splitlines()[-1]
    assert "WARNING" in line
    assert "mimic.formatcheck" in line
    assert "boom" in line


def test_setup_logging_is_idempotent(log_env):
    from logging.handlers import RotatingFileHandler

    logger = logs.setup_logging()
    logger.info("first")
    logs.setup_logging()
    logger.info("second")
    # setup_logging() must not duplicate *its* handler (pytest's log-capture
    # plugin may add unrelated handlers to the same logger).
    file_handlers = [h for h in logger.handlers if isinstance(h, RotatingFileHandler)]
    assert len(file_handlers) == 1
    content = (log_env / "mimic.log").read_text(encoding="utf-8")
    assert content.count("first") == 1
    assert content.count("second") == 1


def test_info_level_filters_debug_records(log_env):
    logs.setup_logging()
    logging.getLogger("mimic.tooquiet").debug("should not appear")
    content = (log_env / "mimic.log").read_text(encoding="utf-8")
    assert "should not appear" not in content


def test_records_stay_off_the_console(log_env):
    # The package logger must not propagate to root (no StreamHandler output).
    logs.setup_logging()
    console = _ListHandler()
    root = logging.getLogger()
    root.addHandler(console)
    try:
        logging.getLogger("mimic.consolecheck").warning("file only")
    finally:
        root.removeHandler(console)
    assert console.records == []


def test_storage_failure_is_logged(data_dirs, monkeypatch):
    from mimic import storage as storage_mod
    from mimic.models import Profile

    handler = _ListHandler()
    storage_mod.logger.addHandler(handler)
    try:
        # A *file* where a directory is expected: os.makedirs raises
        # FileExistsError (an OSError), simulating an unwritable snapshot.
        blocker = data_dirs / "blocker"
        blocker.write_text("")
        monkeypatch.setattr(storage_mod, "RECOVERY_FILE", str(blocker / "recovery.json"))
        storage_mod.save_recovery([Profile(name="P")], "P")
    finally:
        storage_mod.logger.removeHandler(handler)
    assert any("recovery snapshot" in r.getMessage() for r in handler.records)


def test_settings_load_failure_is_logged(data_dirs):
    from mimic import settings as settings_mod

    handler = _ListHandler()
    settings_mod.logger.addHandler(handler)
    try:
        settings_mod.ensure_dirs()
        with open(settings_mod.SETTINGS_FILE, "w", encoding="utf-8") as fh:
            fh.write("{ broken")
        loaded = settings_mod.load_settings()
    finally:
        settings_mod.logger.removeHandler(handler)
    assert loaded == settings_mod.DEFAULTS
    assert any("settings" in r.getMessage() for r in handler.records)
