"""Self-update bootstrapper shown before the main Mimic window.

Two flows, chosen by how Mimic was launched:

- From source (``main.py``): compares the local git HEAD with the latest
  commit on ``main`` upstream and offers to ``git pull --ff-only``.
- Frozen (Nuitka/PyInstaller exe): compares ``version.py`` with the latest
  GitHub release and offers to download + swap the executable.

Everything runs on a worker thread and talks to the Tk window through a
thread-safe queue.  Every failure (offline, git missing, 404, ...) degrades
to "skip silently": Mimic always starts.
"""

import json
import os
import queue
import re
import shutil
import subprocess
import sys
import tempfile
import threading
import tkinter as tk
import urllib.request
import zipfile
from tkinter import ttk

from mimic.icon import make_icon
from mimic.paths import BASE_DIR
from mimic.settings import load_settings
from mimic.theme import (
    DEFAULT_THEME,
    FONT,
    apply_dark_titlebar,
    apply_theme,
    center_on_parent,
)
from mimic.version import __version__

REPO_API = "https://api.github.com/repos/tempasta/mimic"
TIMEOUT = 5  # seconds; keep the start-up check snappy
_CHUNK = 65536

_SKIP_ENV = "MIMIC_SKIP_UPDATER"


# ---------------------------------------------------------------------------
# Pure helpers (unit-tested; never touch the network or Tk)
# ---------------------------------------------------------------------------


def is_frozen() -> bool:
    """True when running from a bundled binary (Nuitka sets ``__compiled__``)."""
    return bool(getattr(sys, "frozen", False)) or "__compiled__" in globals()


def _version_parts(version: str) -> list:
    """Parse "v1.10.2rc1" into numeric components [1, 10, 2]."""
    parts = []
    for piece in (version or "").strip().lstrip("vV").split("."):
        match = re.match(r"\d+", piece)
        parts.append(int(match.group()) if match else 0)
    return parts or [0]


def compare_versions(a: str, b: str) -> int:
    """Numerically compare two dotted versions; -1 / 0 / 1 like ``sorted``."""
    parts_a = _version_parts(a)
    parts_b = _version_parts(b)
    width = max(len(parts_a), len(parts_b))
    parts_a += [0] * (width - len(parts_a))
    parts_b += [0] * (width - len(parts_b))
    for x, y in zip(parts_a, parts_b):
        if x != y:
            return -1 if x < y else 1
    return 0


def source_update_available(commit: dict, local_sha: str) -> bool:
    """Decision for the source flow: *commit* is the fetched commit JSON.

    Different short SHA than the local HEAD means an update is available.
    Missing data on either side means "cannot verify" -> no update.
    """
    remote = ((commit or {}).get("sha") or "").strip()
    local = (local_sha or "").strip()
    if not remote or not local:
        return False
    return not remote.startswith(local)


def parse_release_assets(release: dict) -> dict | None:
    """Extract the Windows zip asset info from a ``/releases/latest`` JSON.

    Returns ``{"tag", "version", "asset_name", "url"}`` or ``None`` when no
    suitable zip asset exists.
    """
    if not isinstance(release, dict):
        return None
    tag = (release.get("tag_name") or "").strip()
    version = tag[1:] if tag.lower().startswith("v") else tag
    for asset in release.get("assets") or []:
        name = asset.get("name") or ""
        url = asset.get("browser_download_url") or ""
        lowered = name.lower()
        if not lowered.endswith(".zip") or "windows" not in lowered:
            continue
        if not url:
            continue
        return {"tag": tag, "version": version, "asset_name": name, "url": url}
    return None


def exe_update_available(release: dict, current_version: str) -> bool:
    """Decision for the exe flow: latest release tag newer than our version."""
    tag = ((release or {}).get("tag_name") or "").strip()
    if not tag:
        return False
    return compare_versions(tag, current_version) > 0


def cleanup_old_exe(exe_path: str) -> bool:
    """Best-effort removal of ``<exe>.old`` left by a previous binary swap."""
    try:
        os.remove(exe_path + ".old")
        return True
    except OSError:
        return False


# ---------------------------------------------------------------------------
# Local git / version labels
# ---------------------------------------------------------------------------


