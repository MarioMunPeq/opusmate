"""Lectura de metadatos y limpieza configurable de tags.

Las reglas de limpieza viven en :class:`CleanupRules`. Por defecto se usan las
marcas que dejan herramientas tipo spotdown/y2mate, pero se pueden cambiar con
un archivo TOML::

    patterns = ["\\\\[?\\\\s*spotdownloader\\\\.com\\\\s*\\\\]?"]
    free_fields = ["comment", "description", "url"]
    trim_chars = " ._-"
"""

from __future__ import annotations

import re
from collections.abc import Mapping, MutableMapping, Sequence
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

from mutagen import File as MutagenFile
from mutagen.id3 import COMM, TXXX, WXXX
from mutagen.id3 import Frame as ID3Frame

try:  # Python >= 3.11
    import tomllib
except ModuleNotFoundError:  # pragma: no cover - solo en Python 3.10
    import tomli as tomllib

# Patrones que dejan las webs de descarga en los tags. Se aplican sin distinguir
# mayúsculas/minúsculas.
DEFAULT_PATTERNS: tuple[str, ...] = (
    r"https?://\S*spotdown\S*",
    r"\[?\s*spotdownloader\.com\s*\]?",
    r"_?spotdown\.org",
    r"\[?\s*y2mate[^\]\s]*\]?",
)

# Campos "libres" (comentarios, URLs...) que se eliminan si al limpiarlos se
# quedan vacíos. En el resto de campos se conserva el valor original para no
# perder información sin querer.
DEFAULT_FREE_FIELDS: frozenset[str] = frozenset(
    {"comment", "comments", "description", "url", "website", "www", "purl"}
)

DEFAULT_TRIM_CHARS = " ._-"

_TOP_LEVEL_KEYS = {"patterns", "free_fields", "trim_chars"}
_ALLOWED_SECTIONS = {"cleanup", "watermarks", "text"}


@dataclass(frozen=True)
class CleanupRules:
    """Reglas para quitar marcas de los tags.

    ``patterns`` son expresiones regulares; ``free_fields`` son los tags que se
    borran cuando quedan vacíos; ``trim_chars`` son los caracteres que se
    recortan de los extremos tras limpiar.
    """

    patterns: tuple[str, ...] = DEFAULT_PATTERNS
    free_fields: frozenset[str] = DEFAULT_FREE_FIELDS
    trim_chars: str = DEFAULT_TRIM_CHARS

    @classmethod
    def default(cls) -> CleanupRules:
        """Devuelve las reglas que trae opusmate de serie."""
        return cls()

    @classmethod
    def from_file(cls, path: Path | str) -> CleanupRules:
        """Carga reglas desde un TOML."""
        with Path(path).expanduser().open("rb") as handle:
            data = tomllib.load(handle)
        return cls.from_dict(data)

    @classmethod
    def from_dict(cls, data: Mapping[str, Any]) -> CleanupRules:
        """Construye reglas a partir de un diccionario ya parseado.

        Se acepta tanto un TOML plano como uno con sección ``[cleanup]``. Un
        archivo combinado puede incluir además ``[watermarks]`` y ``[text]``.
        """
        if "cleanup" in data:
            values: Mapping[str, Any] = data["cleanup"]
            unknown = set(values) - _TOP_LEVEL_KEYS
            if unknown:
                names = ", ".join(sorted(unknown))
                raise ValueError(f"Claves desconocidas en las reglas: {names}")
        else:
            values = data
            unknown = set(values) - _TOP_LEVEL_KEYS - _ALLOWED_SECTIONS
            if unknown:
                names = ", ".join(sorted(unknown))
                raise ValueError(f"Claves desconocidas en las reglas: {names}")

        raw_patterns = values.get("patterns", DEFAULT_PATTERNS)
        if isinstance(raw_patterns, str) or not isinstance(raw_patterns, Sequence):
            raise ValueError("'patterns' debe ser una lista de expresiones regulares")
        patterns = tuple(str(pattern) for pattern in raw_patterns)
        if not patterns:
            raise ValueError("'patterns' no puede estar vacío")

        # Validamos las expresiones aquí para dar un error claro al cargar.
        for pattern in patterns:
            try:
                re.compile(pattern)
            except re.error as exc:
                raise ValueError(f"Expresión regular inválida {pattern!r}: {exc}") from exc

        raw_fields = values.get("free_fields", sorted(DEFAULT_FREE_FIELDS))
        if isinstance(raw_fields, str) or not isinstance(raw_fields, Sequence):
            raise ValueError("'free_fields' debe ser una lista de nombres de campos")
        free_fields = frozenset(str(name).lower() for name in raw_fields)

        trim_chars = str(values.get("trim_chars", DEFAULT_TRIM_CHARS))
        return cls(patterns=patterns, free_fields=free_fields, trim_chars=trim_chars)


@dataclass
class TagCleanResult:
    """Resultado de limpiar los tags de un archivo."""

    changed: bool = False
    removed: list[str] = field(default_factory=list)
    updated: list[str] = field(default_factory=list)
    error: str | None = None


def load_rules(path: Path | str | None = None) -> CleanupRules:
    """Carga reglas de un TOML o devuelve las de por defecto."""
    return CleanupRules.default() if path is None else CleanupRules.from_file(path)


