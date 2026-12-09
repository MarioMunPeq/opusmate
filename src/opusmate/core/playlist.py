"""Generación de listas de reproducción M3U."""

from __future__ import annotations

import os
from collections.abc import Sequence
from pathlib import Path

from mutagen import File as MutagenFile

from opusmate.core.metatags import first_value, read_tags


def _duration(path: Path) -> float | None:
    try:
        audio = MutagenFile(path)
    except Exception:  # noqa: BLE001
        return None
    info = getattr(audio, "info", None) if audio is not None else None
    length = getattr(info, "length", None)
    return float(length) if isinstance(length, (int, float)) else None


def _line_path(path: Path, base_dir: Path | None) -> str:
    if base_dir is None:
        return path.resolve().as_posix()
    try:
        relative = os.path.relpath(path.resolve(), base_dir.resolve())
    except ValueError:  # unidades distintas en Windows
        return path.resolve().as_posix()
    return Path(relative).as_posix()


def build_m3u(
    paths: Sequence[Path | str],
    *,
    base_dir: Path | str | None = None,
    extended: bool = False,
) -> str:
    """Devuelve el contenido de una lista M3U (o M3U8 extendida)."""
    base = Path(base_dir).expanduser() if base_dir else None
    lines = ["#EXTM3U"]
    for item in paths:
        path = Path(item)
        if extended:
            tags = read_tags(path)
            artist = first_value(tags, "artist")
            title = first_value(tags, "title") or path.stem
            label = " - ".join(part for part in (artist, title) if part) or path.stem
            duration = _duration(path) or -1
            lines.append(f"#EXTINF:{int(duration)},{label}")
        lines.append(_line_path(path, base))
    return "\n".join(lines) + "\n"


def write_m3u(
    paths: Sequence[Path | str],
    output: Path | str,
    *,
    base_dir: Path | str | None = None,
    extended: bool = False,
    dry_run: bool = False,
) -> Path:
    """Escribe una lista M3U en ``output`` y devuelve la ruta."""
    destination = Path(output).expanduser()
    content = build_m3u(paths, base_dir=base_dir, extended=extended)
    if not dry_run:
        destination.parent.mkdir(parents=True, exist_ok=True)
        destination.write_text(content, encoding="utf-8")
    return destination
