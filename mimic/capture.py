"""Screen capture and image matching helpers.

Includes DPI awareness, a shared capture cache/thread (P2), grayscale plus
coarse-to-fine template matching (P3), an OpenCV thread cap (P9), scan-target
classification (window vs monitor targets), Mimic self-window exclusion and
multi-monitor enumeration.
"""

import ctypes
import os
import re
import threading
import time
from typing import Callable, Dict, Iterable, List, Optional, Tuple

import cv2
import numpy as np
import pygetwindow as gw
from PIL import ImageGrab

try:
    import win32api
    import win32con  # noqa: F401  (availability probe, kept with the group)
    import win32gui
    import win32process
    import win32ui

    HAS_WIN32 = True
except ImportError:
    HAS_WIN32 = False

# P9: keep OpenCV from spawning a thread per core for every match.
try:
    cv2.setNumThreads(2)
except Exception:
    pass


# ---------------------------------------------------------------------------
# Scan-target classification and helpers
# ---------------------------------------------------------------------------
# trigger.target_window stores one of:
#   "Full Monitor"     - the whole virtual screen (all monitors), legacy default
#   "Default Monitor"  - the primary monitor
#   "Monitor N"        - the Nth non-primary monitor (2, 3, ... in a stable order)
#   anything else      - a window title, or "proc:<process.exe>" for a
#                        process-based target
FULL_MONITOR_TARGET = "Full Monitor"
DEFAULT_MONITOR_TARGET = "Default Monitor"

_MONITOR_RE = re.compile(r"^Monitor (\d+)$")

# GetSystemMetrics indexes for the virtual screen bounding box.
_SM_XVIRTUALSCREEN = 76
_SM_YVIRTUALSCREEN = 77
_SM_CXVIRTUALSCREEN = 78
_SM_CYVIRTUALSCREEN = 79


def is_monitor_target(target: str) -> bool:
    """True when *target* names a monitor (Full Monitor / Default Monitor / Monitor N)."""
    name = (target or "").strip()
    return name in (FULL_MONITOR_TARGET, DEFAULT_MONITOR_TARGET) or bool(_MONITOR_RE.match(name))


def is_window_target(target: str) -> bool:
    """True when *target* names a real window (anything that is not a monitor)."""
    name = (target or "").strip()
    return bool(name) and not is_monitor_target(name)


# ---------------------------------------------------------------------------
# Self-window exclusion (Mimic must never scan or list its own windows)
# ---------------------------------------------------------------------------
def filter_own_windows(hwnds: Iterable[int], pid_of: Callable[[int], Optional[int]]) -> List[int]:
    """Return *hwnds* excluding any window whose owning pid matches our own.

    *pid_of* maps an hwnd to its owning process id (or None when unknown);
    keeping it as a parameter makes the filter unit-testable with fake tables.
    """
    mine = os.getpid()
    return [h for h in hwnds if (pid := pid_of(h)) is not None and pid != mine]


def is_own_window(hwnd: int) -> bool:
    """True when *hwnd* belongs to this Mimic process (main window, overlays, dialogs)."""
    if not HAS_WIN32 or not hwnd:
        return False
    try:
        _tid, pid = win32process.GetWindowThreadProcessId(hwnd)
    except Exception:
        return False
    return filter_own_windows([hwnd], lambda _h: pid) == []


# ---------------------------------------------------------------------------
# Monitor enumeration (multi-monitor scan targets)
# ---------------------------------------------------------------------------
def _monitor_rects() -> List[Tuple[int, int, int, int, bool]]:
    """Enumerate attached monitors as ``(left, top, width, height, is_primary)``.

    Falls back to the primary monitor alone when enumeration fails.
    """
    rects: List[Tuple[int, int, int, int, bool]] = []
    if HAS_WIN32:
        try:
            win32gui.EnumDisplayMonitors(None, None, _monitor_enum_cb, rects)
        except Exception:
            pass
    if not rects and os.name == "nt":
        try:
            w = ctypes.windll.user32.GetSystemMetrics(0)
            h = ctypes.windll.user32.GetSystemMetrics(1)
        except Exception:
            w = h = 0
        if w > 0 and h > 0:
            rects.append((0, 0, w, h, True))
    return rects


