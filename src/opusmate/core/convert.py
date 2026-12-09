"""Comprobación de herramientas y conversión con ffmpeg."""

from __future__ import annotations

import os
import shutil
import subprocess
from collections.abc import Callable
from dataclasses import dataclass
from pathlib import Path

from opusmate.core.files import AUDIO_EXTENSIONS
from opusmate.core.formats import OPUS, OutputFormat
from opusmate.core.tools import find_bundled_tool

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
    cancelled: bool = False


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
    """Busca primero ffmpeg empaquetado y luego en el PATH."""
    bundled = find_bundled_tool("ffmpeg")
    if bundled is not None:
        return bundled
    executable = shutil.which("ffmpeg")
    return Path(executable) if executable else None


def find_ffprobe() -> Path | None:
    """Busca primero ffprobe empaquetado y luego en el PATH."""
    bundled = find_bundled_tool("ffprobe")
    if bundled is not None:
        return bundled
    executable = shutil.which("ffprobe")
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


def _run_ffmpeg(
    command: list[str],
    *,
    should_cancel: Callable[[], bool] | None = None,
) -> tuple[int | None, str, bool]:
    """Ejecuta ffmpeg y devuelve ``(código, error, cancelado)``.

    ``código`` es ``None`` si no se pudo lanzar el proceso. Se consulta
    ``should_cancel`` periódicamente para poder matar ffmpeg desde la GUI.
    """
    try:
        process = subprocess.Popen(
            command,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            encoding="utf-8",
            errors="replace",
        )
    except FileNotFoundError:
        return None, "No se encontró el ejecutable de ffmpeg", False
    except OSError as exc:
        return None, f"No se pudo ejecutar ffmpeg: {exc}", False

    while True:
        try:
            _, stderr = process.communicate(timeout=0.2)
            return process.returncode, (stderr or "").strip(), False
        except subprocess.TimeoutExpired:
            if should_cancel is not None and should_cancel():
                process.kill()
                process.communicate()
                return None, "cancelado", True


def run_ffmpeg(
    command: list[str],
    *,
    should_cancel: Callable[[], bool] | None = None,
) -> tuple[int | None, str, bool]:
    """Versión pública de :func:`_run_ffmpeg` para otros módulos del núcleo."""
    return _run_ffmpeg(command, should_cancel=should_cancel)


def convert_file(
    source: Path,
    destination: Path,
    bitrate: int,
    *,
    ffmpeg: Path | str = "ffmpeg",
    output_format: OutputFormat = OPUS,
    should_cancel: Callable[[], bool] | None = None,
) -> ConversionResult:
    """Convierte ``source`` al formato de salida en ``destination``.

    Primero intenta copiar la carátula (si existe) y, si ffmpeg falla, reintenta
    sin vídeo. Escribe en un archivo temporal para no dejar salidas a medias.
    ``should_cancel`` permite abortar la conversión en curso.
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
    codec = output_format.codec_args(bitrate)
    attempts = [
        (["-map", "0:v?", "-c:v", "copy"], True),
        ([], False),
    ]

    last_error = ""
    try:
        for extra, used_cover in attempts:
            command = [*base, *extra, *codec, str(temporary)]
            code, detail, was_cancelled = _run_ffmpeg(command, should_cancel=should_cancel)
            if was_cancelled:
                return ConversionResult(False, error="cancelado", cancelled=True)
            if code is None:
                return ConversionResult(False, error=detail)
            if code == 0:
                os.replace(temporary, destination)
                return ConversionResult(True, used_cover=used_cover)

            last_error = detail

        # Última línea del error de ffmpeg: suele ser la más informativa.
        detail = last_error.splitlines()[-1] if last_error else "error desconocido"
        return ConversionResult(False, error=f"ffmpeg falló: {detail}")
    finally:
        temporary.unlink(missing_ok=True)
