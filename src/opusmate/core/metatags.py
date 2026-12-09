"""Lectura y escritura de tags comunes, independiente del formato.

`mutagen` expone los tags de forma distinta en Vorbis/Opus, MP3 (ID3) y MP4.
Este módulo los normaliza a nombres de campo estables (``artist``, ``album``,
``comment``...) para que el resto de opusmate no tenga que conocer el formato.

Solo se escriben los campos que se piden; el resto se conserva tal cual.
"""

from __future__ import annotations

from collections.abc import Mapping, Sequence
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

from mutagen import File as MutagenFile
from mutagen.id3 import (
    COMM,
    ID3,
    TALB,
    TBPM,
    TCOM,
    TCON,
    TCOP,
    TDRC,
    TENC,
    TIT1,
    TIT2,
    TPE1,
    TPE2,
    TPOS,
    TRCK,
    TSRC,
    TXXX,
    USLT,
    WXXX,
)
from mutagen.id3 import Frame as ID3Frame
from mutagen.mp4 import MP4, MP4Tags

# Campos que la CLI y los módulos nuevos usan de forma habitual.
FIELD_NAMES: tuple[str, ...] = (
    "artist",
    "albumartist",
    "title",
    "album",
    "genre",
    "year",
    "track",
    "disc",
    "comment",
    "description",
    "composer",
    "copyright",
    "encoder",
    "encodedby",
    "grouping",
    "lyrics",
    "bpm",
    "isrc",
    "website",
    "organization",
    "barcode",
    "catalognumber",
)

# Variantes que aparecen en los tags reales y su nombre canónico.
_FIELD_ALIASES: dict[str, str] = {
    "date": "year",
    "originaldate": "year",
    "tracknumber": "track",
    "discnumber": "disc",
    "comments": "comment",
    "url": "website",
    "www": "website",
    "purl": "website",
}

# Nombre canónico -> clave de Vorbis/Opus/FLAC.
_VORBIS_KEYS: dict[str, str] = {
    "year": "date",
    "track": "tracknumber",
    "disc": "discnumber",
}

_ID3_TEXT_FRAMES: dict[str, type[ID3Frame]] = {
    "artist": TPE1,
    "albumartist": TPE2,
    "title": TIT2,
    "album": TALB,
    "genre": TCON,
    "year": TDRC,
    "track": TRCK,
    "disc": TPOS,
    "composer": TCOM,
    "copyright": TCOP,
    "encoder": TENC,
    "grouping": TIT1,
    "bpm": TBPM,
    "isrc": TSRC,
}

_ID3_FRAME_FIELDS: dict[str, str] = {
    frame.__name__: name for name, frame in _ID3_TEXT_FRAMES.items()
}
_ID3_FRAME_FIELDS.update({"TSSE": "encoder"})
# Algunos archivos usan TYER en vez de TDRC para el año.
_ID3_FRAME_FIELDS["TYER"] = "year"

_MP4_KEYS: dict[str, str] = {
    "artist": "\u00a9ART",
    "albumartist": "aART",
    "title": "\u00a9nam",
    "album": "\u00a9alb",
    "genre": "\u00a9gen",
    "year": "\u00a9day",
    "comment": "\u00a9cmt",
    "description": "desc",
    "composer": "\u00a9wrt",
    "copyright": "cprt",
    "encoder": "\u00a9too",
    "grouping": "\u00a9grp",
    "lyrics": "\u00a9lyr",
    "bpm": "tmpo",
    "isrc": "\u00a9isr",
    "website": "\u00a9url",
    "track": "trkn",
    "disc": "disk",
}
_MP4_TO_FIELD: dict[str, str] = {atom: name for name, atom in _MP4_KEYS.items()}
_MP4_TO_FIELD.update({"gnre": "genre", "purl": "website"})


@dataclass
class TagEditResult:
    """Resultado de escribir tags en un archivo."""

    changed: bool = False
    updated: list[str] = field(default_factory=list)
    removed: list[str] = field(default_factory=list)
    error: str | None = None


