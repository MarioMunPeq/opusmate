"""Análisis de archivos de audio y detección de archivos corruptos."""

from __future__ import annotations

import math
import subprocess
from dataclasses import dataclass
from pathlib import Path

from opusmate.core.convert import find_ffprobe
from opusmate.core.tags import TrackMetadata, read_metadata


@dataclass(frozen=True)
class ScanEntry:
    """Información de un archivo durante el escaneo."""

    path: Path
    metadata: TrackMetadata
    duration: float | None
    status: str
    error: str | None = None


def _last_error(process: subprocess.CompletedProcess[str]) -> str:
    detail = (process.stderr or process.stdout or "").strip()
    return detail.splitlines()[-1] if detail else "error desconocido"


def probe_duration(path: Path, ffprobe: Path | str) -> float | None:
    """Duración en segundos usando ffprobe, si está disponible."""
    command = [
        str(ffprobe),
        "-v",
        "error",
        "-show_entries",
        "format=duration",
        "-of",
        "default=noprint_wrappers=1:nokey=1",
        str(path),
    ]
    try:
        process = subprocess.run(
            command,
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
        )
    except (OSError, subprocess.SubprocessError):
        return None
    if process.returncode != 0:
        return None
    try:
        duration = float(process.stdout.strip())
    except ValueError:
        return None
    return duration if math.isfinite(duration) and duration >= 0 else None


def validate_audio(
    path: Path,
    ffmpeg: Path | str,
    *,
    deep: bool = True,
) -> tuple[bool, str | None]:
    """Comprueba que ffmpeg puede leer (y opcionalmente decodificar) el archivo.

    ``deep=True`` decodifica el archivo completo, que es la forma fiable de
    detectar corrupción; tarda más en archivos grandes. ``deep=False`` solo
    pregunta a ffprobe por el formato, sin decodificar.
    """
    if not deep:
        ffprobe = find_ffprobe()
        if ffprobe is None:
            return False, "ffprobe no está disponible para el análisis rápido"
        command = [
            str(ffprobe),
            "-v",
            "error",
            "-show_entries",
            "format=duration",
            "-of",
            "default=noprint_wrappers=1:nokey=1",
            str(path),
        ]
    else:
        command = [
            str(ffmpeg),
            "-v",
            "error",
            "-i",
            str(path),
            "-f",
            "null",
            "-",
        ]

    try:
        process = subprocess.run(
            command,
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
        )
    except FileNotFoundError:
        return False, "No se encontró el ejecutable de ffmpeg/ffprobe"
    except OSError as exc:
        return False, f"No se pudo ejecutar ffmpeg/ffprobe: {exc}"

    if process.returncode != 0:
        return False, _last_error(process)
    return True, None


def scan_audio(
    paths: list[Path],
    ffmpeg: Path | str,
    *,
    deep: bool = True,
) -> list[ScanEntry]:
    """Analiza los archivos y devuelve metadatos, duración y estado."""
    ffprobe = find_ffprobe()
    entries: list[ScanEntry] = []
    for path in paths:
        duration = probe_duration(path, ffprobe) if ffprobe else None
        valid, error = validate_audio(path, ffmpeg, deep=deep)
        entries.append(
            ScanEntry(
                path=path,
                metadata=read_metadata(path),
                duration=duration,
                status="ok" if valid else "corrupto",
                error=error,
            )
        )
    return entries