def _run_git(args: list) -> str | None:
    """Run a read-only git command in the repo; ``None`` on any failure."""
    try:
        result = subprocess.run(
            ["git", *args],
            cwd=BASE_DIR,
            capture_output=True,
            text=True,
            timeout=15,
            creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0),
        )
    except Exception:
        return None
    if result.returncode != 0:
        return None
    return result.stdout.strip()


def _git_short_sha() -> str:
    """Local HEAD short SHA, or "" when git is unavailable / not a repo."""
    return _run_git(["rev-parse", "--short", "HEAD"]) or ""


def current_version_label() -> str:
    """Display version: frozen -> "v1.2.0", source -> "v1.2.0-83368f6"."""
    if is_frozen():
        return f"v{__version__}"
    sha = _git_short_sha()
    if sha:
        return f"v{__version__}-{sha}"
    return f"v{__version__}"


# ---------------------------------------------------------------------------
# Network (worker threads only)
# ---------------------------------------------------------------------------


def _fetch_json(url: str):
    """GET a JSON document; ``None`` on any failure (offline, 404, ...)."""
    try:
        request = urllib.request.Request(
            url,
            headers={
                "User-Agent": "Mimic-Updater",
                "Accept": "application/vnd.github+json",
            },
        )
        with urllib.request.urlopen(request, timeout=TIMEOUT) as response:
            return json.load(response)
    except Exception:
        return None


def fetch_latest_commit():
    return _fetch_json(f"{REPO_API}/commits/main")


def fetch_latest_release():
    return _fetch_json(f"{REPO_API}/releases/latest")


def download_with_progress(url: str, dest_path: str, progress_cb) -> None:
    """Stream *url* to *dest_path*, calling ``progress_cb(done, total)``.

    ``total`` may be 0 when the server sends no Content-Length.
    """
    request = urllib.request.Request(url, headers={"User-Agent": "Mimic-Updater"})
    with urllib.request.urlopen(request, timeout=60) as response:
        total = int(response.headers.get("Content-Length") or 0)
        done = 0
        with open(dest_path, "wb") as fh:
            while True:
                chunk = response.read(_CHUNK)
                if not chunk:
                    break
                fh.write(chunk)
                done += len(chunk)
                progress_cb(done, total)


# ---------------------------------------------------------------------------
# Update actions (worker threads only)
# ---------------------------------------------------------------------------


def perform_source_update() -> tuple:
    """``git pull --ff-only`` in the repo; ``(ok, message)``.

    A fast-forward-only pull never destroys local changes; anything it
    cannot handle (dirty tree, diverged history, no git) is reported back
    as a failure and Mimic simply starts unfetched.
    """
    output = _run_git(["pull", "--ff-only"])
    if output is None:
        return False, "git unavailable, offline or local changes"
    return True, current_version_label()


def perform_exe_update(info: dict, status_cb, progress_cb) -> tuple:
    """Download and swap the frozen executable; ``(ok, message, start_app)``.

    The running exe is renamed to ``<name>.old`` and replaced (a running
    exe may be renamed on Windows); ``.old`` is removed on the next start.
    If even the rename is refused, the update is saved as ``Mimic-New.exe``
    next to the app and the user is told to swap manually.
    """
    exe_path = os.path.abspath(sys.executable)
    exe_dir = os.path.dirname(exe_path)
    tmp_dir = tempfile.mkdtemp(prefix="mimic-update-")
    try:
        zip_path = os.path.join(tmp_dir, info["asset_name"])
        status_cb("Downloading update…")
        download_with_progress(
            info["url"],
            zip_path,
            lambda done, total: progress_cb(done, total),
        )

        status_cb("Extracting update…")
        with zipfile.ZipFile(zip_path) as archive:
            members = [n for n in archive.namelist() if n.lower().endswith(".exe")]
            if not members:
                return False, "no executable found in the update package", True
            member = max(members, key=lambda n: archive.getinfo(n).file_size)
            archive.extract(member, tmp_dir)
            new_exe = os.path.join(tmp_dir, "Mimic-New.exe")
            shutil.move(os.path.join(tmp_dir, member), new_exe)

        status_cb("Installing update…")
        try:
            os.replace(exe_path, exe_path + ".old")
        except OSError:
            fallback = os.path.join(exe_dir, "Mimic-New.exe")
            try:
                shutil.move(new_exe, fallback)
            except OSError:
                return False, "could not write the update file", True
            name = os.path.basename(exe_path)
            return True, f"Saved as Mimic-New.exe. Replace {name} with it and restart.", False
        try:
            shutil.move(new_exe, exe_path)
        except OSError:
            try:
                os.replace(exe_path + ".old", exe_path)
            except OSError:
                pass
            return False, "could not install the update", True
        return True, "Update downloaded. Restart Mimic.", False
    except Exception as exc:
        return False, str(exc) or "download failed", True
    finally:
        shutil.rmtree(tmp_dir, ignore_errors=True)