def canonical_field(name: str) -> str:
    """Devuelve el nombre canónico de un campo (``date`` -> ``year``)."""
    key = name.strip().lower()
    return _FIELD_ALIASES.get(key, key)


def _open(path: Path) -> Any | None:
    try:
        return MutagenFile(path)
    except Exception:  # noqa: BLE001 - un archivo roto no debe tumbar el lote
        return None


def _is_id3(tags: object) -> bool:
    return isinstance(tags, ID3)


def _string_values(values: object) -> list[str]:
    if isinstance(values, str):
        return [values]
    if not isinstance(values, (list, tuple)):
        return []
    return [str(value) for value in values if value is not None]


def _read_id3(tags: ID3) -> dict[str, list[str]]:
    result: dict[str, list[str]] = {}
    for frame in tags.values():
        if isinstance(frame, COMM):
            values = _string_values(getattr(frame, "text", []))
            if values:
                result.setdefault("comment", []).extend(values)
        elif isinstance(frame, WXXX):
            if frame.url:
                result.setdefault("website", []).append(frame.url)
        elif isinstance(frame, TXXX):
            name = canonical_field(frame.desc or "txxx")
            values = _string_values(getattr(frame, "text", []))
            if values:
                result.setdefault(name, []).extend(values)
        elif isinstance(frame, USLT):
            values = _string_values(getattr(frame, "text", []))
            if values:
                result.setdefault("lyrics", []).extend(values)
        else:
            frame_id = getattr(frame, "FrameID", "")
            name = _ID3_FRAME_FIELDS.get(frame_id)
            if name is None:
                continue
            values = _string_values(getattr(frame, "text", []))
            if values:
                result.setdefault(name, []).extend(values)
    return result


def _read_mp4(tags: MP4Tags) -> dict[str, list[str]]:
    result: dict[str, list[str]] = {}
    for atom in list(tags.keys()):
        name = _MP4_TO_FIELD.get(atom)
        if name is None:
            continue
        raw = tags.get(atom)
        if atom in {"trkn", "disk"}:
            if raw:
                number = raw[0][0] if isinstance(raw[0], tuple) else raw[0]
                result[name] = [str(number)]
            continue
        values = _string_values(raw)
        if atom == "tmpo":
            values = [str(value) for value in raw or [] if not isinstance(value, bytes)]
        if values:
            result.setdefault(name, []).extend(values)
    return result


def _read_vorbis(audio: Any) -> dict[str, list[str]]:
    tags = getattr(audio, "tags", None)
    if tags is None:
        return {}
    result: dict[str, list[str]] = {}
    for key in list(tags.keys()):
        values = _string_values(tags.get(key))
        if not values:
            continue
        name = canonical_field(str(key))
        result.setdefault(name, []).extend(values)
    return result


def read_tags(path: Path | str) -> dict[str, list[str]]:
    """Devuelve los tags de un archivo con nombres de campo canónicos.

    Un archivo ilegible o sin tags devuelve un diccionario vacío.
    """
    audio = _open(Path(path))
    if audio is None:
        return {}
    tags = getattr(audio, "tags", None)
    if isinstance(audio, MP4):
        return _read_mp4(tags or {})
    if _is_id3(tags):
        return _read_id3(tags)
    return _read_vorbis(audio)


def first_value(tags: Mapping[str, Sequence[str]], field: str) -> str:
    """Primer valor de un campo, o cadena vacía."""
    values = tags.get(canonical_field(field)) or []
    return str(values[0]).strip() if values else ""


def _as_values(value: str | Sequence[str] | None) -> list[str] | None:
    if value is None:
        return None
    if isinstance(value, str):
        return [value]
    return [str(item) for item in value]