def _monitor_enum_cb(hmon, _hdc, rect, rects_out):
    """EnumDisplayMonitors callback: collect (l, t, w, h, is_primary) tuples."""
    try:
        info = win32gui.GetMonitorInfo(hmon)
        left, top, right, bot = info["Monitor"]
        primary = bool(info.get("Flags", 0) & 1)
    except Exception:
        left, top, right, bot = rect
        primary = False
    rects_out.append((int(left), int(top), int(right - left), int(bot - top), primary))
    return True


def monitor_names_from_rects(rects: List[Tuple[int, int, int, int, bool]]) -> List[str]:
    """Map monitor rects to stable scan-target names (pure; unit-testable).

    The primary monitor becomes ``Default Monitor``; remaining monitors are
    ordered by position and named ``Monitor 2``, ``Monitor 3``, ... so names
    stay stable across restarts on the same setup.
    """
    if not rects:
        return []
    primary = [r for r in rects if r[4]]
    others = sorted((r for r in rects if not r[4]), key=lambda r: (r[0], r[1]))
    if not primary:
        # Degenerate case (no MONITORINFOF_PRIMARY flag): first by position
        # acts as the default monitor.
        primary, others = [others[0]], others[1:]
    return [DEFAULT_MONITOR_TARGET] + [f"Monitor {i + 2}" for i in range(len(others))]


def monitor_stable_names() -> List[str]:
    """Stable scan-target names for currently attached monitors."""
    return monitor_names_from_rects(_monitor_rects())


def monitor_rect(name: str) -> Optional[Tuple[int, int, int, int]]:
    """Return ``(left, top, width, height)`` for a stable monitor target name.

    ``Full Monitor`` is handled by the legacy whole-virtual-screen capture
    path, not here.  Returns None for unknown names or missing monitors.
    """
    target = (name or "").strip()
    if not target or target == FULL_MONITOR_TARGET:
        return None
    rects = _monitor_rects()
    primary = [r for r in rects if r[4]]
    others = sorted((r for r in rects if not r[4]), key=lambda r: (r[0], r[1]))
    if not primary and others:
        primary = [others[0]]
        others = others[1:]

    def _rect(r: Tuple[int, int, int, int, bool]) -> Tuple[int, int, int, int]:
        return (r[0], r[1], r[2], r[3])

    if target == DEFAULT_MONITOR_TARGET or target == "Monitor 1":
        return _rect(primary[0]) if primary else None
    match = _MONITOR_RE.match(target)
    if match:
        index = int(match.group(1)) - 2  # "Monitor 2" -> first non-primary
        if 0 <= index < len(others):
            return _rect(others[index])
    return None


def monitor_label_for_rect(stable: str, rect: Optional[Tuple[int, int, int, int]]) -> str:
    """User-visible dropdown label for a monitor target: ``Monitor N (WxH)``."""
    if rect and rect[2] > 0 and rect[3] > 0:
        return f"{stable} ({rect[2]}x{rect[3]})"
    return stable


def monitor_display_label(stable: str) -> str:
    """Display label for *stable* using the monitor's live size."""
    return monitor_label_for_rect(stable, monitor_rect(stable))


def monitor_stable_from_display(display: str) -> str:
    """Parse a dropdown label back to its stable name (pure).

    ``"Monitor 2 (1920x1080)"`` -> ``"Monitor 2"``; anything that is not a
    monitor label (window titles, ``Full Monitor``) is returned unchanged.
    """
    text = (display or "").strip()
    match = re.match(r"^((?:Default Monitor)|(?:Monitor \d+))\s*\(", text)
    return match.group(1) if match else text


def monitor_display_from_stable(stable: str) -> Optional[str]:
    """Display label for a stored monitor target, or None for non-monitor names."""
    if is_monitor_target(stable) and stable != FULL_MONITOR_TARGET:
        return monitor_display_label(stable)
    return None


def set_dpi_awareness() -> None:
    """P5: make Tk and screen coordinates agree on high-DPI displays."""
    if os.name != "nt":
        return
    try:
        ctypes.windll.shcore.SetProcessDpiAwareness(2)
    except Exception:
        try:
            ctypes.windll.user32.SetProcessDPIAware()
        except Exception:
            pass


_TEMPLATE_CACHE: Dict[str, Tuple[float, np.ndarray]] = {}
_TEMPLATE_LOCK = threading.Lock()

