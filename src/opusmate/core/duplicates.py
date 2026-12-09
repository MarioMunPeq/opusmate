"""Detección de archivos duplicados y propuesta de cuál conservar."""

from __future__ import annotations

import hashlib
import json
import re
import shutil
import subprocess
import unicodedata
from collections.abc import Callable, Sequence
from dataclasses import dataclass, field
from pathlib import Path

from mutagen import File as MutagenFile

from opusmate.core.metatags import first_value, read_tags


@dataclass
class AudioInfo:
    """Datos que se usan para comparar archivos."""

    path: Path
    artist: str = ""
    title: str = ""
    album: str = ""
    duration: float | None = None
    bitrate: int | None = None
    size: int = 0
    lossless: bool = False
    format: str = ""

    @property
    def label(self) -> str:
        tags = " - ".join(part for part in (self.artist, self.title) if part)
        return tags or self.path.name


@dataclass
class DuplicateGroup:
    """Conjunto de archivos que se consideran el mismo audio."""

    key: str
    files: list[AudioInfo] = field(default_factory=list)

    @property
    def keeper(self) -> AudioInfo:
        return max(self.files, key=rank_quality)

    @property
    def duplicates(self) -> list[AudioInfo]:
        keeper = self.keeper
        return [item for item in self.files if item is not keeper]


@dataclass
class MoveResult:
    """Resultado de mover un duplicado."""

    path: Path
    destination: Path | None = None
    error: str | None = None


def normalize_key(value: str) -> str:
    """Normaliza un texto para compararlo (sin acentos ni puntuación)."""
    decomposed = unicodedata.normalize("NFKD", value)
    ascii_text = decomposed.encode("ascii", "ignore").decode("ascii")
    return re.sub(r"[^a-z0-9]+", " ", ascii_text.casefold()).strip()


def inspect_audio(path: Path | str, *, duration: float | None = None) -> AudioInfo:
    """Lee tags y datos técnicos de un archivo para poder compararlo."""
    path = Path(path)
    tags = read_tags(path)
    info = AudioInfo(
        path=path,
        artist=first_value(tags, "artist"),
        title=first_value(tags, "title"),
        album=first_value(tags, "album"),
        duration=duration,
        size=path.stat().st_size if path.is_file() else 0,
        lossless=path.suffix.lower() in {".flac", ".wav"},
        format=path.suffix.lower().lstrip("."),
    )
    try:
        audio = MutagenFile(path)
    except Exception:  # noqa: BLE001 - un archivo roto no debe detener el análisis
        audio = None
    if audio is not None and getattr(audio, "info", None) is not None:
        audio_info = audio.info
        length = getattr(audio_info, "length", None)
        if info.duration is None and isinstance(length, (int, float)):
            info.duration = float(length)
        bitrate = getattr(audio_info, "bitrate", None)
        if isinstance(bitrate, (int, float)) and bitrate > 0:
            info.bitrate = int(bitrate)
        if getattr(audio_info, "lossless", False):
            info.lossless = True
    return info


def rank_quality(info: AudioInfo) -> tuple[int, int, int]:
    """Orden de calidad: sin pérdida > bitrate > tamaño."""
    return (1 if info.lossless else 0, info.bitrate or 0, info.size)


def file_sha256(path: Path | str, chunk_size: int = 1024 * 1024) -> str:
    """Hash del contenido completo del archivo."""
    digest = hashlib.sha256()
    with Path(path).open("rb") as handle:
        while chunk := handle.read(chunk_size):
            digest.update(chunk)
    return digest.hexdigest()


def chromaprint_fingerprint(
    path: Path | str,
    *,
    fpcalc: Path | str | None = None,
    timeout: float = 120.0,
) -> tuple[str, ...]:
    """Huella de audio con ``fpcalc`` (chromaprint), si está instalado."""
    executable = str(fpcalc) if fpcalc else shutil.which("fpcalc")
    if executable is None:
        raise RuntimeError(
            "Para comparar por huella instala chromaprint (fpcalc) y ponlo en el PATH"
        )
    try:
        process = subprocess.run(
            [executable, "-json", str(path)],
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
            timeout=timeout,
        )
    except (OSError, subprocess.SubprocessError) as exc:
        raise RuntimeError(f"No se pudo ejecutar fpcalc: {exc}") from exc
    if process.returncode != 0:
        detail = (process.stderr or process.stdout or "").strip()
        raise RuntimeError(f"fpcalc falló: {detail or 'error desconocido'}")
    try:
        payload = json.loads(process.stdout)
    except json.JSONDecodeError as exc:
        raise RuntimeError("fpcalc devolvió una respuesta que no es JSON") from exc
    fingerprint = payload.get("fingerprint") or []
    # ``fpcalc -json`` puede devolver una cadena comprimida o una lista de
    # enteros (según la versión y ``-raw``). Para agrupar basta con conservar
    # los valores tal cual vienen.
    if isinstance(fingerprint, str):
        return tuple(part for part in fingerprint.split(",") if part)
    return tuple(str(item) for item in fingerprint)


