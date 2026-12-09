"""Datos técnicos de un archivo de audio y estimación de bitrate."""

from __future__ import annotations

import json
import subprocess
from dataclasses import dataclass
from pathlib import Path

from mutagen import File as MutagenFile

from opusmate.core.convert import find_ffprobe

LOSSLESS_EXTENSIONS: frozenset[str] = frozenset({".flac", ".wav", ".ape", ".aiff", ".aif"})


@dataclass(frozen=True)
class AudioStats:
    """Información técnica mínima para decidir bitrate y comparar archivos."""

    path: Path
    size: int = 0
    duration: float | None = None
    bitrate: int | None = None
    sample_rate: int | None = None
    channels: int | None = None
    lossless: bool = False
    format: str = ""

    @property
    def bitrate_kbps(self) -> int | None:
        return round(self.bitrate / 1000) if self.bitrate else None

    @property
    def effective_bitrate(self) -> int | None:
        """Bitrate en bits/s, estimado por tamaño si el contenedor no lo da."""
        if self.bitrate:
            return self.bitrate
        if self.duration and self.duration > 0 and self.size:
            return round(self.size * 8 / self.duration)
        return None

    @property
    def effective_bitrate_kbps(self) -> int | None:
        bitrate = self.effective_bitrate
        return round(bitrate / 1000) if bitrate else None


def _positive_number(value: object) -> float | None:
    if isinstance(value, (int, float)) and value > 0:
        return float(value)
    return None


def _from_mutagen(path: Path) -> AudioStats:
    size = path.stat().st_size if path.is_file() else 0
    suffix = path.suffix.lower()
    lossless = suffix in LOSSLESS_EXTENSIONS
    duration = sample_rate = channels = bitrate = None
    try:
        audio = MutagenFile(path)
    except Exception:  # noqa: BLE001 - un archivo roto no debe tumbar el escaneo
        audio = None
    if audio is not None and getattr(audio, "info", None) is not None:
        info = audio.info
        duration_value = _positive_number(getattr(info, "length", None))
        if duration_value is not None:
            duration = duration_value
        rate_value = _positive_number(getattr(info, "sample_rate", None))
        if rate_value is not None:
            sample_rate = int(rate_value)
        channels_value = _positive_number(getattr(info, "channels", None))
        if channels_value is not None:
            channels = int(channels_value)
        bitrate_value = _positive_number(getattr(info, "bitrate", None))
        if bitrate_value is not None:
            bitrate = int(bitrate_value)
        if getattr(info, "lossless", False):
            lossless = True
    return AudioStats(
        path=path,
        size=size,
        duration=duration,
        bitrate=bitrate,
        sample_rate=sample_rate,
        channels=channels,
        lossless=lossless,
        format=suffix.lstrip("."),
    )


def _from_ffprobe(path: Path) -> AudioStats | None:
    ffprobe = find_ffprobe()
    if ffprobe is None:
        return None
    command = [
        str(ffprobe),
        "-v",
        "error",
        "-show_entries",
        "format=bit_rate,duration,format_name:stream=codec_type,bit_rate,sample_rate,channels",
        "-of",
        "json",
        str(path),
    ]
    try:
        process = subprocess.run(
            command,
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
            timeout=30,
        )
    except (OSError, subprocess.SubprocessError):
        return None
    if process.returncode != 0:
        return None
    try:
        payload = json.loads(process.stdout)
    except json.JSONDecodeError:
        return None

    streams = [
        stream for stream in payload.get("streams", []) if stream.get("codec_type") == "audio"
    ]
    stream = streams[0] if streams else {}
    format_data = payload.get("format", {})
    duration = _positive_number(format_data.get("duration"))
    bitrate = _positive_number(stream.get("bit_rate")) or _positive_number(
        format_data.get("bit_rate")
    )
    sample_rate = _positive_number(stream.get("sample_rate"))
    channels = _positive_number(stream.get("channels"))
    format_name = str(format_data.get("format_name") or "")
    suffix = path.suffix.lower()
    lossless = suffix in LOSSLESS_EXTENSIONS or "flac" in format_name or "wav" in format_name
    return AudioStats(
        path=path,
        size=path.stat().st_size if path.is_file() else 0,
        duration=duration,
        bitrate=int(bitrate) if bitrate is not None else None,
        sample_rate=int(sample_rate) if sample_rate is not None else None,
        channels=int(channels) if channels is not None else None,
        lossless=lossless,
        format=suffix.lstrip("."),
    )


def probe_audio(path: Path | str) -> AudioStats:
    """Lee tamaño, duración, bitrate y si es sin pérdida.

    Usa ``mutagen`` (ya es dependencia) y recurre a ``ffprobe`` cuando falta el
    bitrate o la duración. Nunca lanza: un archivo roto devuelve lo que sepa.
    """
    path = Path(path)
    stats = _from_mutagen(path)
    if (stats.bitrate is None or stats.duration is None) and path.is_file():
        probed = _from_ffprobe(path)
        if probed is not None:
            stats = AudioStats(
                path=path,
                size=stats.size or probed.size,
                duration=stats.duration if stats.duration is not None else probed.duration,
                bitrate=stats.bitrate if stats.bitrate is not None else probed.bitrate,
                sample_rate=stats.sample_rate or probed.sample_rate,
                channels=stats.channels or probed.channels,
                lossless=stats.lossless or probed.lossless,
                format=stats.format or probed.format,
            )
    return stats


def source_bitrate_kbps(path: Path | str) -> int | None:
    """Bitrate del original en kbps (redondeado), o ``None`` si no se sabe."""
    return probe_audio(path).effective_bitrate_kbps
