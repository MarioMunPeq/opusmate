"""División de álbumes descritos por .cue en pistas Opus.

El archivo de imagen (FLAC/WAV/APE) se lee una vez por pista y se corta
directamente a Opus con ffmpeg. Nunca se copia la imagen completa ni se generan
WAV intermedios en disco.
"""

from __future__ import annotations

import os
import re
from dataclasses import dataclass
from pathlib import Path

from opusmate.core.convert import run_ffmpeg
from opusmate.core.covers import embed_cover, extract_cover
from opusmate.core.metatags import write_tags
from opusmate.core.naming import (
    featuring_artists,
    format_template,
    make_template_values,
    primary_artist,
    sanitize_filename,
)

DEFAULT_SPLIT_TEMPLATE = "{track:02} - {title}"
SPLIT_FIELDS: tuple[str, ...] = (
    "artist",
    "artist_full",
    "primary_artist",
    "featuring",
    "albumartist",
    "album",
    "title",
    "track",
    "disc",
    "year",
    "genre",
    "original",
)
_PATH_SEPARATORS = re.compile(r"[\\/]+")
_TRACK_LINE = re.compile(r"^TRACK\s+(\d+)", re.IGNORECASE)
_INDEX_LINE = re.compile(r"^INDEX\s+(\d+)\s+(\S+)", re.IGNORECASE)
_QUOTED = re.compile(r'"([^"]*)"|\'([^\']*)\'')
_IMAGE_EXTENSIONS = frozenset({".jpg", ".jpeg", ".png", ".webp", ".bmp"})


@dataclass(frozen=True)
class CueTrack:
    """Pista definida en un archivo CUE."""

    number: int
    title: str = ""
    performer: str = ""
    file: str | None = None
    index00: float | None = None
    index01: float | None = None

    @property
    def start(self) -> float:
        if self.index01 is not None:
            return self.index01
        return self.index00 or 0.0


@dataclass(frozen=True)
class CueSheet:
    """Contenido de un archivo CUE."""

    path: Path
    album: str = ""
    performer: str = ""
    genre: str = ""
    date: str = ""
    comment: str = ""
    tracks: tuple[CueTrack, ...] = ()
    files: tuple[str, ...] = ()


@dataclass
class SplitResult:
    """Resultado de dividir una pista."""

    track: CueTrack
    destination: Path | None = None
    status: str = "pendiente"
    error: str | None = None
    warnings: list[str] | None = None


def _quoted_value(line: str) -> str:
    match = _QUOTED.search(line)
    if match:
        return (match.group(1) or match.group(2) or "").strip()
    parts = line.split(maxsplit=1)
    return parts[1].strip() if len(parts) > 1 else ""


def parse_cue_time(value: str) -> float:
    """Convierte ``MM:SS:FF`` (75 frames/s) o ``HH:MM:SS:FF`` a segundos."""
    parts = value.strip().split(":")
    try:
        numbers = [int(part) for part in parts]
    except ValueError as exc:
        raise ValueError(f"Tiempo CUE inválido: {value!r}") from exc
    if len(numbers) == 2:
        minutes, seconds = numbers
        return minutes * 60 + seconds
    if len(numbers) == 3:
        minutes, seconds, frames = numbers
        return minutes * 60 + seconds + frames / 75.0
    if len(numbers) == 4:
        hours, minutes, seconds, frames = numbers
        return hours * 3600 + minutes * 60 + seconds + frames / 75.0
    raise ValueError(f"Tiempo CUE inválido: {value!r}")


