"""Organización de archivos en carpetas Artista/Álbum con plantilla."""

from __future__ import annotations

import re
import shutil
from collections.abc import Sequence
from dataclasses import dataclass
from pathlib import Path

from opusmate.core.metatags import first_value, read_tags
from opusmate.core.naming import sanitize_filename

DEFAULT_ORGANIZE_TEMPLATE = "{artist}/{album}/{track} - {title}"
ORGANIZE_FIELDS: tuple[str, ...] = (
    "artist",
    "albumartist",
    "album",
    "title",
    "genre",
    "year",
    "track",
    "disc",
    "original",
)
_PATH_SEPARATORS = re.compile(r"[\\/]+")


@dataclass
class OrganizeResult:
    """Resultado de copiar o mover un archivo."""

    source: Path
    destination: Path | None = None
    moved: bool = False
    error: str | None = None


def _values(path: Path) -> dict[str, str]:
    tags = read_tags(path)
    values = {name: first_value(tags, name) for name in ORGANIZE_FIELDS if name != "original"}
    values["original"] = path.stem
    return values


def render_relative_path(
    template: str,
    path: Path,
    *,
    extension: str | None = None,
) -> Path:
    """Convierte una plantilla con ``/`` en una ruta relativa segura."""
    values = _values(path)
    try:
        rendered = template.format_map(values)
    except KeyError as exc:
        available = ", ".join(ORGANIZE_FIELDS)
        raise ValueError(
            f"Campo desconocido en la plantilla: {exc.args[0]!r}. Disponibles: {available}"
        ) from exc
    except (IndexError, ValueError) as exc:
        raise ValueError(f"Plantilla inválida: {template!r} ({exc})") from exc

    parts = [sanitize_filename(part) for part in _PATH_SEPARATORS.split(rendered) if part.strip()]
    parts = [part for part in parts if part]
    if not parts:
        raise ValueError(f"La plantilla {template!r} genera una ruta vacía")

    suffix = extension if extension is not None else path.suffix
    return Path(*parts[:-1], f"{parts[-1]}{suffix}")


def _unique_destination(destination: Path, used: set[str]) -> Path:
    candidate = destination
    counter = 2
    key = str(candidate).casefold()
    while candidate.exists() or key in used:
        candidate = destination.with_name(f"{destination.stem} ({counter}){destination.suffix}")
        key = str(candidate).casefold()
        counter += 1
    used.add(key)
    return candidate


def organize_files(
    paths: Sequence[Path | str],
    destination: Path | str,
    *,
    template: str = DEFAULT_ORGANIZE_TEMPLATE,
    move: bool = False,
    dry_run: bool = False,
) -> list[OrganizeResult]:
    """Copia (o mueve) archivos a una estructura derivada de sus tags."""
    target_root = Path(destination).expanduser()
    used: set[str] = set()
    results: list[OrganizeResult] = []

    for item in paths:
        source = Path(item)
        try:
            relative = render_relative_path(template, source)
        except ValueError as exc:
            results.append(OrganizeResult(source=source, error=str(exc)))
            continue

        destination_path = target_root / relative
        if source.resolve() == destination_path.resolve():
            results.append(OrganizeResult(source=source, destination=destination_path))
            continue

        final = _unique_destination(destination_path, used)
        if not dry_run:
            try:
                final.parent.mkdir(parents=True, exist_ok=True)
                if move:
                    shutil.move(str(source), str(final))
                else:
                    shutil.copy2(source, final)
            except OSError as exc:
                results.append(OrganizeResult(source=source, error=str(exc)))
                continue
        results.append(OrganizeResult(source=source, destination=final, moved=move))
    return results
