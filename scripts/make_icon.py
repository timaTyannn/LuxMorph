"""Draws LuxMorph's icon: the ring of formats (six sectors with even gaps, as the ring at the cursor)
around Lux's four-point spark.

Writes src-tauri/icons/icon-source.png (1024 px; `bun run tauri icon` makes the rest from it) and
src-tauri/icons/tray.png (64 px, a thicker ring for the tray). Needs Pillow: `pip install pillow`.
"""
import math
from pathlib import Path

from PIL import Image, ImageDraw

INK = (17, 17, 17, 255)
PAPER = (237, 232, 225, 255)
APRICOT = (224, 157, 105, 255)
ASH = (140, 134, 126, 255)
OUT = Path(__file__).resolve().parent.parent / "src-tauri" / "icons"


def spark(d: ImageDraw.ImageDraw, cx: float, cy: float, r: float) -> None:
    """A four-point star: tips at r, the waist pulled in by quadratic curves through the centre."""
    pts = []
    steps = 24
    tips = [(cx, cy - r), (cx + r, cy), (cx, cy + r), (cx - r, cy)]
    for i in range(4):
        a, b = tips[i], tips[(i + 1) % 4]
        for s in range(steps):
            t = s / steps
            x = (1 - t) ** 2 * a[0] + 2 * (1 - t) * t * cx + t**2 * b[0]
            y = (1 - t) ** 2 * a[1] + 2 * (1 - t) * t * cy + t**2 * b[1]
            pts.append((x, y))
    d.polygon(pts, fill=APRICOT)


def sector(cx: float, cy: float, r_out: float, r_in: float, a0: float, a1: float, gap: float) -> list[tuple[float, float]]:
    """One sector between r_in and r_out, its edges gap / 2 off the boundary rays (a constant gap)."""
    so, si = math.asin(gap / 2 / r_out), math.asin(gap / 2 / r_in)
    pts = []
    n = 48
    for k in range(n + 1):
        a = a0 + so + (a1 - a0 - 2 * so) * k / n
        pts.append((cx + r_out * math.sin(a), cy - r_out * math.cos(a)))
    for k in range(n + 1):
        a = a1 - si - (a1 - a0 - 2 * si) * k / n
        pts.append((cx + r_in * math.sin(a), cy - r_in * math.cos(a)))
    return pts


def draw(size: int, r_out: float, r_in: float, gap: float, star: float, radius: float, lit: int) -> Image.Image:
    k = 4  # supersampling
    s = size * k
    img = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    d.rounded_rectangle((0, 0, s - 1, s - 1), radius=radius * s, fill=INK)
    c = s / 2
    step = 2 * math.pi / 6
    for i in range(6):
        a0 = (i - 0.5) * step
        pts = sector(c, c, r_out * s, r_in * s, a0, a0 + step, gap * s)
        # one sector lit, as the one under the cursor; the rest a quieter paper
        fill = PAPER if i == lit else ASH
        d.polygon(pts, fill=fill)
    spark(d, c, c, star * s)
    return img.resize((size, size), Image.LANCZOS)


if __name__ == "__main__":
    OUT.mkdir(parents=True, exist_ok=True)
    draw(1024, r_out=0.39, r_in=0.25, gap=0.035, star=0.15, radius=0.22, lit=1).save(OUT / "icon-source.png")
    draw(64, r_out=0.44, r_in=0.25, gap=0.06, star=0.17, radius=0.2, lit=1).save(OUT / "tray.png")
    print("written to", OUT)