def _group_by_tags(infos: list[AudioInfo]) -> dict[str, list[AudioInfo]]:
    groups: dict[str, list[AudioInfo]] = {}
    for info in infos:
        artist = normalize_key(info.artist)
        title = normalize_key(info.title)
        if not artist and not title:
            continue
        groups.setdefault(f"{artist}|{title}", []).append(info)
    return groups


def _group_by_name(infos: list[AudioInfo]) -> dict[str, list[AudioInfo]]:
    groups: dict[str, list[AudioInfo]] = {}
    for info in infos:
        key = normalize_key(info.path.stem)
        if key:
            groups.setdefault(key, []).append(info)
    return groups


def _group_by_duration(
    infos: list[AudioInfo],
    tolerance: float,
) -> dict[str, list[AudioInfo]]:
    groups: list[list[AudioInfo]] = []
    for info in sorted(
        (item for item in infos if item.duration is not None),
        key=lambda item: item.duration or 0.0,
    ):
        duration = info.duration or 0.0
        for group in groups:
            reference = group[0].duration or 0.0
            if abs(reference - duration) <= tolerance:
                group.append(info)
                break
        else:
            groups.append([info])
    return {f"duración ~{group[0].duration or 0.0:.1f}s": group for group in groups}


def _group_by_hash(
    infos: list[AudioInfo],
    hash_func: Callable[[Path], str],
) -> dict[str, list[AudioInfo]]:
    groups: dict[str, list[AudioInfo]] = {}
    for info in infos:
        try:
            digest = hash_func(info.path)
        except OSError:
            continue
        groups.setdefault(digest, []).append(info)
    return groups


def _group_by_fingerprint(
    infos: list[AudioInfo],
    fingerprint_func: Callable[[Path], Sequence[object]],
) -> dict[str, list[AudioInfo]]:
    groups: dict[str, list[AudioInfo]] = {}
    for info in infos:
        try:
            fingerprint = tuple(fingerprint_func(info.path))
        except (OSError, RuntimeError):
            continue
        groups.setdefault(repr(fingerprint), []).append(info)
    return groups


def group_duplicates(
    infos: Sequence[AudioInfo],
    *,
    by: str = "tags",
    duration_tolerance: float = 2.0,
    hash_func: Callable[[Path], str] | None = None,
    fingerprint_func: Callable[[Path], Sequence[object]] | None = None,
) -> list[DuplicateGroup]:
    """Agrupa archivos por tags, nombre, duración, hash o huella."""
    method = by.strip().lower()
    files = list(infos)
    if method == "tags":
        grouped = _group_by_tags(files)
    elif method == "name":
        grouped = _group_by_name(files)
    elif method == "duration":
        grouped = _group_by_duration(files, duration_tolerance)
    elif method == "hash":
        grouped = _group_by_hash(files, hash_func or file_sha256)
    elif method == "fingerprint":
        if fingerprint_func is None and shutil.which("fpcalc") is None:
            raise RuntimeError(
                "Para comparar por huella instala chromaprint (fpcalc) y ponlo en el PATH"
            )
        grouped = _group_by_fingerprint(files, fingerprint_func or chromaprint_fingerprint)
    else:
        raise ValueError("Método desconocido. Usa: tags, name, duration, hash o fingerprint")

    groups = [
        DuplicateGroup(key=key, files=items) for key, items in grouped.items() if len(items) > 1
    ]
    return sorted(groups, key=lambda group: group.key)


def _unique_destination(directory: Path, name: str) -> Path:
    destination = directory / name
    counter = 2
    while destination.exists():
        destination = directory / f"{Path(name).stem} ({counter}){Path(name).suffix}"
        counter += 1
    return destination


def _send_to_trash(path: Path) -> None:
    try:
        from send2trash import send2trash
    except ImportError as exc:  # pragma: no cover - depende del entorno
        raise RuntimeError(
            "Para usar la papelera instala send2trash con: pip install send2trash"
        ) from exc
    send2trash(str(path))


def move_duplicates(
    groups: Sequence[DuplicateGroup],
    destination: Path | str,
    *,
    dry_run: bool = False,
    trash: bool = False,
) -> list[MoveResult]:
    """Mueve los duplicados (nunca el mejor) a una carpeta o a la papelera."""
    directory = Path(destination).expanduser()
    results: list[MoveResult] = []
    for group in groups:
        for duplicate in group.duplicates:
            if trash:
                if not dry_run:
                    try:
                        _send_to_trash(duplicate.path)
                    except (OSError, RuntimeError) as exc:
                        results.append(MoveResult(path=duplicate.path, error=str(exc)))
                        continue
                results.append(MoveResult(path=duplicate.path))
                continue

            target = _unique_destination(directory, duplicate.path.name)
            if not dry_run:
                try:
                    directory.mkdir(parents=True, exist_ok=True)
                    shutil.move(str(duplicate.path), str(target))
                except OSError as exc:
                    results.append(MoveResult(path=duplicate.path, error=str(exc)))
                    continue
            results.append(MoveResult(path=duplicate.path, destination=target))
    return results