# Global matching options (updated from the app's Settings dialog).
MATCH_OPTIONS: Dict[str, bool] = {"grayscale": True}

# P12: multi-scale template matching.  Off by default; the app enables it at
# startup via ``set_multi_scale`` (settings key ``multi_scale_matching``).
_MULTI_SCALE = False
# Extra scales retried when the native-size template misses.  Bounded to two
# extra passes so the worst case stays affordable at the ~0.12 s capture
# interval; the native scale is always tried first and short-circuits.
_MULTI_SCALE_FACTORS: Tuple[float, ...] = (0.9, 1.1)


def set_multi_scale(enabled: bool) -> None:
    """Enable/disable multi-scale template matching (read at match time)."""
    global _MULTI_SCALE
    _MULTI_SCALE = bool(enabled)


def get_multi_scale() -> bool:
    """Return whether multi-scale template matching is currently enabled."""
    return _MULTI_SCALE


def set_match_options(grayscale: bool = True) -> None:
    MATCH_OPTIONS["grayscale"] = bool(grayscale)
    with _TEMPLATE_LOCK:
        _TEMPLATE_CACHE.clear()


def scale_factors(
    saved_size: Optional[Tuple[int, int]], current_size: Optional[Tuple[int, int]]
) -> Tuple[float, float]:
    """Return x/y scale factors between the authored and current window size."""
    if not saved_size or not current_size:
        return 1.0, 1.0
    try:
        sw, sh = int(saved_size[0]), int(saved_size[1])
        cw, ch = int(current_size[0]), int(current_size[1])
    except (TypeError, ValueError, IndexError):
        return 1.0, 1.0
    if sw <= 0 or sh <= 0 or cw <= 0 or ch <= 0:
        return 1.0, 1.0
    return cw / sw, ch / sh


def aspect_ratio_matches(
    saved_size: Optional[Tuple[int, int]],
    current_size: Optional[Tuple[int, int]],
    tolerance: float = 0.01,
) -> bool:
    """True when two sizes share an aspect ratio (e.g. 1920x1080 vs 1280x720)."""
    if not saved_size or not current_size:
        return True
    try:
        sw, sh = float(saved_size[0]), float(saved_size[1])
        cw, ch = float(current_size[0]), float(current_size[1])
    except (TypeError, ValueError, IndexError):
        return True
    if sw <= 0 or sh <= 0 or cw <= 0 or ch <= 0:
        return True
    return abs((cw / ch) - (sw / sh)) <= tolerance * max(1.0, sw / sh)


def load_template(path: str) -> Optional[np.ndarray]:
    """Load a template image, caching by path + modification time (P1)."""
    if not path:
        return None
    ap = os.path.abspath(path)
    try:
        mtime = os.path.getmtime(ap)
    except OSError:
        return None
    with _TEMPLATE_LOCK:
        cached = _TEMPLATE_CACHE.get(ap)
        if cached and cached[0] == mtime:
            return cached[1]
    img = cv2.imread(ap, cv2.IMREAD_COLOR)
    if img is None:
        return None
    with _TEMPLATE_LOCK:
        _TEMPLATE_CACHE[ap] = (mtime, img)
    return img


def _resize_template(tpl: np.ndarray, factor: float) -> np.ndarray:
    """Return *tpl* scaled by *factor* (template only; screen stays native).

    Shrinking uses INTER_AREA (avoids aliasing), enlarging INTER_LINEAR.
    """
    th, tw = tpl.shape[:2]
    nw = max(1, int(round(tw * factor)))
    nh = max(1, int(round(th * factor)))
    if nw == tw and nh == th:
        return tpl
    interp = cv2.INTER_AREA if factor < 1.0 else cv2.INTER_LINEAR
    return cv2.resize(tpl, (nw, nh), interpolation=interp)