def parse_cue_text(text: str, *, path: Path | str = "album.cue") -> CueSheet:
    """Parsea un CUE y devuelve álbum, intérprete y pistas con sus tiempos."""
    album = performer = genre = date = comment = ""
    files: list[str] = []
    current_file: str | None = None
    tracks: list[CueTrack] = []
    track_number: int | None = None
    track_title = ""
    track_performer = ""
    track_index00: float | None = None
    track_index01: float | None = None

    def flush() -> None:
        nonlocal track_number, track_title, track_performer, track_index00, track_index01
        if track_number is not None:
            tracks.append(
                CueTrack(
                    number=track_number,
                    title=track_title,
                    performer=track_performer,
                    file=current_file,
                    index00=track_index00,
                    index01=track_index01,
                )
            )
        track_number = None
        track_title = ""
        track_performer = ""
        track_index00 = None
        track_index01 = None

    for raw_line in text.splitlines():
        line = raw_line.strip()
        if not line or line.startswith(";"):
            continue
        upper = line.upper()
        if upper.startswith("FILE "):
            flush()
            value = _quoted_value(line[5:])
            if value:
                current_file = value
                files.append(value)
            continue
        track_match = _TRACK_LINE.match(line)
        if track_match:
            flush()
            track_number = int(track_match.group(1))
            continue
        if upper.startswith("INDEX "):
            index_match = _INDEX_LINE.match(line)
            if index_match and track_number is not None:
                number = int(index_match.group(1))
                seconds = parse_cue_time(index_match.group(2))
                if number == 0:
                    track_index00 = seconds
                elif number == 1:
                    track_index01 = seconds
            continue
        if upper.startswith("TITLE "):
            value = _quoted_value(line[6:])
            if track_number is None:
                album = value
            else:
                track_title = value
            continue
        if upper.startswith("PERFORMER "):
            value = _quoted_value(line[10:])
            if track_number is None:
                performer = value
            else:
                track_performer = value
            continue
        if upper.startswith("REM "):
            rem = line[4:].strip()
            key, _, value = rem.partition(" ")
            value = value.strip().strip('"')
            if key.upper() == "GENRE" and track_number is None:
                genre = value
            elif key.upper() == "DATE" and track_number is None:
                date = value
            elif key.upper() == "COMMENT" and track_number is None:
                comment = value
    flush()
    if not tracks:
        raise ValueError("El archivo CUE no contiene ninguna pista TRACK")
    return CueSheet(
        path=Path(path),
        album=album,
        performer=performer,
        genre=genre,
        date=date,
        comment=comment,
        tracks=tuple(tracks),
        files=tuple(files),
    )


def load_cue(path: Path | str) -> CueSheet:
    """Carga un CUE probando UTF-8 y, si falla, Windows-1252/Latin-1."""
    path = Path(path)
    raw = path.read_bytes()
    text = None
    for encoding in ("utf-8-sig", "cp1252", "latin-1"):
        try:
            text = raw.decode(encoding)
            break
        except UnicodeDecodeError:
            continue
    if text is None:  # pragma: no cover - latin-1 nunca falla
        raise ValueError(f"No se pudo leer el CUE {path}")
    return parse_cue_text(text, path=path)


def _resolve_image(
    sheet: CueSheet,
    cue_path: Path,
    requested: Path | str | None,
    track: CueTrack,
) -> Path:
    if requested is not None:
        return Path(requested).expanduser()
    name = track.file or (sheet.tracks[0].file if sheet.tracks else None)
    if not name and sheet.files:
        name = sheet.files[0]
    if name:
        candidate = Path(name)
        return candidate if candidate.is_absolute() else cue_path.parent / candidate
    for suffix in (".flac", ".wav", ".ape", ".aiff", ".aif"):
        candidate = cue_path.with_suffix(suffix)
        if candidate.is_file():
            return candidate
    candidates = sorted(
        path
        for path in cue_path.parent.iterdir()
        if path.is_file() and path.suffix.lower() in {".flac", ".wav", ".ape", ".aiff", ".aif"}
    )
    if len(candidates) == 1:
        return candidates[0]
    raise ValueError(
        "No se encontró la imagen del álbum. Indica --image o revisa la línea FILE del CUE."
    )


def _external_cover(cue_path: Path, requested: Path | str | None) -> tuple[bytes, str] | None:
    candidates: list[Path] = []
    if requested is not None:
        candidates.append(Path(requested).expanduser())
    for name in ("cover", "folder", "front", "album", cue_path.stem):
        for suffix in (".jpg", ".jpeg", ".png", ".webp"):
            candidates.append(cue_path.parent / f"{name}{suffix}")
    for candidate in candidates:
        if candidate.is_file() and candidate.suffix.lower() in _IMAGE_EXTENSIONS:
            mime = "image/png" if candidate.suffix.lower() == ".png" else "image/jpeg"
            return candidate.read_bytes(), mime
    return None


