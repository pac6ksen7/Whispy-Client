#!/usr/bin/env python3
"""Rysuje ikony programu z małej chmurki ASCII (`LOGO` w src/lib/cloud/cloud.ts).
Uruchomienie z folderu projektu: python3 dev/ikona.py"""
import re
from pathlib import Path

from PIL import Image, ImageDraw, ImageFilter, ImageFont

FONT = "src/assets/fonts/monocraft-latin-400-normal.woff2"
ICONS = Path("src-tauri/icons")
source = Path("src/lib/cloud/cloud.ts").read_text(encoding="utf-8")
rows = re.findall(r"'([^']*)'", re.search(r"LOGO = \[(.*?)\]", source, re.S)[1])

# Przy 9 px jeden piksel czcionki to dokładnie jeden piksel obrazu, więc wygładzanie jest zbędne.
art = Image.new("1", (len(rows[0]) * 6 + 4, len(rows) * 9 + 4))
draw = ImageDraw.Draw(art)
font = ImageFont.truetype(FONT, 9)
for index, row in enumerate(rows):
    draw.text((2, index * 9 + 2), row, fill=1, font=font)
art = art.crop(art.getbbox()).convert("L")


def icon(size: int) -> Image.Image:
    """W małych ikonach linie są grubsze, inaczej zginęłyby przy zmniejszaniu."""
    padded = Image.new("L", (art.width + 4, art.width + 4))
    padded.paste(art, (2, (padded.height - art.height) // 2))
    if size <= 128:
        padded = padded.filter(ImageFilter.MaxFilter(3))
    # Duże ikony mają równe piksele, mniejsze lekko zmniejszamy, żeby wypełniały całe pole.
    scale = size // padded.width if size >= 512 else -(-size // padded.width)
    large = padded.resize((padded.width * scale,) * 2, Image.Resampling.NEAREST)
    if large.width > size:
        large = large.resize((size, size), Image.Resampling.BOX)
    result = Image.new("RGBA", (size, size), (0, 0, 0, 255))
    result.paste(large.convert("RGBA"), ((size - large.width) // 2,) * 2)
    return result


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