def _match_single_scale(
    screen: np.ndarray,
    tpl: np.ndarray,
    confidence: float,
    coarse: bool,
) -> Optional[Tuple[int, int, float]]:
    """Single-scale match of *tpl* in *screen* (the pre-P12 behavior).

    Coarse half-resolution pass on large screens followed by a full-res
    refine (P3).  Coordinates are in *screen* (original image) space.
    """
    th, tw = tpl.shape[:2]
    sh, sw = screen.shape[:2]
    if th < 1 or tw < 1 or sw < tw or sh < th:
        return None

    if coarse and sw * sh > 400_000:
        scale = 0.5
        small_screen = cv2.resize(
            screen,
            (max(1, int(sw * scale)), max(1, int(sh * scale))),
            interpolation=cv2.INTER_AREA,
        )
        small_tpl = cv2.resize(
            tpl,
            (max(1, int(tw * scale)), max(1, int(th * scale))),
            interpolation=cv2.INTER_AREA,
        )
        if (
            small_screen.shape[0] >= small_tpl.shape[0]
            and small_screen.shape[1] >= small_tpl.shape[1]
        ):
            res = cv2.matchTemplate(small_screen, small_tpl, cv2.TM_CCOEFF_NORMED)
            _, max_val, _, max_loc = cv2.minMaxLoc(res)
            if max_val >= confidence - 0.12:
                cx = int(max_loc[0] / scale)
                cy = int(max_loc[1] / scale)
                pad = 10
                x0 = max(0, cx - pad)
                y0 = max(0, cy - pad)
                x1 = min(sw, cx + tw + pad)
                y1 = min(sh, cy + th + pad)
                crop = screen[y0:y1, x0:x1]
                if crop.shape[0] >= th and crop.shape[1] >= tw:
                    res2 = cv2.matchTemplate(crop, tpl, cv2.TM_CCOEFF_NORMED)
                    _, mv2, _, ml2 = cv2.minMaxLoc(res2)
                    if mv2 >= confidence:
                        return (x0 + ml2[0], y0 + ml2[1], float(mv2))
                return None

    res = cv2.matchTemplate(screen, tpl, cv2.TM_CCOEFF_NORMED)
    _, max_val, _, max_loc = cv2.minMaxLoc(res)
    if max_val >= confidence:
        return (int(max_loc[0]), int(max_loc[1]), float(max_val))
    return None


def _match_multi_scale(
    screen: np.ndarray,
    tpl: np.ndarray,
    confidence: float,
    coarse: bool,
) -> Optional[Tuple[int, int, float]]:
    """Try the native-size template first; on a miss, retry extra scales.

    The best-scoring match among the attempted scales wins; returned
    coordinates are always in the original screen's pixel space (only the
    template is resized).
    """
    native = _match_single_scale(screen, tpl, confidence, coarse)
    if native is not None:
        return native
    best: Optional[Tuple[int, int, float]] = None
    for factor in _MULTI_SCALE_FACTORS:
        m = _match_single_scale(screen, _resize_template(tpl, factor), confidence, coarse)
        if m is not None and (best is None or m[2] > best[2]):
            best = m
    return best


def match_template(
    screen_bgr: np.ndarray,
    template_bgr: np.ndarray,
    confidence: float = 0.85,
    coarse: bool = True,
    grayscale: Optional[bool] = None,
) -> Optional[Tuple[int, int, float]]:
    """Find *template_bgr* inside *screen_bgr*.

    Returns ``(x, y, score)`` in screen-relative pixels, or ``None`` when the
    best score is below *confidence*.  Uses grayscale matching (unless disabled
    in settings) with an optional half-resolution coarse pass followed by a
    full-resolution refine (P3).  When multi-scale matching is enabled (P12),
    a miss at the native size is retried with the template resized to a small
    set of extra scales (see ``_MULTI_SCALE_FACTORS``); the best match across
    the attempted scales wins and coordinates stay in screen space.
    """
    if screen_bgr is None or template_bgr is None:
        return None
    th, tw = template_bgr.shape[:2]
    sh, sw = screen_bgr.shape[:2]
    if th < 1 or tw < 1 or sw < tw or sh < th:
        return None

    use_gray = MATCH_OPTIONS.get("grayscale", True) if grayscale is None else bool(grayscale)
    if use_gray:
        screen = cv2.cvtColor(screen_bgr, cv2.COLOR_BGR2GRAY)
        tpl = cv2.cvtColor(template_bgr, cv2.COLOR_BGR2GRAY)
    else:
        screen = screen_bgr
        tpl = template_bgr

    if _MULTI_SCALE:
        return _match_multi_scale(screen, tpl, confidence, coarse)
    return _match_single_scale(screen, tpl, confidence, coarse)


