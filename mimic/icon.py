"""Application icon, rendered from ``assets/logo.svg``.

The SVG is rasterised with cairosvg when it is available.  A pre-rendered
``assets/logo.png`` and finally a small Pillow drawing keep the app usable if
the SVG cannot be rendered.
"""

import io
import os
import tkinter as tk

from .paths import BASE_DIR

_ICON_SIZE = 64


def _asset(name: str) -> str:
    candidates = [
        os.path.join(BASE_DIR, "assets", name),
        os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "assets", name),
    ]
    for path in candidates:
        if os.path.isfile(path):
            return path
    return candidates[0]


def _svg_png(size: int):
    path = _asset("logo.svg")
    if not os.path.isfile(path):
        return None
    try:
        import cairosvg

        return cairosvg.svg2png(url=path, output_width=size, output_height=size)
    except Exception:
        return None


def _png_bytes(size: int):
    png = _svg_png(size)
    if png:
        return png
    path = _asset("logo.png")
    if os.path.isfile(path):
        try:
            with open(path, "rb") as fh:
                return fh.read()
        except OSError:
            return None
    return None


def _fallback_image(size: int):
    from PIL import Image, ImageDraw

    img = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    draw = ImageDraw.Draw(img)
    pad = max(1, size // 32)
    radius = max(4, size * 22 // 100)
    draw.rounded_rectangle(
        [pad, pad, size - 1 - pad, size - 1 - pad],
        radius=radius,
        fill=(47, 79, 127, 255),
    )
    eye = (size * 0.20, size * 0.36, size * 0.80, size * 0.64)
    draw.ellipse(eye, fill=(220, 225, 233, 255))
    iris = (size * 0.41, size * 0.41, size * 0.59, size * 0.59)
    draw.ellipse(iris, fill=(47, 79, 127, 255))
    return img


def make_icon(root: tk.Misc):
    try:
        from PIL import Image, ImageTk

        png = _png_bytes(_ICON_SIZE)
        if png:
            img = Image.open(io.BytesIO(png)).convert("RGBA")
        else:
            img = _fallback_image(_ICON_SIZE)
        return ImageTk.PhotoImage(img)
    except Exception:
        return None
