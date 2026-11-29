"""Draws LuxMorph's icon: the ring of formats (six sectors with even gaps, as the ring at the cursor)
around Lux's four-point spark, on nothing (no plate under it: the owner, 29.11). Small sizes (16 and
24 px, and the tray) lose the gaps: six gapped sectors that small read as a gear. There it is one thick
ring with one light sector and the spark.

Writes into src-tauri/icons: icon-source.png (1024 px), icon.png (512), 128x128@2x.png, 128x128.png,
32x32.png, icon.ico (the small drawing at 16 and 24 px) and tray.png (64 px, the small drawing).
Needs Pillow: `pip install pillow`.
"""
import math
from pathlib import Path

from PIL import Image, ImageDraw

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


def draw(size: int, r_out: float, r_in: float, gap: float, star: float, lit: int) -> Image.Image:
    k = 4  # supersampling
    s = size * k
    img = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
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


def draw_small(size: int) -> Image.Image:
    """No gaps: a thick ash ring, the lit sector in paper, a bigger spark."""
    k = 8
    s = size * k
    img = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    c = s / 2
    r_out, r_in = 0.49 * s, 0.27 * s
    d.ellipse((c - r_out, c - r_out, c + r_out, c + r_out), fill=ASH)
    step = 2 * math.pi / 6
    d.polygon(sector(c, c, r_out, r_in, 0.5 * step, 1.5 * step, 0.0001), fill=PAPER)
    # the hole is empty (pixels set, not painted over)
    d.ellipse((c - r_in, c - r_in, c + r_in, c + r_in), fill=(0, 0, 0, 0))
    spark(d, c, c, 0.22 * s)
    return img.resize((size, size), Image.LANCZOS)


if __name__ == "__main__":
    OUT.mkdir(parents=True, exist_ok=True)
    big = draw(1024, r_out=0.48, r_in=0.31, gap=0.04, star=0.18, lit=1)
    big.save(OUT / "icon-source.png")
    for name, n in (("icon.png", 512), ("128x128@2x.png", 256), ("128x128.png", 128), ("32x32.png", 32)):
        big.resize((n, n), Image.LANCZOS).save(OUT / name)
    draw_small(64).save(OUT / "tray.png")
    # the .ico: small sizes from the small drawing
    frames = [draw_small(16), draw_small(24)] + [big.resize((n, n), Image.LANCZOS) for n in (32, 48, 64, 256)]
    frames[-1].save(OUT / "icon.ico", format="ICO", sizes=[(f.width, f.height) for f in frames], append_images=frames[:-1])
    print("written to", OUT)