class ScreenCapture:
    @staticmethod
    def list_windows() -> List[str]:
        """Scan-target choices: monitor targets plus visible third-party windows.

        Mimic's own windows are always excluded (never listed, never scannable).
        """
        titles: List[str] = []
        if HAS_WIN32:

            def _cb(hwnd, _extra):
                if not win32gui.IsWindowVisible(hwnd) or is_own_window(hwnd):
                    return True
                t = win32gui.GetWindowText(hwnd).strip()
                if t and t not in titles:
                    titles.append(t)
                return True

            try:
                win32gui.EnumWindows(_cb, None)
            except Exception:
                titles = []
        else:
            try:
                for t in gw.getAllTitles():
                    t = t.strip()
                    if t and t not in titles:
                        titles.append(t)
            except Exception:
                pass
        entries = [FULL_MONITOR_TARGET]
        entries += [monitor_display_label(name) for name in monitor_stable_names()]
        return entries + titles

    @staticmethod
    def window_process_name(hwnd: int) -> str:
        if not HAS_WIN32 or not hwnd:
            return ""
        try:
            _, pid = win32process.GetWindowThreadProcessId(hwnd)
            handle = win32api.OpenProcess(0x1000, False, pid)
            try:
                path = win32process.GetModuleFileNameEx(handle, 0)
            finally:
                win32api.CloseHandle(handle)
            return os.path.basename(path)
        except Exception:
            return ""

    @staticmethod
    def list_windows_detailed() -> List[Tuple[str, str]]:
        out: List[Tuple[str, str]] = []
        if not HAS_WIN32:
            return out

        def _cb(hwnd, _extra):
            if not win32gui.IsWindowVisible(hwnd) or is_own_window(hwnd):
                return True
            title = win32gui.GetWindowText(hwnd).strip()
            if not title:
                return True
            out.append((title, ScreenCapture.window_process_name(hwnd)))
            return True

        try:
            win32gui.EnumWindows(_cb, None)
        except Exception:
            pass
        return out

    @staticmethod
    def window_at_point(x: int, y: int) -> Optional[int]:
        if not HAS_WIN32:
            return None
        try:
            hwnd = win32gui.WindowFromPoint((int(x), int(y)))
        except Exception:
            return None
        # Never let a picker resolve to one of Mimic's own windows.
        if hwnd and is_own_window(hwnd):
            return None
        return hwnd

    @staticmethod
    def find_hwnd(title: str) -> Optional[int]:
        if not HAS_WIN32 or not title or title == FULL_MONITOR_TARGET:
            return None
        if title.startswith("proc:"):
            return ScreenCapture._find_hwnd_by_process(title[5:].strip())
        hwnd = win32gui.FindWindow(None, title)
        if hwnd and not is_own_window(hwnd):
            return hwnd
        matched: List[int] = []

        def _enum_cb(h, _extra):
            if (
                win32gui.IsWindowVisible(h)
                and not is_own_window(h)
                and win32gui.GetWindowText(h).strip() == title
            ):
                matched.append(h)

        win32gui.EnumWindows(_enum_cb, None)
        return matched[0] if matched else None

    @staticmethod
    def _find_hwnd_by_process(name: str) -> Optional[int]:
        if not name:
            return None
        target = name.lower()
        found: List[int] = []

        def _enum_cb(h, _extra):
            if not win32gui.IsWindowVisible(h) or is_own_window(h):
                return True
            proc = ScreenCapture.window_process_name(h).lower()
            if proc == target:
                found.append(h)
            return True

        try:
            win32gui.EnumWindows(_enum_cb, None)
        except Exception:
            return None
        return found[0] if found else None

    @staticmethod
    def client_geometry(hwnd: int) -> Optional[Tuple[int, int, int, int]]:
        """Return ``(screen_x, screen_y, client_w, client_h)`` for *hwnd*."""
        if not HAS_WIN32 or not hwnd:
            return None
        try:
            cx, cy = win32gui.ClientToScreen(hwnd, (0, 0))
            _l, _t, cw, ch = win32gui.GetClientRect(hwnd)
        except Exception:
            return None
        if cw <= 0 or ch <= 0:
            return None
        return int(cx), int(cy), int(cw), int(ch)

    @staticmethod
    def window_client_geometry(title: str) -> Optional[Tuple[int, int, int, int]]:
        hwnd = ScreenCapture.find_hwnd(title)
        if not hwnd:
            return None
        return ScreenCapture.client_geometry(hwnd)

    @staticmethod
    def capture_window_background(title: str) -> Optional[Tuple[np.ndarray, Tuple[int, int]]]:
        hwnd = ScreenCapture.find_hwnd(title)
        if not hwnd or not win32gui.IsWindow(hwnd) or not win32gui.IsWindowVisible(hwnd):
            return None
        if win32gui.IsIconic(hwnd):
            return None

        try:
            left, top, right, bot = win32gui.GetWindowRect(hwnd)
            client = ScreenCapture.client_geometry(hwnd)
        except Exception:
            return None
        if client is None:
            return None
        client_x, client_y, client_w, client_h = client

        w = right - left
        h = bot - top
        if w <= 0 or h <= 0 or left <= -30000 or top <= -30000:
            return None

        hwnd_dc = None
        mfc_dc = None
        save_dc = None
        bitmap = None

        try:
            hwnd_dc = win32gui.GetWindowDC(hwnd)
            if not hwnd_dc:
                return None
            mfc_dc = win32ui.CreateDCFromHandle(hwnd_dc)
            save_dc = mfc_dc.CreateCompatibleDC()
            bitmap = win32ui.CreateBitmap()
            bitmap.CreateCompatibleBitmap(mfc_dc, w, h)
            save_dc.SelectObject(bitmap)

            result = ctypes.windll.user32.PrintWindow(hwnd, save_dc.GetSafeHdc(), 2)
            if result == 0:
                result = ctypes.windll.user32.PrintWindow(hwnd, save_dc.GetSafeHdc(), 0)

            if result == 0:
                return None

            bmpinfo = bitmap.GetInfo()
            bmpstr = bitmap.GetBitmapBits(True)
            img = np.frombuffer(bmpstr, dtype=np.uint8).reshape(
                (bmpinfo["bmHeight"], bmpinfo["bmWidth"], 4)
            )
            bgr = cv2.cvtColor(img, cv2.COLOR_BGRA2BGR)

            # Crop away the title bar / borders so coordinates are client-relative.
            ox = max(0, client_x - left)
            oy = max(0, client_y - top)
            if ox + client_w <= bgr.shape[1] and oy + client_h <= bgr.shape[0]:
                bgr = bgr[oy : oy + client_h, ox : ox + client_w]
            return bgr, (client_x, client_y)
        except Exception:
            return None
        finally:
            if bitmap is not None:
                try:
                    win32gui.DeleteObject(bitmap.GetHandle())
                except Exception:
                    pass
            if save_dc is not None:
                try:
                    save_dc.DeleteDC()
                except Exception:
                    pass
            if mfc_dc is not None:
                try:
                    mfc_dc.DeleteDC()
                except Exception:
                    pass
            if hwnd_dc:
                try:
                    win32gui.ReleaseDC(hwnd, hwnd_dc)
                except Exception:
                    pass

    @staticmethod
    def capture_target(target_window: str) -> Optional[Tuple[np.ndarray, Tuple[int, int]]]:
        """Capture a scan target.

        Returns ``(bgr_image, absolute_origin)`` where *origin* is the screen
        position of the image's top-left pixel.  Returns ``None`` when a
        window target cannot be resolved — a missing window must never fall
        back to scanning the whole monitor.
        """
        target = (target_window or "").strip()

        if is_window_target(target):
            bg = ScreenCapture.capture_window_background(target)
            if bg is not None:
                return bg
            hwnd = ScreenCapture.find_hwnd(target)
            if hwnd and HAS_WIN32:
                geo = ScreenCapture.client_geometry(hwnd)
                if geo is not None:
                    cx, cy, cw, ch = geo
                    try:
                        pil_img = ImageGrab.grab(bbox=(cx, cy, cx + cw, cy + ch), all_screens=True)
                        bgr = cv2.cvtColor(np.array(pil_img), cv2.COLOR_RGB2BGR)
                        return bgr, (cx, cy)
                    except Exception:
                        pass
            matches = [
                w
                for w in gw.getWindowsWithTitle(target)
                if w.title == target and not is_own_window(getattr(w, "_hWnd", None))
            ]
            if matches:
                win = matches[0]
                bbox = (win.left, win.top, win.left + win.width, win.top + win.height)
                pil_img = ImageGrab.grab(bbox=bbox, all_screens=True)
                bgr = cv2.cvtColor(np.array(pil_img), cv2.COLOR_RGB2BGR)
                return bgr, (win.left, win.top)
            # The target window is gone (or not open yet): no scan.
            return None

        if target != FULL_MONITOR_TARGET:
            # Fixed monitor target: capture the monitor's rect like a
            # pseudo-window; the origin is the monitor's top-left corner.
            rect = monitor_rect(target)
            if rect is not None:
                mx, my, mw, mh = rect
                try:
                    pil_img = ImageGrab.grab(bbox=(mx, my, mx + mw, my + mh), all_screens=True)
                    bgr = cv2.cvtColor(np.array(pil_img), cv2.COLOR_RGB2BGR)
                    return bgr, (mx, my)
                except Exception:
                    pass
            return None

        pil_img = ImageGrab.grab(all_screens=True)
        bgr = cv2.cvtColor(np.array(pil_img), cv2.COLOR_RGB2BGR)
        return bgr, (0, 0)


