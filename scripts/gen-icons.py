#!/usr/bin/env python3
"""Иконки приложения для Android и ПК.

Источники (менять только их):
  /home/one/Изображения/icon.png     — Android (RGB, без альфы)
  /home/one/Изображения/icon-pc.png  — ПК (RGBA)

Что генерируется:
  android/app/src/main/res/mipmap-*/ic_launcher.png        обычная иконка
  android/app/src/main/res/mipmap-*/ic_launcher_round.png  круглая
  android/app/src/main/res/mipmap-*/ic_launcher_foreground.png  adaptive foreground
  android/app/src/main/res/mipmap-anydpi-v26/ic_launcher.xml    adaptive icon
  android/app/src/main/res/values/ic_launcher_background.xml    цвет фона
  assets/icon-pc.png                                         иконка окна
  assets/icon-pc.ico                                         иконка Windows-бинарника

Запуск:  python3 scripts/gen-icons.py
"""

from __future__ import annotations

import sys
from pathlib import Path

try:
    from PIL import Image, ImageDraw, ImageFilter
except ImportError:
    sys.exit("нужен Pillow: pip install pillow")

ROOT = Path(__file__).resolve().parent.parent
RES = ROOT / "android" / "app" / "src" / "main" / "res"
ASSETS = ROOT / "assets"

ICON_ANDROID = Path("/home/one/Изображения/icon.png")
ICON_PC = Path("/home/one/Изображения/icon-pc.png")

# legacy launcher: 48dp … 192dp
MIPMAPS = {
    "mdpi": 48,
    "hdpi": 72,
    "xhdpi": 96,
    "xxhdpi": 144,
    "xxxhdpi": 192,
}

# adaptive foreground: 108dp, содержимое занимает ~72dp (safe zone)
FOREGROUNDS = {
    "mdpi": 108,
    "hdpi": 162,
    "xhdpi": 216,
    "xxhdpi": 324,
    "xxxhdpi": 432,
}

BACKGROUND = (14, 14, 18, 255)  # #0E0E12 — фон приложения
ICO_SIZES = [(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)]


def load(path: Path) -> Image.Image:
    if not path.exists():
        sys.exit(f"нет файла {path}")
    return Image.open(path).convert("RGBA")


def rounded_mask(size: int, radius_ratio: float = 0.22) -> Image.Image:
    mask = Image.new("L", (size, size), 0)
    draw = ImageDraw.Draw(mask)
    radius = int(size * radius_ratio)
    draw.rounded_rectangle((0, 0, size - 1, size - 1), radius=radius, fill=255)
    return mask


def circular_mask(size: int) -> Image.Image:
    mask = Image.new("L", (size, size), 0)
    draw = ImageDraw.Draw(mask)
    draw.ellipse((0, 0, size - 1, size - 1), fill=255)
    return mask


def square_icon(src: Image.Image, size: int, round_mask: bool) -> Image.Image:
    """Иконка с закруглением и лёгкой подложкой."""
    base = Image.new("RGBA", (size, size), BACKGROUND)
    art = src.resize((size, size), Image.LANCZOS)
    base.alpha_composite(art)
    mask = circular_mask(size) if round_mask else rounded_mask(size)
    base.putalpha(mask)
    return base


def adaptive_foreground(src: Image.Image, size: int) -> Image.Image:
    """Foreground для adaptive icon: картинка в safe zone, вокруг прозрачность."""
    canvas = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    # safe zone adaptive icon — центральные ~66%
    inner = int(size * 0.66)
    art = src.resize((inner, inner), Image.LANCZOS)
    # мягкий край, чтобы не было резкого квадрата внутри маски
    mask = rounded_mask(inner, radius_ratio=0.20)
    art.putalpha(mask)
    offset = (size - inner) // 2
    canvas.alpha_composite(art, (offset, offset))
    return canvas


def write_adaptive_xml() -> None:
    folder = RES / "mipmap-anydpi-v26"
    folder.mkdir(parents=True, exist_ok=True)
    xml = (
        '<?xml version="1.0" encoding="utf-8"?>\n'
        '<adaptive-icon xmlns:android="http://schemas.android.com/apk/res/android">\n'
        '    <background android:drawable="@color/ic_launcher_background" />\n'
        '    <foreground android:drawable="@mipmap/ic_launcher_foreground" />\n'
        '    <monochrome android:drawable="@mipmap/ic_launcher_monochrome" />\n'
        "</adaptive-icon>\n"
    )
    (folder / "ic_launcher.xml").write_text(xml, encoding="utf-8")
    (folder / "ic_launcher_round.xml").write_text(xml, encoding="utf-8")

    values = RES / "values"
    values.mkdir(parents=True, exist_ok=True)
    (values / "ic_launcher_background.xml").write_text(
        '<?xml version="1.0" encoding="utf-8"?>\n'
        "<resources>\n"
        '    <color name="ic_launcher_background">#FF0E0E12</color>\n'
        "</resources>\n",
        encoding="utf-8",
    )


def monochrome(src: Image.Image, size: int) -> Image.Image:
    """Одноцветный слой для тематических иконок Android 13+."""
    canvas = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    inner = int(size * 0.66)
    art = src.resize((inner, inner), Image.LANCZOS).convert("LA")
    # всё непрозрачное — белым, прозрачность сохраняем
    white = Image.new("RGBA", (inner, inner), (255, 255, 255, 0))
    white.putalpha(art.getchannel("A"))
    white.putalpha(rounded_mask(inner, radius_ratio=0.20))
    offset = (size - inner) // 2
    canvas.alpha_composite(white, (offset, offset))
    return canvas


def main() -> int:
    android = load(ICON_ANDROID)
    pc = load(ICON_PC)

    for dpi, size in MIPMAPS.items():
        folder = RES / f"mipmap-{dpi}"
        folder.mkdir(parents=True, exist_ok=True)
        square_icon(android, size, round_mask=False).save(folder / "ic_launcher.png")
        square_icon(android, size, round_mask=True).save(folder / "ic_launcher_round.png")

    for dpi, size in FOREGROUNDS.items():
        folder = RES / f"mipmap-{dpi}"
        folder.mkdir(parents=True, exist_ok=True)
        adaptive_foreground(android, size).save(folder / "ic_launcher_foreground.png")
        monochrome(android, size).save(folder / "ic_launcher_monochrome.png")

    write_adaptive_xml()

    ASSETS.mkdir(parents=True, exist_ok=True)
    pc.save(ASSETS / "icon-pc.png")
    pc.save(ASSETS / "icon-pc.ico", sizes=ICO_SIZES)

    print(f"Android: {len(MIPMAPS)} плотностей, adaptive + monochrome")
    print(f"ПК: {ASSETS / 'icon-pc.png'} и {ASSETS / 'icon-pc.ico'}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
