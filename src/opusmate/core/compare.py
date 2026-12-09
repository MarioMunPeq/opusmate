"""Comparación original/convertido y base para la reproducción A/B."""

from __future__ import annotations

import math
import unicodedata
from dataclasses import dataclass, field
from pathlib import Path

from opusmate.core.audio import probe_audio
from opusmate.core.convert import run_ffmpeg
from opusmate.core.files import SUPPORTED_EXTENSIONS, iter_audio_files
from opusmate.core.metatags import first_value, read_tags
from opusmate.core.r128 import measure_loudness
from opusmate.core.spectrum import (
    DEFAULT_SAMPLE_RATE,
    average_power_spectrum,
    decode_pcm_sample,
)

_EPSILON = 1e-12


def _normalize_key(value: str) -> str:
    decomposed = unicodedata.normalize("NFKD", value)
    ascii_text = decomposed.encode("ascii", "ignore").decode("ascii")
    return "".join(char if char.isalnum() else " " for char in ascii_text.casefold()).strip()


def _reduction_percent(before: int, after: int) -> float:
    if before <= 0:
        return 0.0
    return (before - after) / before * 100.0


def _spectral_metrics(
    pcm_original: bytes,
    pcm_converted: bytes,
    sample_rate: int,
) -> tuple[float | None, float | None, float | None]:
    original = average_power_spectrum(pcm_original, sample_rate)
    converted = average_power_spectrum(pcm_converted, sample_rate)
    size = min(len(original), len(converted))
    if size < 2:
        return None, None, None
    first = original[:size]
    second = converted[:size]
    energy_first = math.sqrt(sum(value * value for value in first))
    energy_second = math.sqrt(sum(value * value for value in second))
    if energy_first <= _EPSILON or energy_second <= _EPSILON:
        return None, None, None

    similarity = sum(a * b for a, b in zip(first, second, strict=False)) / (
        energy_first * energy_second
    )
    similarity = max(-1.0, min(1.0, similarity))
    similarity_percent = similarity * 100.0

    max_first = max(first) or _EPSILON
    max_second = max(second) or _EPSILON
    differences = [
        10.0 * math.log10((a / max_first + _EPSILON) / (b / max_second + _EPSILON))
        for a, b in zip(first, second, strict=False)
    ]
    difference_db = sum(abs(value) for value in differences) / len(differences)
    quality_score = max(0.0, min(100.0, 100.0 - difference_db * 2.0))
    return similarity_percent, difference_db, quality_score


@dataclass(frozen=True)
class ABPreview:
    """Punto común para comparar la misma parte de dos pistas."""

    original: Path
    converted: Path
    start: float
    duration: float

    def output_paths(self, output_dir: Path | str) -> tuple[Path, Path]:
        directory = Path(output_dir).expanduser()
        return (
            directory / f"{self.original.stem}.ab-original.wav",
            directory / f"{self.converted.stem}.ab-converted.wav",
        )

    def commands(
        self,
        output_dir: Path | str,
        *,
        ffmpeg: Path | str = "ffmpeg",
        sample_rate: int = DEFAULT_SAMPLE_RATE,
    ) -> list[list[str]]:
        """Comandos que extraen el mismo fragmento de ambas pistas a WAV."""
        original_output, converted_output = self.output_paths(output_dir)
        return [
            ab_command(
                self.original,
                original_output,
                start=self.start,
                duration=self.duration,
                ffmpeg=ffmpeg,
                sample_rate=sample_rate,
            ),
            ab_command(
                self.converted,
                converted_output,
                start=self.start,
                duration=self.duration,
                ffmpeg=ffmpeg,
                sample_rate=sample_rate,
            ),
        ]


def ab_command(
    source: Path | str,
    destination: Path | str,
    *,
    start: float,
    duration: float,
    ffmpeg: Path | str = "ffmpeg",
    sample_rate: int = DEFAULT_SAMPLE_RATE,
) -> list[str]:
    """Comando ffmpeg que extrae un fragmento reproducible (WAV PCM)."""
    return [
        str(ffmpeg),
        "-y",
        "-v",
        "error",
        "-ss",
        f"{max(0.0, start):.3f}",
        "-t",
        f"{max(0.0, duration):.3f}",
        "-i",
        str(source),
        "-vn",
        "-ac",
        "2",
        "-ar",
        str(sample_rate),
        "-c:a",
        "pcm_s16le",
        str(destination),
    ]


def build_ab_preview(
    original: Path | str,
    converted: Path | str,
    *,
    start: float | None = None,
    duration: float = 10.0,
) -> ABPreview:
    """Prepara el mismo punto de escucha para original y convertido.

    Si no se indica ``start``, se toma la mitad de la pista más corta. La GUI
    puede extraer ambos fragmentos y alternar entre ellos sin saltos.
    """
    original = Path(original)
    converted = Path(converted)
    original_duration = probe_audio(original).duration
    converted_duration = probe_audio(converted).duration
    known = [value for value in (original_duration, converted_duration) if value]
    common_duration = min(known) if known else None
    if start is None:
        start = max(0.0, (common_duration or 0.0) * 0.5 - duration * 0.5)
    start = max(0.0, start)
    if common_duration is not None:
        start = min(start, common_duration)
        duration = max(0.0, min(duration, common_duration - start))
    return ABPreview(
        original=original,
        converted=converted,
        start=start,
        duration=duration,
    )