def _cover_for(
    cue_path: Path,
    image: Path,
    requested: Path | str | None,
) -> tuple[bytes, str] | None:
    embedded = extract_cover(image)
    if embedded is not None:
        return embedded
    return _external_cover(cue_path, requested)


def _track_values(sheet: CueSheet, track: CueTrack, cue_path: Path) -> dict[str, object]:
    full_artist = track.performer or sheet.performer
    album = sheet.album or cue_path.stem
    title = track.title or f"Pista {track.number:02d}"
    values: dict[str, object] = {
        "artist": sanitize_filename(primary_artist(full_artist)),
        "artist_full": sanitize_filename(full_artist),
        "primary_artist": sanitize_filename(primary_artist(full_artist)),
        "featuring": sanitize_filename(featuring_artists(full_artist)),
        "albumartist": sanitize_filename(sheet.performer),
        "album": sanitize_filename(album),
        "title": sanitize_filename(title),
        "track": str(track.number),
        "disc": "",
        "year": sanitize_filename(sheet.date),
        "genre": sanitize_filename(sheet.genre),
        "original": sanitize_filename(cue_path.stem),
    }
    return make_template_values(values)


def _render_destination(
    template: str,
    values: dict[str, object],
    output_dir: Path,
    cue_path: Path,
) -> Path:
    try:
        rendered = format_template(template, values, SPLIT_FIELDS)
    except ValueError:
        rendered = format_template(DEFAULT_SPLIT_TEMPLATE, values, SPLIT_FIELDS)
    parts = [sanitize_filename(part) for part in _PATH_SEPARATORS.split(rendered) if part.strip()]
    parts = [part for part in parts if part]
    if not parts:
        parts = [f"{cue_path.stem}-pista"]
    filename = parts[-1]
    if not filename.lower().endswith(".opus"):
        filename = f"{filename}.opus"
    return output_dir.joinpath(*parts[:-1], filename)


def _unique_destination(destination: Path, used: set[str]) -> Path:
    """Evita que dos pistas del mismo CUE acaben en la misma ruta.

    No se tienen en cuenta los archivos que ya existen en disco: de eso se
    encargan ``overwrite`` y el salto de pistas ya cortadas.
    """
    candidate = destination
    key = str(candidate).casefold()
    counter = 2
    while key in used:
        candidate = destination.with_name(f"{destination.stem} ({counter}){destination.suffix}")
        key = str(candidate).casefold()
        counter += 1
    used.add(key)
    return candidate


def _metadata_args(sheet: CueSheet, track: CueTrack, cue_path: Path) -> list[str]:
    artist = track.performer or sheet.performer
    album = sheet.album or cue_path.stem
    title = track.title or f"Pista {track.number:02d}"
    tags = {
        "title": title,
        "artist": artist,
        "album": album,
        "album_artist": sheet.performer,
        "track": str(track.number),
        "disc": "",
        "date": sheet.date,
        "genre": sheet.genre,
        "comment": sheet.comment,
    }
    arguments: list[str] = []
    for key, value in tags.items():
        if value:
            arguments.extend(["-metadata", f"{key}={value}"])
    return arguments


def build_split_command(
    source: Path | str,
    destination: Path | str,
    *,
    sheet: CueSheet,
    track: CueTrack,
    cue_path: Path,
    start: float,
    duration: float | None,
    bitrate: int,
    ffmpeg: Path | str = "ffmpeg",
) -> list[str]:
    """Comando ffmpeg que corta una pista directamente a Opus."""
    command = [
        str(ffmpeg),
        "-y",
        "-v",
        "error",
        "-nostdin",
        "-ss",
        f"{max(0.0, start):.3f}",
    ]
    if duration is not None:
        command.extend(["-t", f"{max(0.0, duration):.3f}"])
    command.extend(
        [
            "-i",
            str(source),
            "-map",
            "0:a:0",
            "-map_metadata",
            "-1",
            "-c:a",
            "libopus",
            "-b:a",
            f"{bitrate}k",
            "-vbr",
            "on",
            *_metadata_args(sheet, track, cue_path),
            str(destination),
        ]
    )
    return command


