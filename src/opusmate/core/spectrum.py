"""Análisis espectral para detectar falsos archivos sin pérdida.

Un FLAC/WAV creado a partir de un MP3 conserva el corte de frecuencias del
códec con pérdida. Este módulo decodifica una muestra corta con ffmpeg, calcula
su espectro medio con una FFT propia (sin dependencias extra) y avisa cuando la
energía por encima de 16 kHz es prácticamente inexistente.
"""

from __future__ import annotations

import math
import subprocess
from array import array
from dataclasses import dataclass
from pathlib import Path

LOSSY_SOURCE_EXTENSIONS: frozenset[str] = frozenset({".flac", ".wav", ".ape", ".aiff", ".aif"})
DEFAULT_SAMPLE_RATE = 44100
DEFAULT_FRAME_SIZE = 4096
HIGH_FREQUENCY_HZ = 16000.0
CUTOFF_RATIO = 0.43
HIGH_ENERGY_DB = -45.0
DEAD_HIGH_ENERGY_DB = -70.0


@dataclass(frozen=True)
class SpectrumAnalysis:
    """Resultado del análisis espectral de una muestra de audio."""

    sample_rate: int
    cutoff_hz: float | None = None
    high_ratio_db: float | None = None
    suspicious: bool = False
    reason: str = ""
    error: str | None = None


def _fft(values: list[complex]) -> list[complex]:
    """FFT radix-2 iterativa; ``len(values)`` debe ser potencia de 2."""
    size = len(values)
    j = 0
    for index in range(1, size):
        bit = size >> 1
        while j & bit:
            j ^= bit
            bit >>= 1
        j ^= bit
        if index < j:
            values[index], values[j] = values[j], values[index]

    length = 2
    while length <= size:
        angle = -2.0 * math.pi / length
        step = complex(math.cos(angle), math.sin(angle))
        half = length // 2
        for start in range(0, size, length):
            factor = complex(1.0, 0.0)
            for offset in range(start, start + half):
                even = values[offset]
                odd = values[offset + half] * factor
                values[offset] = even + odd
                values[offset + half] = even - odd
                factor *= step
        length <<= 1
    return values


def _samples_from_pcm(pcm: bytes) -> list[float]:
    values = array("h")
    values.frombytes(pcm[: len(pcm) - (len(pcm) % 2)])
    if values.itemsize != 2:  # pragma: no cover - array('h') siempre es 2 bytes
        return []
    if values and array("h", [1]).tobytes() != (1).to_bytes(2, "little"):
        values.byteswap()
    return [float(value) / 32768.0 for value in values]