def _id3_delete(tags: ID3, field: str) -> None:
    if field == "comment":
        tags.delall("COMM")
    elif field == "description":
        tags.delall("TXXX:description")
    elif field == "website":
        tags.delall("WXXX")
    elif field == "encoder":
        tags.delall("TENC")
        tags.delall("TSSE")
    elif field == "lyrics":
        tags.delall("USLT")
    else:
        frame = _ID3_TEXT_FRAMES.get(field)
        if frame is not None:
            tags.delall(frame.__name__)
        else:
            tags.delall(f"TXXX:{field}")


def _id3_add(tags: ID3, field: str, values: list[str]) -> None:
    if not values:
        return
    if field == "comment":
        for value in values:
            tags.add(COMM(encoding=3, lang="und", desc="", text=[value]))
        return
    if field == "description":
        tags.add(TXXX(encoding=3, desc="description", text=values))
        return
    if field == "website":
        tags.add(WXXX(encoding=3, desc="", url=values[0]))
        return
    if field == "lyrics":
        tags.add(USLT(encoding=3, lang="und", desc="", text=values[0]))
        return
    frame = _ID3_TEXT_FRAMES.get(field)
    if frame is None:
        tags.add(TXXX(encoding=3, desc=field, text=values))
    else:
        tags.add(frame(encoding=3, text=values))


def _write_id3(audio: Any, updates: Mapping[str, list[str] | None]) -> None:
    if audio.tags is None:
        audio.add_tags()
    tags = audio.tags
    for name, values in updates.items():
        _id3_delete(tags, name)
        if values:
            _id3_add(tags, name, values)


def _write_vorbis(audio: Any, updates: Mapping[str, list[str] | None]) -> None:
    for name, values in updates.items():
        key = _VORBIS_KEYS.get(name, name)
        if not values:
            for candidate in {key, name}:
                if candidate in audio:
                    del audio[candidate]
            continue
        audio[key] = list(values)


def _write_mp4(audio: Any, updates: Mapping[str, list[str] | None]) -> None:
    if audio.tags is None:
        audio.add_tags()
    tags = audio.tags
    for name, values in updates.items():
        atom = _MP4_KEYS.get(name)
        if atom is None:
            continue
        if not values:
            if atom in tags:
                del tags[atom]
            continue
        if atom in {"trkn", "disk"}:
            number = values[0].split("/")[0].strip()
            tags[atom] = [(int(number), 0)] if number.isdigit() else []
        elif atom == "tmpo":
            tags[atom] = [int(values[0])] if values[0].isdigit() else []
        else:
            tags[atom] = list(values)


def write_tags(
    path: Path | str,
    updates: Mapping[str, str | Sequence[str] | None],
    *,
    dry_run: bool = False,
) -> TagEditResult:
    """Escribe campos concretos y conserva el resto de tags.

    Un valor ``None`` o una lista vacía elimina el campo. Con ``dry_run`` no se
    guarda nada, pero se indica qué habría cambiado.
    """
    path = Path(path)
    audio = _open(path)
    if audio is None:
        return TagEditResult(error="no se pudo leer el archivo")

    current = read_tags(path)
    desired: dict[str, list[str] | None] = {}
    for name, value in updates.items():
        canonical = canonical_field(name)
        values = _as_values(value)
        if values is not None:
            values = [item for item in values if item != ""]
        desired[canonical] = values or None

    changed = [name for name, values in desired.items() if (current.get(name) or None) != values]
    if not changed:
        return TagEditResult()

    result = TagEditResult(changed=True)
    for name in changed:
        if desired[name] is None:
            result.removed.append(name)
        else:
            result.updated.append(name)

    if dry_run:
        return result

    try:
        subset = {name: desired[name] for name in changed}
        if isinstance(audio, MP4):
            _write_mp4(audio, subset)
        elif path.suffix.lower() == ".mp3":
            _write_id3(audio, subset)
        else:
            _write_vorbis(audio, subset)
        audio.save()
    except Exception as exc:  # noqa: BLE001 - mutagen lanza errores variados
        return TagEditResult(error=f"no se pudieron guardar los tags: {exc}")
    return result
