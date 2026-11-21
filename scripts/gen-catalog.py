#!/usr/bin/env python3
"""Генерация каталога шаблонов для Android.

Читает templates/*.toml и создаёт:
  templates/index.json      — метаданные всех шаблонов
  templates/generators.json — генераторы и их варианты
  templates/palettes.json   — встроенные палитры
и копирует их в android/app/src/main/assets/.

Запуск:  python3 scripts/gen-catalog.py
"""

from __future__ import annotations

import json
import re
import shutil
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TEMPLATES = ROOT / "templates"
ASSETS = ROOT / "android" / "app" / "src" / "main" / "assets"

# Варианты генераторов — синхронизированы с crates/core/src/recipe.rs
GENERATORS = {
    "ribbon": ["silk", "glass", "wave", "fold"],
    "mesh": ["aurora", "bloom", "smoke", "dawn"],
    "marble": ["ink", "marble", "oil", "nebula"],
    "neon": ["contour", "tubes", "grid", "pulse"],
    "celestial": ["planet", "ring", "eclipse", "moon"],
    "geometry": ["grid", "orbits", "sacred", "circuit"],
    "nebula": ["cosmic", "smoke", "dust", "storm"],
    "liquid": ["blobs", "gel", "drops", "metal"],
    "strands": ["fibers", "veins", "energy", "silk"],
    "contour": ["topo", "terrain", "lines", "glow"],
    "waves": ["ripples", "interference", "plasma", "sea"],
    "prism": ["holo", "spectrum", "chrome", "film"],
    "halftone": ["dots", "lines", "cross", "hex"],
    "spiral": ["galaxy", "vortex", "shell", "whirl"],
}

# Английские названия генераторов и вариантов — для локализации каталога.
GENERATOR_NAMES = {
    "ribbon": "Ribbons",
    "mesh": "Mesh",
    "marble": "Marble",
    "neon": "Neon",
    "celestial": "Space",
    "geometry": "Geometry",
    "nebula": "Nebula",
    "liquid": "Liquid",
    "strands": "Strands",
    "contour": "Contour",
    "waves": "Waves",
    "prism": "Prism",
    "halftone": "Halftone",
    "spiral": "Spiral",
}

VARIANT_NAMES = {
    "ribbon": ["Silk", "Glass", "Wave", "Fold"],
    "mesh": ["Aurora", "Bloom", "Smoke", "Dawn"],
    "marble": ["Ink", "Marble", "Oil", "Nebula"],
    "neon": ["Contour", "Tubes", "Grid", "Pulse"],
    "celestial": ["Planet", "Ring", "Eclipse", "Moon"],
    "geometry": ["Grid", "Orbits", "Sacred", "Circuit"],
    "nebula": ["Cosmic", "Smoke", "Dust", "Storm"],
    "liquid": ["Blobs", "Gel", "Drops", "Metal"],
    "strands": ["Fibers", "Veins", "Energy", "Silk"],
    "contour": ["Topo", "Terrain", "Lines", "Glow"],
    "waves": ["Ripples", "Interference", "Plasma", "Sea"],
    "prism": ["Holo", "Spectrum", "Chrome", "Film"],
    "halftone": ["Dots", "Lines", "Cross", "Hex"],
    "spiral": ["Galaxy", "Vortex", "Shell", "Whirl"],
}

PALETTES = {
    "monty": ["#001f25", "#002f3b", "#003d4d", "#004f72", "#085c8f", "#1e86b8"],
    "violet": ["#020203", "#0e0c15", "#1e183b", "#382c67", "#5d4a97", "#8e78c4"],
    "plum": ["#32165f", "#4923a8", "#643a5b", "#59398c", "#684ab5", "#9b747d"],
    "magenta": ["#2a0226", "#a3028d", "#db0f84", "#e12f70", "#db6471", "#dba9bc"],
    "sunset": ["#1a0612", "#4d0f2b", "#9e262f", "#d84b33", "#f08a45", "#ffc992"],
    "aurora": ["#261149", "#2c4786", "#3c6fa8", "#4f96b4", "#b93f86", "#c6b4c1"],
    "bluepink": ["#3c036b", "#06338c", "#0157ac", "#74018f", "#b0048f", "#eb046d"],
    "cyber": ["#08041e", "#14074e", "#0f1f99", "#203ecc", "#520d82", "#c860e6"],
    "mono": ["#000000", "#0a0a0c", "#1c1c22", "#3a3a44", "#7a7a88", "#d8d8e0"],
}


