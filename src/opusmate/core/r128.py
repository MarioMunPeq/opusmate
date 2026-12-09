"""Normalización R128 para Opus: medida con ffmpeg y gain en OpusHead.

La ganancia se suma al campo ``output gain`` Q7.8 de la cabecera OpusHead. El
paquete de cabecera conserva su tamaño; Mutagen recalcula el CRC de su página Ogg.
"""

from __future__ import annotations

import math
import re
import struct
import subprocess
from dataclasses import dataclass, field
from pathlib import Path

from mutagen.ogg import OggPage

from opusmate.core.replaygain import DEFAULT_TARGET_LUFS, validate_target_lufs

R128_TRACK_GAIN = "R128_TRACK_GAIN"
R128_ALBUM_GAIN = "R128_ALBUM_GAIN"
RECOMMENDED_TARGETS: tuple[float, ...] = (-23.0, -18.0, -16.0)

_LUFS_PATTERN = re.compile(r"\bI:\s*(-?(?:\d+(?:\.\d+)?|inf))\s*LUFS", re.IGNORECASE)
_PEAK_PATTERN = re.compile(
    r"\bPeak:\s*(-?(?:\d+(?:\.\d+)?|inf))\s*dBFS",
    re.IGNORECASE,
)


@dataclass(frozen=True)
class LoudnessMeasurement:
    """Volumen integrado (y pico real si ffmpeg lo devuelve)."""

    lufs: float | None = None
    true_peak: float | None = None
    error: str | None = None


@dataclass
class R128Result:
    """Resultado de normalizar un archivo Opus con R128."""

    path: Path
    success: bool
    target_lufs: float
    measured_lufs: float | None = None
    gain_db: float | None = None
    tag_value: int | None = None
    output_gain_q7_8: int | None = None
    dry_run: bool = False
    error: str | None = None
    warnings: list[str] = field(default_factory=list)


def _number(value: str) -> float | None:
    lowered = value.strip().lower()
    if lowered in {"inf", "+inf", "-inf", "nan"}:
        return None
    try:
        result = float(value)
    except ValueError:
        return None
    return result if math.isfinite(result) else None


def parse_loudness(output: str) -> LoudnessMeasurement:
    """Extrae LUFS integrados y pico real del resumen de ``ebur128``."""
    lufs_match = _LUFS_PATTERN.search(output)
    peak_match = _PEAK_PATTERN.search(output)
    lufs = _number(lufs_match.group(1)) if lufs_match else None
    peak = _number(peak_match.group(1)) if peak_match else None
    if lufs_match is None:
        return LoudnessMeasurement(error="ffmpeg no devolvió el volumen integrado")
    if lufs is None:
        return LoudnessMeasurement(error="el audio es silencioso o no se pudo medir")
    return LoudnessMeasurement(lufs=lufs, true_peak=peak)


def measure_loudness(
    path: Path | str,
    ffmpeg: Path | str = "ffmpeg",
    *,
    timeout: float = 600.0,
) -> LoudnessMeasurement:
    """Mide el volumen integrado de un archivo con el filtro ``ebur128``."""
    command = [
        str(ffmpeg),
        "-hide_banner",
        "-nostats",
        "-i",
        str(path),
        "-af",
        "ebur128=peak=true:framelog=quiet",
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
            timeout=timeout,
        )
    except (OSError, subprocess.SubprocessError) as exc:
        return LoudnessMeasurement(error=f"No se pudo medir el volumen: {exc}")
    if process.returncode != 0:
        detail = (process.stderr or process.stdout or "").strip()
        last_line = detail.splitlines()[-1] if detail else "error desconocido"
        return LoudnessMeasurement(error=f"ffmpeg ebur128 falló: {last_line}")
    return parse_loudness(f"{process.stderr}\n{process.stdout}")


def gain_to_q7_8(gain_db: float) -> int:
    """Convierte una ganancia en dB al entero Q7.8 que usa R128."""
    value = round(gain_db * 256)
    return max(-32768, min(32767, value))


