#!/usr/bin/env python3
"""Rysuje ikony programu z logo (docs/logo.svg).
Uruchomienie z folderu projektu: python3 dev/ikona.py"""
import re
from pathlib import Path

from PIL import Image, ImageDraw

ICONS = Path("src-tauri/icons")
CANVAS = 1024
# Bok jednego kwadratu, z których zbudowane jest logo.
BLOCK = 64

source = Path("docs/logo.svg").read_text(encoding="utf-8")
shapes = []
for color, path in re.findall(r'<path fill="(#\w+)"[^>]* d="([^"]+)"', source)[1:]:
    numbers = [int(number) for number in re.findall(r"\d+", path)]
    shapes.append((color, list(zip(numbers[::2], numbers[1::2]))))
left, top = (min(point[axis] for _, points in shapes for point in points) for axis in (0, 1))


def icon(size: int) -> Image.Image:
    """Krawędzie trafiają w pełne piksele, więc także małe ikony są ostre."""
    # Rozmiary, w których kwadrat nie ma pełnej liczby pikseli, powstają z większego obrazu.
    large = size if size % (CANVAS // BLOCK) == 0 else size * 8
    scale = large / CANVAS
    start = [int(edge * scale) for edge in (left, top)]
    result = Image.new("RGBA", (large, large), (0, 0, 0, 255))
    draw = ImageDraw.Draw(result)
    for color, points in shapes:
        # Kwadraty rysowane osobno, bo wielokąt w Pillow obejmuje też swoją prawą i dolną krawędź.
        for y in range(top, CANVAS, BLOCK):
            for x in range(left, CANVAS, BLOCK):
                if inside(points, x + BLOCK / 2, y + BLOCK / 2):
                    corner = [start[0] + (x - left) * scale, start[1] + (y - top) * scale]
                    side = BLOCK * scale - 1
                    draw.rectangle((*corner, corner[0] + side, corner[1] + side), color)
    return result if large == size else result.resize((size, size), Image.Resampling.BOX)


def inside(points: list[tuple[int, int]], x: float, y: float) -> bool:
    """Ile pionowych krawędzi leży na prawo od punktu: nieparzysta liczba oznacza środek."""
    edges = zip(points, points[1:] + points[:1])
    return sum(a[0] == b[0] > x and min(a[1], b[1]) < y < max(a[1], b[1]) for a, b in edges) % 2 == 1


icon(1024).save(ICONS / "icon.png")
icon(32).save(ICONS / "32x32.png")
icon(128).save(ICONS / "128x128.png")
icon(256).save(ICONS / "128x128@2x.png")
sizes = [16, 24, 32, 48, 64, 256]
icon(256).save(
    ICONS / "icon.ico",
    sizes=[(size, size) for size in sizes],
    append_images=[icon(size) for size in sizes[:-1]],
)