def scalar(src: str, key: str, default=None):
    """Достать значение ключа из TOML (плоские числа и строки)."""
    m = re.search(rf"(?m)^{re.escape(key)}\s*=\s*(.+?)\s*$", src)
    if not m:
        return default
    value = m.group(1).strip()
    if value.startswith('"') and value.endswith('"'):
        return value[1:-1]
    try:
        return float(value) if "." in value else int(value)
    except ValueError:
        return value


def english_name(generator: str, variant: int) -> str:
    """Английское название вида «Space — Eclipse»."""
    family = GENERATOR_NAMES.get(generator, generator.title())
    variants = VARIANT_NAMES.get(generator, [])
    if 0 <= variant < len(variants):
        return f"{family} — {variants[variant]}"
    return family


def build_index() -> list[dict]:
    items: list[dict] = []
    for path in sorted(TEMPLATES.glob("*.toml")):
        src = path.read_text(encoding="utf-8")
        slug = path.stem
        generator = scalar(src, "kind", "ribbon")
        variant = int(scalar(src, "variant", 0))
        items.append(
            {
                "slug": slug,
                "name": scalar(src, "name", slug),
                "name_en": english_name(generator, variant),
                "category": scalar(src, "category", "flow"),
                "generator": generator,
                "variant": variant,
                "seed": int(scalar(src, "seed", 42)),
                "scale": float(scalar(src, "scale", 1.0)),
                "warp": float(scalar(src, "warp", 0.55)),
                "detail": float(scalar(src, "detail", 5.0)),
                "contrast": float(scalar(src, "contrast", 1.0)),
                "bands": float(scalar(src, "bands", 7.0)),
                "gloss": float(scalar(src, "gloss", 0.5)),
                "palette": scalar(src, "palette", "monty"),
                "vignette": float(scalar(src, "vignette", 0.3)),
                "bloom": float(scalar(src, "bloom", 0.0)),
                "blur": float(scalar(src, "blur", 0.0)),
                "noise": float(scalar(src, "amount", 0.03)),
            }
        )
    return items


def write_json(path: Path, data) -> None:
    path.write_text(
        json.dumps(data, ensure_ascii=False, indent=1) + "\n",
        encoding="utf-8",
    )


def main() -> int:
    if not TEMPLATES.is_dir():
        print(f"нет папки {TEMPLATES}", file=sys.stderr)
        return 1

    index = build_index()
    if not index:
        print("не найдено ни одного шаблона", file=sys.stderr)
        return 1

    write_json(TEMPLATES / "index.json", index)
    write_json(
        TEMPLATES / "generators.json",
        {name: {"variants": variants} for name, variants in GENERATORS.items()},
    )
    write_json(TEMPLATES / "palettes.json", PALETTES)

    print(f"шаблонов: {len(index)}, генераторов: {len(GENERATORS)}, палитр: {len(PALETTES)}")

    # копируем в Android assets
    if ASSETS.is_dir():
        shutil.copy2(TEMPLATES / "index.json", ASSETS / "index.json")
        shutil.copy2(TEMPLATES / "generators.json", ASSETS / "generators.json")
        shutil.copy2(TEMPLATES / "palettes.json", ASSETS / "palettes.json")

        target = ASSETS / "templates"
        target.mkdir(exist_ok=True)
        for stale in target.glob("*.toml"):
            stale.unlink()
        for path in TEMPLATES.glob("*.toml"):
            shutil.copy2(path, target / path.name)
        print(f"скопировано в {ASSETS.relative_to(ROOT)}")
    else:
        print("android assets не найдены — пропускаю копирование")

    return 0


if __name__ == "__main__":
    raise SystemExit(main())