class CaptureCache:
    """P2: one background capture thread per target, shared by all workers."""

    def __init__(self, interval: float = 0.12):
        self.interval = interval
        self._lock = threading.Lock()
        self._frames: Dict[str, Tuple[np.ndarray, Tuple[int, int], float]] = {}
        self._threads: Dict[str, threading.Thread] = {}
        self._stops: Dict[str, threading.Event] = {}

    def get(self, target_window: str) -> Optional[Tuple[np.ndarray, Tuple[int, int]]]:
        target = target_window or FULL_MONITOR_TARGET
        self._ensure_thread(target)
        with self._lock:
            entry = self._frames.get(target)
        if entry and entry[0] is not None and time.time() - entry[2] <= max(self.interval * 3, 0.4):
            return entry[0], entry[1]
        try:
            frame = ScreenCapture.capture_target(target)
        except Exception:
            frame = None
        # A None frame (e.g. the target window is gone) is stored too, so a
        # stale good frame is never served after the target disappears.
        img, origin = frame if frame is not None else (None, (0, 0))
        with self._lock:
            self._frames[target] = (img, origin, time.time())
        return frame

    def _ensure_thread(self, target: str) -> None:
        with self._lock:
            thread = self._threads.get(target)
            if thread and thread.is_alive():
                return
            stop = threading.Event()
            self._stops[target] = stop
            thread = threading.Thread(
                target=self._loop, args=(target, stop), daemon=True, name=f"capture-{target[:16]}"
            )
            self._threads[target] = thread
            thread.start()

    def _loop(self, target: str, stop: threading.Event) -> None:
        while not stop.is_set():
            try:
                frame = ScreenCapture.capture_target(target)
                img, origin = frame if frame is not None else (None, (0, 0))
            except Exception:
                img, origin = None, (0, 0)
            with self._lock:
                self._frames[target] = (img, origin, time.time())
            stop.wait(self.interval)

    def invalidate(self, target: Optional[str] = None) -> None:
        with self._lock:
            if target is None:
                self._frames.clear()
            else:
                self._frames.pop(target, None)

    def stop_all(self) -> None:
        with self._lock:
            stops = list(self._stops.values())
            self._stops.clear()
            self._threads.clear()
            self._frames.clear()
        for stop in stops:
            stop.set()


CAPTURE_CACHE = CaptureCache()


def find_image_on_screen(
    template_path: str,
    target_window: str = "Full Monitor",
    confidence: float = 0.85,
) -> Optional[Tuple[int, int]]:
    if not template_path or not os.path.exists(template_path):
        return None

    template = load_template(template_path)
    if template is None:
        return None

    frame = CAPTURE_CACHE.get(target_window)
    if frame is None:
        return None
    screen_bgr, (ox, oy) = frame
    match = match_template(screen_bgr, template, confidence)
    if match is None:
        return None
    x, y, _score = match
    th, tw = template.shape[:2]
    return (ox + x + tw // 2, oy + y + th // 2)
