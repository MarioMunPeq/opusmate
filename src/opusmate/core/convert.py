"""Comprobación de herramientas y conversión con ffmpeg."""

from __future__ import annotations

import os
import shutil
import subprocess
from dataclasses import dataclass
from pathlib import Path

from opusmate.core.files import AUDIO_EXTENSIONS

FFMPEG_HELP = (
    "Instala ffmpeg y asegúrate de que está en el PATH. "
    "En Windows puedes usar: winget install Gyan.FFmpeg"
)


@dataclass(frozen=True)
class ToolInfo:
    """Estado de una herramienta externa."""

    name: str
    path: Path | None
    version: str | None = None
    message: str = ""

    @property
    def found(self) -> bool:
        return self.path is not None


@dataclass(frozen=True)
class ConversionResult:
    """Resultado de convertir un archivo."""

    success: bool
    error: str | None = None
    used_cover: bool = False


def _run_version(executable: Path, flag: str = "-version") -> str | None:
    try:
        process = subprocess.run(
            [str(executable), flag],
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
            timeout=10,
        )
    except (OSError, subprocess.SubprocessError):
        return None
    if process.returncode != 0:
        return None
    first_line = (process.stdout or process.stderr).splitlines()
    return first_line[0].strip() if first_line else None


def find_ffmpeg() -> Path | None:
    """Busca ``ffmpeg`` en el PATH."""
    executable = shutil.which("ffmpeg")
    return Path(executable) if executable else None


def check_ffmpeg() -> ToolInfo:
    """Comprueba ffmpeg y devuelve un mensaje útil si no está."""
    executable = find_ffmpeg()
    if executable is None:
        return ToolInfo(
            name="ffmpeg",
            path=None,
            message=f"No encuentro ffmpeg en el PATH. {FFMPEG_HELP}",
        )
    return ToolInfo(
        name="ffmpeg",
        path=executable,
        version=_run_version(executable),
        message=f"ffmpeg encontrado en {executable}",
    )


def require_ffmpeg() -> Path:
    """Devuelve la ruta de ffmpeg o lanza un error explicativo."""
    info = check_ffmpeg()
    if info.path is None:
        raise RuntimeError(info.message)
    return info.path


def convert_file(
    source: Path,
    destination: Path,
    bitrate: int,
    *,
    ffmpeg: Path | str = "ffmpeg",
) -> ConversionResult:
    """Convierte ``source`` a Opus en ``destination``.

    Primero intenta copiar la carátula (si existe) y, si ffmpeg falla, reintenta
    sin vídeo. Escribe en un archivo temporal para no dejar salidas a medias.
    """
    if source.suffix.lower() not in AUDIO_EXTENSIONS:
        return ConversionResult(False, error=f"extensión no soportada: {source.suffix}")

    destination.parent.mkdir(parents=True, exist_ok=True)
    temporary = destination.with_name(f"{destination.stem}.part{destination.suffix}")

    base = [
        str(ffmpeg),
        "-y",
        "-loglevel",
        "error",
        "-i",
        str(source),
        "-map",
        "0:a",
        "-map_metadata",
        "0",
    ]
    codec = ["-c:a", "libopus", "-b:a", f"{bitrate}k", "-vbr", "on"]
    attempts = [
        (["-map", "0:v?", "-c:v", "copy"], True),
        ([], False),
    ]

    last_error = ""
    try:
        for extra, used_cover in attempts:
            command = [*base, *extra, *codec, str(temporary)]
            try:
                process = subprocess.run(
                    command,
                    capture_output=True,
                    text=True,
                    encoding="utf-8",
                    errors="replace",
                )
            except FileNotFoundError:
                return ConversionResult(False, error="No se encontró el ejecutable de ffmpeg")
            except OSError as exc:
                return ConversionResult(False, error=f"No se pudo ejecutar ffmpeg: {exc}")

            if process.returncode == 0:
                os.replace(temporary, destination)
                return ConversionResult(True, used_cover=used_cover)

            last_error = (process.stderr or "").strip()

        # Última línea del error de ffmpeg: suele ser la más informativa.
        detail = last_error.splitlines()[-1] if last_error else "error desconocido"
        return ConversionResult(False, error=f"ffmpeg falló: {detail}")
    finally:
        temporary.unlink(missing_ok=True)