def strip_marks(value: str, rules: CleanupRules | None = None) -> str:
    """Quita las marcas configuradas de un texto.

    Solo colapsa espacios y recorta extremos si el texto ha cambiado, igual que
    hacía el script original.
    """
    rules = rules or CleanupRules.default()
    original = value
    cleaned = value
    for pattern in rules.patterns:
        cleaned = re.sub(pattern, "", cleaned, flags=re.IGNORECASE)
    if cleaned != original:
        cleaned = re.sub(r"\s+", " ", cleaned).strip(rules.trim_chars)
    return cleaned


def _field_name(key: str, value: Any) -> str:
    """Nombre "semántico" de un campo (ID3 usa IDs como ``COMM::und``)."""
    if isinstance(value, COMM):
        return "comment"
    if isinstance(value, WXXX):
        return "url"
    if isinstance(value, TXXX):
        return (value.desc or "").lower()
    return key.lower()


def _clean_id3_frame(value: ID3Frame, rules: CleanupRules) -> list[str] | None:
    """Limpia un frame de texto ID3 y devuelve los valores nuevos.

    Devuelve ``None`` si el frame no contiene una lista de strings.
    """
    if isinstance(value, WXXX):
        original = [value.url] if value.url else []
    else:
        text = getattr(value, "text", None)
        if not isinstance(text, list) or not all(isinstance(item, str) for item in text):
            return None
        original = list(text)

    cleaned = [strip_marks(item, rules) for item in original]
    if cleaned == original:
        return None

    if not any(cleaned):
        return []
    if isinstance(value, WXXX):
        value.url = cleaned[0]
    else:
        value.text = cleaned
    return cleaned


def clean_mapping(
    tags: MutableMapping[str, Any],
    rules: CleanupRules | None = None,
) -> TagCleanResult:
    """Limpia un mapping de tags *in place* (útil también para tests/GUI).

    Soporta los tags de Vorbis/Opus (listas de strings) y los frames ID3 de
    MP3, que no son listas y se modifican en su atributo ``text``/``url``.
    Los valores que no son texto se ignoran, igual que las imágenes.
    """
    rules = rules or CleanupRules.default()
    result = TagCleanResult()

    for key in list(tags.keys()):
        if "picture" in key.lower():
            continue
        value = tags.get(key)
        if value is None:
            continue

        if isinstance(value, ID3Frame):
            field = _field_name(key, value)
            original = _id3_original(value)
            cleaned = _clean_id3_frame(value, rules)
            if cleaned is None:
                continue
            if not cleaned:
                if field in rules.free_fields:
                    del tags[key]
                    result.removed.append(key)
                    result.changed = True
                continue
            if cleaned != original:
                result.updated.append(key)
                result.changed = True
            continue

        if not isinstance(value, (list, tuple)):
            continue
        if not value or not all(isinstance(item, str) for item in value):
            continue

        original = list(value)
        cleaned = [strip_marks(item, rules) for item in original]
        if cleaned == original:
            continue

        if not any(cleaned):
            # Si el campo es "libre" lo borramos; si no, lo dejamos intacto.
            if key.lower() in rules.free_fields:
                del tags[key]
                result.removed.append(key)
                result.changed = True
        else:
            tags[key] = cleaned
            result.updated.append(key)
            result.changed = True

    return result


def _id3_original(value: ID3Frame) -> list[str]:
    if isinstance(value, WXXX):
        return [value.url] if value.url else []
    return list(getattr(value, "text", []))


def clean_tags(
    path: Path,
    rules: CleanupRules | None = None,
    *,
    dry_run: bool = False,
) -> TagCleanResult:
    """Limpia los tags de un archivo de audio.

    Con ``dry_run`` calcula los cambios pero no guarda el archivo.
    """
    rules = rules or CleanupRules.default()
    try:
        audio = MutagenFile(path)
    except Exception as exc:  # noqa: BLE001 - mutagen lanza errores variados
        return TagCleanResult(error=f"no se pudieron leer los tags: {exc}")

    if audio is None or audio.tags is None:
        return TagCleanResult()

    try:
        result = clean_mapping(audio.tags, rules)
    except Exception as exc:  # noqa: BLE001 - tags con estructuras no habituales
        return TagCleanResult(error=f"no se pudieron limpiar los tags: {exc}")

    if result.changed and not dry_run:
        try:
            audio.save()
        except Exception as exc:  # noqa: BLE001 - errores variados al guardar
            return TagCleanResult(error=f"no se pudieron guardar los tags: {exc}")
    return result


@dataclass(frozen=True)
class TrackMetadata:
    """Metadatos mínimos que usa opusmate para nombrar archivos."""

    artist: str = ""
    title: str = ""
    album: str = ""
    track: str = ""
    albumartist: str = ""
    disc: str = ""
    year: str = ""
    genre: str = ""


def _first_value(audio: Any, key: str) -> str:
    values = audio.get(key) or []
    if not values:
        return ""
    return str(values[0]).strip()


def read_metadata(path: Path) -> TrackMetadata:
    """Lee artista, título, álbum y pista sin fallar si el archivo no tiene tags."""
    try:
        audio = MutagenFile(path, easy=True)
    except Exception:  # noqa: BLE001 - un tag roto no debe detener el proceso
        return TrackMetadata()

    if audio is None:
        return TrackMetadata()

    artists = (str(value).strip() for value in (audio.get("artist") or []))
    return TrackMetadata(
        artist=", ".join(artist for artist in artists if artist),
        title=_first_value(audio, "title"),
        album=_first_value(audio, "album"),
        track=_first_value(audio, "tracknumber"),
        albumartist=_first_value(audio, "albumartist"),
        disc=_first_value(audio, "discnumber"),
        year=_first_value(audio, "date"),
        genre=_first_value(audio, "genre"),
    )