def average_power_spectrum(
    pcm: bytes,
    sample_rate: int,
    *,
    frame_size: int = DEFAULT_FRAME_SIZE,
) -> list[float]:
    """Espectro de potencia medio (mitad positiva) de una señal PCM s16le mono."""
    samples = _samples_from_pcm(pcm)
    if not samples:
        return []
    while frame_size > 2 and frame_size > len(samples):
        frame_size //= 2
    if frame_size < 32:
        return []

    window = [
        0.5 - 0.5 * math.cos(2.0 * math.pi * index / (frame_size - 1))
        for index in range(frame_size)
    ]
    power = [0.0] * (frame_size // 2 + 1)
    frames = 0
    for start in range(0, len(samples) - frame_size + 1, frame_size):
        chunk = [
            complex(samples[start + index] * window[index], 0.0) for index in range(frame_size)
        ]
        spectrum = _fft(chunk)
        for index in range(len(power)):
            magnitude = abs(spectrum[index])
            power[index] += magnitude * magnitude
        frames += 1
    if not frames:
        return []
    return [value / frames for value in power]


def analyze_pcm(
    pcm: bytes,
    sample_rate: int = DEFAULT_SAMPLE_RATE,
    *,
    frame_size: int = DEFAULT_FRAME_SIZE,
) -> SpectrumAnalysis:
    """Analiza PCM s16le mono y decide si el corte parece de un códec con pérdida."""
    power = average_power_spectrum(pcm, sample_rate, frame_size=frame_size)
    if not power:
        return SpectrumAnalysis(sample_rate=sample_rate, error="muestra de audio vacía")

    nyquist = sample_rate / 2.0
    bin_width = sample_rate / frame_size
    max_power = max(power[1:], default=0.0)
    if max_power <= 0:
        return SpectrumAnalysis(sample_rate=sample_rate, error="audio en silencio")

    # Suavizado ligero para que un pico aislado no alargue el corte.
    smoothed = [
        sum(power[max(0, index - 4) : index + 5]) / len(power[max(0, index - 4) : index + 5])
        for index in range(len(power))
    ]
    threshold = max_power * (10.0 ** (-50.0 / 10.0))
    cutoff = None
    for index in range(len(smoothed) - 1, 0, -1):
        frequency = index * bin_width
        if frequency > nyquist:
            break
        if smoothed[index] >= threshold:
            cutoff = frequency
            break

    total = sum(value for index, value in enumerate(power) if index * bin_width >= 100.0)
    high = sum(value for index, value in enumerate(power) if index * bin_width >= HIGH_FREQUENCY_HZ)
    high_ratio_db = 10.0 * math.log10(high / total) if high > 0 and total > 0 else -120.0

    suspicious = False
    if total > 0:
        low_cutoff = cutoff is not None and cutoff < nyquist * CUTOFF_RATIO
        suspicious = (low_cutoff and high_ratio_db < HIGH_ENERGY_DB) or (
            high_ratio_db < DEAD_HIGH_ENERGY_DB
        )

    if suspicious:
        cutoff_text = f"{cutoff / 1000:.1f} kHz" if cutoff else "muy baja"
        reason = (
            f"corte espectral en ~{cutoff_text} y apenas hay energía por encima de "
            f"{HIGH_FREQUENCY_HZ / 1000:.0f} kHz (posible origen MP3/AAC)"
        )
    else:
        reason = ""

    return SpectrumAnalysis(
        sample_rate=sample_rate,
        cutoff_hz=cutoff,
        high_ratio_db=high_ratio_db,
        suspicious=suspicious,
        reason=reason,
    )


def decode_pcm_sample(
    path: Path | str,
    ffmpeg: Path | str = "ffmpeg",
    *,
    sample_rate: int = DEFAULT_SAMPLE_RATE,
    seconds: float = 4.0,
    timeout: float = 60.0,
) -> bytes:
    """Decodifica una muestra corta a PCM s16le mono usando ffmpeg."""
    attempts = (["-ss", "5", "-t", f"{seconds:g}"], ["-t", f"{seconds:g}"])
    for start in attempts:
        command = [
            str(ffmpeg),
            "-v",
            "error",
            "-nostdin",
            *start,
            "-i",
            str(path),
            "-map",
            "0:a:0",
            "-ac",
            "1",
            "-ar",
            str(sample_rate),
            "-f",
            "s16le",
            "-",
        ]
        try:
            process = subprocess.run(command, capture_output=True, timeout=timeout)
        except (OSError, subprocess.SubprocessError):
            continue
        if process.returncode == 0 and process.stdout:
            return process.stdout
    return b""


def detect_fake_lossless(
    path: Path | str,
    ffmpeg: Path | str = "ffmpeg",
    *,
    sample_rate: int = DEFAULT_SAMPLE_RATE,
) -> SpectrumAnalysis | None:
    """Analiza un FLAC/WAV/APE y avisa si parece provenir de un MP3.

    Devuelve ``None`` cuando el archivo no es un formato sin pérdida.
    """
    path = Path(path)
    if path.suffix.lower() not in LOSSY_SOURCE_EXTENSIONS:
        return None
    pcm = decode_pcm_sample(path, ffmpeg, sample_rate=sample_rate)
    if not pcm:
        return SpectrumAnalysis(
            sample_rate=sample_rate,
            error="no se pudo decodificar una muestra para analizar el espectro",
        )
    return analyze_pcm(pcm, sample_rate)