def _track_durations(
    sheet: CueSheet,
    track: CueTrack,
    cue_path: Path,
    requested_image: Path | str | None,
) -> tuple[Path, float | None]:
    source = _resolve_image(sheet, cue_path, requested_image, track)
    index = sheet.tracks.index(track)
    start = track.start
    next_start = None
    if index + 1 < len(sheet.tracks):
        next_track = sheet.tracks[index + 1]
        next_source = _resolve_image(sheet, cue_path, requested_image, next_track)
        if next_source == source:
            next_start = next_track.start
    if next_start is not None:
        return source, max(0.0, next_start - start)
    return source, None


def split_cue(
    cue_path: Path | str,
    output_dir: Path | str | None = None,
    *,
    template: str = DEFAULT_SPLIT_TEMPLATE,
    bitrate: int = 128,
    ffmpeg: Path | str = "ffmpeg",
    image_path: Path | str | None = None,
    overwrite: bool = False,
    cover: bool = True,
    dry_run: bool = False,
    should_cancel: object | None = None,
) -> list[SplitResult]:
    """Divide el CUE en pistas Opus sin duplicar la imagen original."""
    cue_path = Path(cue_path)
    sheet = load_cue(cue_path)
    destination_root = (
        Path(output_dir).expanduser()
        if output_dir is not None
        else cue_path.parent / (sanitize_filename(sheet.album) or cue_path.stem)
    )
    used: set[str] = set()
    results: list[SplitResult] = []
    cancel = should_cancel if callable(should_cancel) else None

    for track in sheet.tracks:
        source, duration = _track_durations(sheet, track, cue_path, image_path)
        values = _track_values(sheet, track, cue_path)
        destination = _unique_destination(
            _render_destination(template, values, destination_root, cue_path),
            used,
        )
        result = SplitResult(track=track, destination=destination)
        results.append(result)

        if destination.exists() and not overwrite:
            result.status = "saltada"
            continue
        if cancel is not None and cancel():
            result.status = "cancelada"
            result.error = "cancelado"
            continue
        if dry_run:
            result.status = "simulada"
            continue
        if not source.is_file():
            result.status = "fallida"
            result.error = f"No existe la imagen: {source}"
            continue

        destination.parent.mkdir(parents=True, exist_ok=True)
        temporary = destination.with_name(f"{destination.stem}.part{destination.suffix}")
        command = build_split_command(
            source,
            temporary,
            sheet=sheet,
            track=track,
            cue_path=cue_path,
            start=track.start,
            duration=duration,
            bitrate=bitrate,
            ffmpeg=ffmpeg,
        )
        code, detail, cancelled = run_ffmpeg(command, should_cancel=cancel)
        try:
            if cancelled:
                result.status = "cancelada"
                result.error = "cancelado"
                continue
            if code is None:
                result.status = "fallida"
                result.error = detail
                continue
            if code != 0:
                last_line = detail.splitlines()[-1] if detail else "error desconocido"
                result.status = "fallida"
                result.error = f"ffmpeg falló: {last_line}"
                continue
            os.replace(temporary, destination)
        finally:
            temporary.unlink(missing_ok=True)

        warnings: list[str] = []
        updates = {
            "title": track.title or f"Pista {track.number:02d}",
            "artist": track.performer or sheet.performer,
            "album": sheet.album or cue_path.stem,
            "albumartist": sheet.performer,
            "track": str(track.number),
            "disc": "",
            "year": sheet.date,
            "genre": sheet.genre,
        }
        written = write_tags(destination, updates)
        if written.error:
            warnings.append(written.error)
        if cover:
            cover_data = _cover_for(cue_path, source, image_path)
            if cover_data is not None:
                embed_cover(destination, *cover_data)
        result.status = "dividida"
        result.warnings = warnings
    return results