# ---------------------------------------------------------------------------
# Themed bootstrap window
# ---------------------------------------------------------------------------


class UpdateWindow(tk.Tk):
    """Small always-available update prompt shown before MacroApp."""

    WIDTH = 420
    HEIGHT = 160

    def __init__(self) -> None:
        super().__init__()
        self.title("Mimic Update")
        self.resizable(False, False)
        self.should_launch = True
        self._closed = False
        self._pending = None
        self._queue: queue.Queue = queue.Queue()

        # Follow the theme the user picked in App Settings, same as the app.
        palette = apply_theme(self, load_settings().get("theme", DEFAULT_THEME))
        apply_dark_titlebar(self)
        style = ttk.Style(self)
        style.configure(
            "Updater.Horizontal.TProgressbar",
            troughcolor=palette["input_bg"],
            background=palette["accent"],
            bordercolor=palette["border"],
            lightcolor=palette["accent"],
            darkcolor=palette["accent"],
            thickness=10,
        )
        style.configure(
            "Accent.TButton",
            background=palette["accent"],
            foreground=palette["white"],
        )
        style.map(
            "Accent.TButton",
            background=[
                ("pressed", palette["accent_pressed"]),
                ("active", palette["accent_hover"]),
            ],
            foreground=[("pressed", palette["white"]), ("active", palette["white"])],
        )

        outer = ttk.Frame(self, padding=16)
        outer.pack(fill="both", expand=True)

        # App icon on the taskbar and window, matching the main window.
        self._icon = make_icon(self)
        if self._icon:
            try:
                self.iconphoto(True, self._icon)
            except Exception:
                pass

        self._status = tk.Label(
            outer,
            text="Checking for updates…",
            font=(FONT, 10, "bold"),
            bg=palette["bg"],
            fg=palette["text"],
            anchor="w",
        )
        self._status.pack(fill="x")

        self._bar = ttk.Progressbar(
            outer, mode="indeterminate", style="Updater.Horizontal.TProgressbar"
        )
        self._bar.pack(fill="x", pady=(8, 8))
        self._bar.start(12)

        self._version = tk.Label(
            outer,
            text=f"Current version: {current_version_label()}",
            font=(FONT, 9),
            bg=palette["bg"],
            fg=palette["muted"],
            anchor="w",
        )
        self._version.pack(fill="x")

        self._buttons = ttk.Frame(outer)
        skip = ttk.Button(self._buttons, text="Skip", command=self._on_close)
        update = ttk.Button(
            self._buttons, text="Update", style="Accent.TButton", command=self._on_update
        )
        update.pack(side="right", padx=(8, 0))
        skip.pack(side="right")

        center_on_parent(self, self.WIDTH, self.HEIGHT)
        self.protocol("WM_DELETE_WINDOW", self._on_close)
        self.after(50, self._poll_queue)
        threading.Thread(target=self._check, daemon=True).start()

    # -- main thread --------------------------------------------------

    def run(self) -> None:
        self.mainloop()

    def _poll_queue(self) -> None:
        while True:
            try:
                self._handle(self._queue.get_nowait())
            except queue.Empty:
                break
        if not self._closed:
            self.after(50, self._poll_queue)

    def _handle(self, msg) -> None:
        kind = msg[0]
        if kind == "status":
            self._status.config(text=msg[1])
        elif kind == "version":
            self._version.config(text=msg[1])
        elif kind == "progress":
            self._set_progress(msg[1])
        elif kind == "buttons":
            if msg[1]:
                self._set_progress(0)
                self._buttons.pack(fill="x", pady=(10, 0))
            else:
                self._buttons.pack_forget()
        elif kind == "pending":
            self._pending = msg[1]
        elif kind == "should_launch":
            self.should_launch = msg[1]
        elif kind == "close":
            self.after(msg[1], self._on_close)

    def _set_progress(self, value) -> None:
        if value is None:
            self._bar.stop()
            self._bar.config(mode="indeterminate")
            self._bar.start(12)
        else:
            self._bar.stop()
            self._bar.config(mode="determinate", maximum=100, value=value)

    def _on_close(self) -> None:
        if self._closed:
            return
        self._closed = True
        try:
            self.destroy()
        except Exception:
            pass

    def _on_update(self) -> None:
        self._buttons.pack_forget()
        self._set_progress(0)
        threading.Thread(target=self._do_update, daemon=True).start()

    # -- worker threads (Tk touched only via the queue) ----------------

    def _push(self, msg) -> None:
        self._queue.put(msg)

    def _check(self) -> None:
        try:
            if is_frozen():
                self._check_exe()
            else:
                self._check_source()
        except Exception:
            self._fail("Update check failed. Starting Mimic.")

    def _check_source(self) -> None:
        local_sha = _git_short_sha()
        if not local_sha:
            self._fail("Git unavailable. Skipping update check.")
            return
        commit = fetch_latest_commit()
        if not commit:
            self._fail("Couldn't check for updates. Starting Mimic.")
            return
        if not source_update_available(commit, local_sha):
            self._uptodate()
            return
        remote_sha = commit["sha"][: len(local_sha)]
        self._push(("status", f"Update available: v{__version__}-{remote_sha}"))
        self._push(
            (
                "version",
                f"Current version: v{__version__}-{local_sha}   Latest: v{__version__}-{remote_sha}",
            )
        )
        self._push(("pending", ("source", remote_sha)))
        self._push(("buttons", True))

    def _check_exe(self) -> None:
        release = fetch_latest_release()
        if not release:
            self._fail("Couldn't check for updates. Starting Mimic.")
            return
        if not exe_update_available(release, __version__):
            self._uptodate()
            return
        info = parse_release_assets(release)
        if not info:
            self._fail("No downloadable release found. Starting Mimic.")
            return
        self._push(("status", f"Update available: v{info['version']}"))
        self._push(
            (
                "version",
                f"Current version: v{__version__}   Latest: v{info['version']}",
            )
        )
        self._push(("pending", ("exe", info)))
        self._push(("buttons", True))

    def _uptodate(self) -> None:
        self._push(("status", "Already up to date."))
        self._push(("close", 800))

    def _fail(self, message: str) -> None:
        self._push(("status", message))
        self._push(("close", 1500))

    def _do_update(self) -> None:
        pending = self._pending
        if pending is None:
            return
        kind, payload = pending
        if kind == "source":
            self._update_source()
        else:
            self._update_exe(payload)

    def _update_source(self) -> None:
        self._push(("status", "Updating…"))
        ok, message = perform_source_update()
        if ok:
            label = current_version_label()
            self._push(("status", f"Updated to {label}."))
            self._push(("version", f"Current version: {label}"))
            self._push(("close", 1200))
        else:
            self._push(("status", f"Update failed: {message}. Starting Mimic."))
            self._push(("close", 2000))

    def _update_exe(self, info: dict) -> None:
        def status_cb(text: str) -> None:
            self._push(("status", text))

        def progress_cb(done: int, total: int) -> None:
            if total:
                self._push(("status", f"Downloading update… {done * 100 // total}%"))
            self._push(("progress", int(done * 100 / total) if total else None))

        ok, message, start_app = perform_exe_update(info, status_cb, progress_cb)
        self._push(("should_launch", start_app))
        self._push(("status", message if ok else f"Update failed: {message}. Starting Mimic."))
        self._push(("close", 3000 if ok else 2000))


# ---------------------------------------------------------------------------
# Entry point
# ---------------------------------------------------------------------------


def run_updater() -> bool:
    """Run the pre-launch update window.

    Returns ``True`` when Mimic should continue starting normally (this
    includes every failure path and skipping), and ``False`` when a frozen
    binary was replaced and the user should restart Mimic instead.

    Set ``MIMIC_SKIP_UPDATER=1`` to bypass the check entirely (tests/CI).
    """
    if os.environ.get(_SKIP_ENV) == "1":
        return True
    try:
        if is_frozen():
            cleanup_old_exe(os.path.abspath(sys.executable))
    except Exception:
        pass
    try:
        window = UpdateWindow()
        window.run()
        return window.should_launch
    except Exception:
        return True