def q7_8_to_gain(value: int) -> float:
    """Convierte un entero Q7.8 de R128 a dB."""
    return value / 256.0


def compute_gain_db(measured_lufs: float, target_lufs: float = DEFAULT_TARGET_LUFS) -> float:
    """Ganancia necesaria para llevar la pista al objetivo LUFS."""
    return target_lufs - measured_lufs


def _write_opus_header_gain(path: Path, gain_q7_8: int) -> tuple[int, bool]:
    with path.open("r+b") as stream:
        while True:
            page = OggPage(stream)
            if page.packets and page.packets[0].startswith(b"OpusHead"):
                break

        if not page.first or len(page.packets[0]) < 19:
            raise ValueError("la cabecera OpusHead no es válida")

        header = bytearray(page.packets[0])
        current_gain = struct.unpack_from("<h", header, 16)[0]
        requested_gain = current_gain + gain_q7_8
        applied_gain = max(-32768, min(32767, requested_gain))
        struct.pack_into("<h", header, 16, applied_gain)
        page.packets[0] = bytes(header)

        encoded_page = page.write()
        if len(encoded_page) != page.size:
            raise ValueError("no se pudo conservar el tamaño de la página Ogg")
        stream.seek(page.offset)
        stream.write(encoded_page)

    return applied_gain, applied_gain != requested_gain


def write_r128_gain(
    path: Path | str,
    gain_db: float,
    *,
    album_gain_db: float | None = None,
    dry_run: bool = False,
) -> R128Result:
    """Añade la ganancia Q7.8 al ``output gain`` de la cabecera OpusHead."""
    path = Path(path)
    result = R128Result(
        path=path,
        success=True,
        target_lufs=DEFAULT_TARGET_LUFS,
        gain_db=gain_db,
        tag_value=gain_to_q7_8(gain_db),
        dry_run=dry_run,
    )
    if album_gain_db is not None:
        result.success = False
        result.error = (
            "OpusHead solo admite una ganancia por pista; no se aplicó la ganancia de álbum."
        )
        return result
    if dry_run:
        return result
    try:
        result.output_gain_q7_8, clamped = _write_opus_header_gain(path, result.tag_value)
        if clamped:
            result.warnings.append("La ganancia de OpusHead alcanzó el límite Q7.8.")
    except Exception as exc:  # noqa: BLE001 - mutagen lanza errores variados
        result.success = False
        result.error = f"No se pudo escribir la ganancia R128 en OpusHead: {exc}"
    return result


def normalize_opus_file(
    path: Path | str,
    ffmpeg: Path | str = "ffmpeg",
    *,
    target_lufs: float = DEFAULT_TARGET_LUFS,
    dry_run: bool = False,
) -> R128Result:
    """Mide y aplica R128 a un único archivo Opus."""
    path = Path(path)
    validate_target_lufs(target_lufs)
    measurement = measure_loudness(path, ffmpeg)
    result = R128Result(path=path, success=False, target_lufs=target_lufs, dry_run=dry_run)
    if measurement.lufs is None:
        result.error = measurement.error or "no se pudo medir el volumen"
        return result

    gain_db = compute_gain_db(measurement.lufs, target_lufs)
    result.measured_lufs = measurement.lufs
    result.gain_db = gain_db
    result.tag_value = gain_to_q7_8(gain_db)
    if not dry_run:
        written = write_r128_gain(path, gain_db, dry_run=False)
        if not written.success:
            result.error = written.error
            return result
        result.output_gain_q7_8 = written.output_gain_q7_8
        result.warnings.extend(written.warnings)
    result.success = True
    return result


def normalize_opus_files(
    paths: list[Path | str],
    ffmpeg: Path | str = "ffmpeg",
    *,
    target_lufs: float = DEFAULT_TARGET_LUFS,
    dry_run: bool = False,
) -> list[R128Result]:
    """Normaliza una lista de archivos Opus con R128."""
    return [
        normalize_opus_file(path, ffmpeg, target_lufs=target_lufs, dry_run=dry_run)
        for path in paths
    ]
