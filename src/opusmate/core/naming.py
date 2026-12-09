"""Construcción de nombres de archivo a partir de una plantilla."""

from __future__ import annotations

import re
from pathlib import Path

from opusmate.core.tags import CleanupRules, TrackMetadata, strip_marks

DEFAULT_TEMPLATE = "{artist} - {title}"
TEMPLATE_FIELDS: tuple[str, ...] = ("artist", "title", "album", "track", "original")
MAX_NAME_LENGTH = 150

_INVALID_PATH_CHARS = re.compile(r'[*?"<>|]')
_PATH_SEPARATORS = re.compile(r"[\\/:]+")
_WHITESPACE = re.compile(r"\s+")
_LEADING_TRACK_NUMBER = re.compile(r"^\d+\s*[-_.]\s*")


def sanitize_filename(value: str, rules: CleanupRules | None = None) -> str:
    """Convierte un texto en un nombre de archivo seguro (sin carpetas)."""
    rules = rules or CleanupRules.default()
    value = strip_marks(value, rules)
    value = _PATH_SEPARATORS.sub("-", value)
    value = _INVALID_PATH_CHARS.sub("", value)
    value = _WHITESPACE.sub(" ", value)
    return value.strip(rules.trim_chars)


def _fallback_stem(source: Path, rules: CleanupRules) -> str:
    stem = sanitize_filename(source.stem, rules)
    stem = _LEADING_TRACK_NUMBER.sub("", stem)
    return stem or source.stem


def render_filename(
    template: str,
    metadata: TrackMetadata,
    source: Path,
    rules: CleanupRules | None = None,
) -> str:
    """Aplica la plantilla y devuelve un nombre de archivo sin extensión.

    Campos disponibles: ``artist``, ``title``, ``album``, ``track`` y
    ``original`` (nombre original sin extensión). Si no hay título y se usa la
    plantilla por defecto, se recurre al nombre original, como en el script
    antiguo.
    """
    rules = rules or CleanupRules.default()
    values = {
        "artist": metadata.artist,
        "title": metadata.title,
        "album": metadata.album,
        "track": metadata.track,
        "original": source.stem,
    }

    # Con la plantilla por defecto mantenemos el comportamiento histórico:
    # sin título se usa el nombre del archivo, no solo el artista.
    if template == DEFAULT_TEMPLATE and not metadata.title:
        return _fallback_stem(source, rules)[:MAX_NAME_LENGTH].rstrip(" .")

    try:
        rendered = template.format_map(values)
    except KeyError as exc:
        available = ", ".join(TEMPLATE_FIELDS)
        raise ValueError(
            f"Campo desconocido en la plantilla: {exc.args[0]!r}. Campos disponibles: {available}"
        ) from exc
    except (IndexError, ValueError) as exc:
        raise ValueError(f"Plantilla de nombre inválida: {template!r}") from exc

    name = sanitize_filename(rendered, rules)
    if not name:
        name = _fallback_stem(source, rules)
    return name[:MAX_NAME_LENGTH].rstrip(" .")


def build_destination(
    source: Path,
    input_root: Path,
    output_dir: Path,
    template: str = DEFAULT_TEMPLATE,
    rules: CleanupRules | None = None,
    *,
    extension: str = ".opus",
) -> Path:
    """Calcula la ruta de salida conservando las subcarpetas de ``input_root``."""
    metadata = _read_metadata(source)
    relative = source.relative_to(input_root)
    name = render_filename(template, metadata, source, rules)
    return output_dir / relative.parent / f"{name}{extension}"


def _read_metadata(source: Path) -> TrackMetadata:
    # Import local para que este módulo se pueda usar sin mutagen en tests
    # puramente de plantillas (aunque opusmate siempre lo tiene instalado).
    from opusmate.core.tags import read_metadata

    return read_metadata(source)
