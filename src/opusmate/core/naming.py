"""Construcción de nombres de archivo a partir de una plantilla."""

from __future__ import annotations

import re
from collections.abc import Mapping, Sequence
from pathlib import Path

from opusmate.core.tags import CleanupRules, TrackMetadata, strip_marks

DEFAULT_TEMPLATE = "{artist} - {title}"
TEMPLATE_FIELDS: tuple[str, ...] = (
    "artist",
    "primary_artist",
    "featuring",
    "albumartist",
    "title",
    "album",
    "track",
    "disc",
    "year",
    "genre",
    "original",
)
MAX_NAME_LENGTH = 150

_INVALID_PATH_CHARS = re.compile(r'[*?"<>|]')
_PATH_SEPARATORS = re.compile(r"[\\/:]+")
_WHITESPACE = re.compile(r"\s+")
_CONTROL_CHARS = re.compile(r"[\x00-\x1f\x7f]")
_LEADING_TRACK_NUMBER = re.compile(r"^\d+\s*[-_.]\s*")
_ARTIST_SEPARATORS = re.compile(
    r"\s*(?:;|\s+(?:feat\.?|ft\.?|featuring|with)\s+|,\s+)\s*",
    re.IGNORECASE,
)
_WINDOWS_RESERVED: frozenset[str] = frozenset(
    {
        "CON",
        "PRN",
        "AUX",
        "NUL",
        *(f"COM{number}" for number in range(1, 10)),
        *(f"LPT{number}" for number in range(1, 10)),
    }
)


class TrackNumber:
    """Número de pista que acepta formatos como ``{track:02}`` o ``{track:02d}``."""

    def __init__(self, value: object) -> None:
        self.raw = str(value).strip()

    @property
    def number(self) -> int | None:
        match = re.match(r"^\s*(\d+)", self.raw)
        return int(match.group(1)) if match else None

    def __format__(self, spec: str) -> str:
        if not spec:
            return self.raw
        number = self.number
        if number is None:
            return self.raw
        try:
            return format(number, spec)
        except (TypeError, ValueError):
            return self.raw

    def __str__(self) -> str:
        return self.raw


def split_artist_names(value: str) -> list[str]:
    """Separa varios artistas y colaboraciones (``feat.``, ``ft.``, ``;``...)."""
    if not value.strip():
        return []
    return [part.strip() for part in _ARTIST_SEPARATORS.split(value) if part.strip()]


def primary_artist(value: str) -> str:
    """Devuelve el artista principal de un campo con varios intérpretes."""
    names = split_artist_names(value)
    return names[0] if names else value.strip()


def featuring_artists(value: str) -> str:
    """Devuelve los artistas secundarios de un campo con colaboraciones."""
    names = split_artist_names(value)
    return ", ".join(names[1:]) if len(names) > 1 else ""


def _safe_windows_name(value: str) -> str:
    value = value.strip()
    if not value:
        return value
    stem = value.split(".", 1)[0].upper()
    if stem in _WINDOWS_RESERVED:
        value = f"_{value}"
    return value


def sanitize_filename(value: str, rules: CleanupRules | None = None) -> str:
    """Convierte un texto en un nombre de archivo seguro (sin carpetas)."""
    rules = rules or CleanupRules.default()
    value = strip_marks(value, rules)
    value = _CONTROL_CHARS.sub("", value)
    value = _PATH_SEPARATORS.sub("-", value)
    value = _INVALID_PATH_CHARS.sub("", value)
    value = _WHITESPACE.sub(" ", value)
    value = value.strip(rules.trim_chars).rstrip(" .")
    return _safe_windows_name(value)


def _fallback_stem(source: Path, rules: CleanupRules) -> str:
    stem = sanitize_filename(source.stem, rules)
    stem = _LEADING_TRACK_NUMBER.sub("", stem)
    return stem or source.stem


def make_template_values(
    values: Mapping[str, object],
    *,
    numeric_fields: Sequence[str] = ("track", "disc"),
) -> dict[str, object]:
    """Copia los valores y envuelve los números para permitir ``{track:02}``."""
    result: dict[str, object] = dict(values)
    for name in numeric_fields:
        if name in result:
            result[name] = TrackNumber(result[name])
    return result


def format_template(
    template: str,
    values: Mapping[str, object],
    available: Sequence[str],
) -> str:
    """Aplica una plantilla y traduce los errores a mensajes claros."""
    try:
        return template.format_map(values)
    except KeyError as exc:
        fields = ", ".join(available)
        raise ValueError(
            f"Campo desconocido en la plantilla: {exc.args[0]!r}. Campos disponibles: {fields}"
        ) from exc
    except (IndexError, ValueError, AttributeError) as exc:
        raise ValueError(f"Plantilla inválida: {template!r} ({exc})") from exc


def render_filename(
    template: str,
    metadata: TrackMetadata,
    source: Path,
    rules: CleanupRules | None = None,
) -> str:
    """Aplica la plantilla y devuelve un nombre de archivo sin extensión.

    Campos disponibles: ``artist``, ``primary_artist``, ``featuring``,
    ``albumartist``, ``title``, ``album``, ``track``, ``disc``, ``year``,
    ``genre`` y ``original``. Los números aceptan formatos como ``{track:02}``.
    """
    rules = rules or CleanupRules.default()

    # Con la plantilla por defecto mantenemos el comportamiento histórico:
    # sin título se usa el nombre del archivo, no solo el artista.
    if template == DEFAULT_TEMPLATE and not metadata.title:
        return _fallback_stem(source, rules)[:MAX_NAME_LENGTH].rstrip(" .")

    values = make_template_values(
        {
            "artist": metadata.artist,
            "primary_artist": primary_artist(metadata.artist),
            "featuring": featuring_artists(metadata.artist),
            "albumartist": metadata.albumartist,
            "title": metadata.title,
            "album": metadata.album,
            "track": metadata.track,
            "disc": metadata.disc,
            "year": metadata.year,
            "genre": metadata.genre,
            "original": source.stem,
        }
    )
    rendered = format_template(template, values, TEMPLATE_FIELDS)

    name = sanitize_filename(rendered, rules)
    if not name:
        name = _fallback_stem(source, rules)
    return _safe_windows_name(name[:MAX_NAME_LENGTH].rstrip(" ."))


def build_destination(
    source: Path,
    input_root: Path,
    output_dir: Path,
    template: str = DEFAULT_TEMPLATE,
    rules: CleanupRules | None = None,
    *,
    extension: str = ".opus",
    metadata: TrackMetadata | None = None,
) -> Path:
    """Calcula la ruta de salida conservando las subcarpetas de ``input_root``."""
    metadata = metadata or _read_metadata(source)
    relative = source.relative_to(input_root)
    name = render_filename(template, metadata, source, rules)
    return output_dir / relative.parent / f"{name}{extension}"


def _read_metadata(source: Path) -> TrackMetadata:
    # Import local para que este módulo se pueda usar sin mutagen en tests
    # puramente de plantillas (aunque opusmate siempre lo tiene instalado).
    from opusmate.core.tags import read_metadata

    return read_metadata(source)