def extract_ab_preview(
    preview: ABPreview,
    output_dir: Path | str,
    *,
    ffmpeg: Path | str = "ffmpeg",
) -> tuple[Path, Path]:
    """Extrae los dos fragmentos A/B y devuelve sus rutas.

    La GUI puede cargar ambos WAV y alternar entre ellos en el mismo instante.
    """
    directory = Path(output_dir).expanduser()
    directory.mkdir(parents=True, exist_ok=True)
    outputs = preview.output_paths(directory)
    for command in preview.commands(directory, ffmpeg=ffmpeg):
        code, detail, cancelled = run_ffmpeg(command)
        if cancelled or code != 0:
            last_line = detail.splitlines()[-1] if detail else "error desconocido"
            raise RuntimeError(f"No se pudo preparar el fragmento A/B: {last_line}")
    return outputs


@dataclass
class ComparisonResult:
    """Datos de calidad y ahorro de un original frente a su conversión."""

    original: Path
    converted: Path
    original_size: int = 0
    converted_size: int = 0
    original_bitrate: int | None = None
    converted_bitrate: int | None = None
    original_duration: float | None = None
    converted_duration: float | None = None
    loudness_before: float | None = None
    loudness_after: float | None = None
    loudness_delta: float | None = None
    spectral_similarity: float | None = None
    spectral_difference_db: float | None = None
    quality_score: float | None = None
    ab: ABPreview | None = None
    error: str | None = None

    @property
    def reduction_percent(self) -> float:
        return _reduction_percent(self.original_size, self.converted_size)

    @property
    def saved_bytes(self) -> int:
        return self.original_size - self.converted_size


def compare_files(
    original: Path | str,
    converted: Path | str,
    *,
    ffmpeg: Path | str = "ffmpeg",
    analyze_quality: bool = True,
    ab_duration: float = 10.0,
    ab_start: float | None = None,
) -> ComparisonResult:
    """Compara tamaño, bitrate, loudness y espectro de dos archivos."""
    original = Path(original)
    converted = Path(converted)
    result = ComparisonResult(original=original, converted=converted)
    before = probe_audio(original)
    after = probe_audio(converted)
    result.original_size = before.size
    result.converted_size = after.size
    result.original_bitrate = before.effective_bitrate
    result.converted_bitrate = after.effective_bitrate
    result.original_duration = before.duration
    result.converted_duration = after.duration
    result.ab = build_ab_preview(
        original,
        converted,
        start=ab_start,
        duration=ab_duration,
    )

    if not analyze_quality:
        return result
    try:
        loudness_before = measure_loudness(original, ffmpeg)
        loudness_after = measure_loudness(converted, ffmpeg)
        result.loudness_before = loudness_before.lufs
        result.loudness_after = loudness_after.lufs
        if loudness_before.lufs is not None and loudness_after.lufs is not None:
            result.loudness_delta = loudness_after.lufs - loudness_before.lufs

        pcm_before = decode_pcm_sample(original, ffmpeg)
        pcm_after = decode_pcm_sample(converted, ffmpeg)
        if pcm_before and pcm_after:
            (
                result.spectral_similarity,
                result.spectral_difference_db,
                result.quality_score,
            ) = _spectral_metrics(pcm_before, pcm_after, DEFAULT_SAMPLE_RATE)
    except Exception as exc:  # noqa: BLE001 - la métrica no debe romper la comparación
        result.error = f"No se pudo calcular la calidad objetiva: {exc}"
    return result


def _file_key(path: Path) -> str:
    tags = read_tags(path)
    artist = first_value(tags, "artist")
    title = first_value(tags, "title")
    key = _normalize_key(f"{artist} {title}")
    return key or _normalize_key(path.stem)


@dataclass
class LibraryComparison:
    """Resumen de ahorro de una biblioteca completa."""

    original_root: Path
    converted_root: Path
    pairs: list[ComparisonResult] = field(default_factory=list)
    original_count: int = 0
    converted_count: int = 0
    matched_count: int = 0
    original_total: int = 0
    converted_total: int = 0
    unmatched_original: int = 0
    unmatched_converted: int = 0

    @property
    def reduction_percent(self) -> float:
        return _reduction_percent(self.original_total, self.converted_total)

    @property
    def saved_bytes(self) -> int:
        return self.original_total - self.converted_total


def _total(files: list[Path]) -> int:
    return sum(path.stat().st_size for path in files if path.is_file())


def compare_libraries(
    original_root: Path | str,
    converted_root: Path | str,
    *,
    recursive: bool = True,
    analyze_quality: bool = False,
    ffmpeg: Path | str = "ffmpeg",
) -> LibraryComparison:
    """Compara dos carpetas y calcula el ahorro total de la biblioteca."""
    original_root = Path(original_root)
    converted_root = Path(converted_root)
    originals = iter_audio_files(
        original_root,
        recursive=recursive,
        extensions=SUPPORTED_EXTENSIONS,
    )
    converted = iter_audio_files(
        converted_root,
        recursive=recursive,
        extensions=SUPPORTED_EXTENSIONS,
    )
    result = LibraryComparison(
        original_root=original_root,
        converted_root=converted_root,
        original_count=len(originals),
        converted_count=len(converted),
        original_total=_total(originals),
        converted_total=_total(converted),
    )

    buckets: dict[str, list[Path]] = {}
    for path in converted:
        buckets.setdefault(_file_key(path), []).append(path)

    for path in originals:
        candidates = buckets.get(_file_key(path))
        if not candidates:
            result.unmatched_original += 1
            continue
        counterpart = candidates.pop(0)
        result.pairs.append(
            compare_files(
                path,
                counterpart,
                ffmpeg=ffmpeg,
                analyze_quality=analyze_quality,
            )
        )
    result.matched_count = len(result.pairs)
    result.unmatched_converted = sum(len(items) for items in buckets.values())
    return result
