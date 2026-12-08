"""Localización de binarios empaquetados (ffmpeg, ffprobe, rsgain).

Orden de búsqueda para las herramientas empaquetadas:

1. ``OPUSMATE_BIN_DIR`` si está definida.
2. Directorios internos de PyInstaller (``sys._MEIPASS/bin`` y
   ``sys._MEIPASS/rsgain``).
3. Junto al ejecutable (modo onedir).
4. ``build/vendor/...`` y ``vendor/...`` durante el desarrollo.

El PATH del sistema se consulta después, en ``convert.py`` y ``replaygain.py``.
"""

from __future__ import annotations

import os
import sys
from pathlib import Path


def _project_root() -> Path:
    # src/opusmate/core/tools.py -> raíz del repositorio
    return Path(__file__).resolve().parents[3]


def bin_search_dirs() -> list[Path]:
    """Directorios donde puede haber binarios empaquetados o de desarrollo."""
    directories: list[Path] = []

    env_dir = os.environ.get("OPUSMATE_BIN_DIR")
    if env_dir:
        directories.append(Path(env_dir).expanduser())

    if getattr(sys, "frozen", False):
        meipass = getattr(sys, "_MEIPASS", None)
        if meipass:
            directories.extend([Path(meipass) / "bin", Path(meipass) / "rsgain"])
        executable_dir = Path(sys.executable).resolve().parent
        directories.extend([executable_dir / "bin", executable_dir / "rsgain"])
    else:
        root = _project_root()
        directories.extend(
            [
                root / "build" / "vendor" / "bin",
                root / "build" / "vendor" / "rsgain",
                root / "vendor" / "bin",
                root / "vendor" / "rsgain",
            ]
        )

    unique: list[Path] = []
    seen: set[str] = set()
    for directory in directories:
        key = os.path.normcase(str(directory.resolve()))
        if key not in seen:
            seen.add(key)
            unique.append(directory)
    return unique


def find_bundled_tool(name: str) -> Path | None:
    """Busca ``name`` (o ``name.exe``) solo en los directorios empaquetados."""
    filenames = [name, f"{name}.exe"] if os.name != "nt" else [f"{name}.exe", name]
    for directory in bin_search_dirs():
        for filename in filenames:
            candidate = directory / filename
            if candidate.is_file():
                return candidate
    return None
