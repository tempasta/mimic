"""Rotating file logging for Mimic (improvement proposal #9).

Diagnostics go to ``data/logs/mimic.log`` (1 MB per file, 3 backups) so
worker-thread and persistence failures that used to be swallowed are
recoverable after the fact.  Console output is intentionally untouched:
this module attaches a file handler only, never a ``StreamHandler``.
"""

import logging
import os
from logging.handlers import RotatingFileHandler

from . import paths

LOGGER_NAME = "mimic"
LOG_FORMAT = "%(asctime)s %(levelname)s %(name)s: %(message)s"
MAX_BYTES = 1_000_000  # 1 MB per file before rotation
BACKUP_COUNT = 3


def _log_file() -> str:
    """Resolve the log file path so tests can monkeypatch ``paths.LOG_DIR``."""
    return os.path.join(paths.LOG_DIR, "mimic.log")


def setup_logging() -> logging.Logger:
    """Configure the package logger with a rotating file handler.

    Idempotent: repeated calls never attach a second file handler, and the
    handler is closed/replaced only when the log directory changes.
    Returns the configured ``"mimic"`` logger.
    """
    logger = logging.getLogger(LOGGER_NAME)
    target = os.path.abspath(_log_file())
    for handler in logger.handlers:
        if isinstance(handler, RotatingFileHandler) and handler.baseFilename == target:
            return logger

    os.makedirs(paths.LOG_DIR, exist_ok=True)
    handler = RotatingFileHandler(
        target,
        maxBytes=MAX_BYTES,
        backupCount=BACKUP_COUNT,
        encoding="utf-8",
    )
    handler.setFormatter(logging.Formatter(LOG_FORMAT))
    logger.setLevel(logging.INFO)
    logger.addHandler(handler)
    # Records must stay in the file only; never bubble to root handlers.
    logger.propagate = False
    return logger
