"""Tests de comparación original/convertido y base A/B."""

from __future__ import annotations

import math
import shutil
import struct
import subprocess
from pathlib import Path

import pytest

from opusmate.core import compare
from opusmate.core.audio import AudioStats
from opusmate.core.compare import (
    ABPreview,
    ab_command,
    build_ab_preview,
    compare_files,
    compare_libraries,
    extract_ab_preview,
)

FFMPEG = shutil.which("ffmpeg")
pytestmark_ffmpeg = pytest.mark.skipif(FFMPEG is None, reason="ffmpeg no está disponible")


def _pcm(samples: list[float]) -> bytes:
    values = [int(max(-32767, min(32767, sample * 32767))) for sample in samples]
    return struct.pack(f"<{len(values)}h", *values)


def test_build_ab_preview_respeta_inicio_y_duracion() -> None:
    preview = build_ab_preview("a.mp3", "b.opus", start=12.0, duration=5.0)

    assert isinstance(preview, ABPreview)
    assert preview.start == 12.0
    assert preview.duration == 5.0


def test_build_ab_preview_centra_en_la_pista(monkeypatch) -> None:
    monkeypatch.setattr(
        compare,
        "probe_audio",
        lambda path: AudioStats(path=Path(path), duration=100.0),
    )

    preview = build_ab_preview("a.mp3", "b.opus", duration=10.0)

    assert preview.start == pytest.approx(45.0)
    assert preview.duration == pytest.approx(10.0)


def test_build_ab_preview_recorta_al_final(monkeypatch) -> None:
    monkeypatch.setattr(
        compare,
        "probe_audio",
        lambda path: AudioStats(path=Path(path), duration=20.0),
    )

    preview = build_ab_preview("a.mp3", "b.opus", start=18.0, duration=10.0)

    assert preview.start == pytest.approx(18.0)
    assert preview.duration == pytest.approx(2.0)


def test_comando_ab_usa_el_mismo_fragmento(tmp_path: Path) -> None:
    command = ab_command(
        "origen.mp3",
        tmp_path / "salida.wav",
        start=3.5,
        duration=8.0,
    )

    assert command[command.index("-ss") + 1] == "3.500"
    assert command[command.index("-t") + 1] == "8.000"
    assert "pcm_s16le" in command


def test_metricas_espectrales_identicas_dan_similitud_maxima() -> None:
    pcm = _pcm([0.4 * math.sin(2 * math.pi * 440 * index / 44100) for index in range(44100)])

    similarity, _difference, quality = compare._spectral_metrics(pcm, pcm, 44100)

    assert similarity == pytest.approx(100.0, abs=0.001)
    assert quality is not None and quality > 99.0


def test_metricas_espectrales_sin_energia() -> None:
    quiet = _pcm([0.0] * 8192)

    assert compare._spectral_metrics(quiet, quiet, 44100) == (None, None, None)


def test_compare_files_calcula_tamano_y_reduccion(
    mp3_factory,
    tmp_path: Path,
) -> None:
    original = mp3_factory(name="a.mp3", directory=tmp_path / "orig")
    converted = original.with_suffix(".opus")
    converted.write_bytes(b"x" * (original.stat().st_size // 2))

    result = compare_files(original, converted, analyze_quality=False)

    assert result.original_size == original.stat().st_size
    assert result.converted_size == converted.stat().st_size
    assert result.saved_bytes > 0
    assert result.reduction_percent == pytest.approx(50.0, abs=0.1)
    assert result.ab is not None


def test_compare_libraries_empareja_por_nombre(tmp_path: Path, mp3_factory) -> None:
    original_root = tmp_path / "orig"
    converted_root = tmp_path / "conv"
    mp3_factory(name="uno.mp3", directory=original_root, artist=None, title=None)
    mp3_factory(name="dos.mp3", directory=original_root, artist=None, title=None)
    converted_root.mkdir()
    (converted_root / "uno.mp3").write_bytes(b"x" * 100)
    (converted_root / "dos.mp3").write_bytes(b"x" * 100)

    result = compare_libraries(original_root, converted_root, analyze_quality=False)

    assert result.original_count == 2
    assert result.converted_count == 2
    assert result.matched_count == 2
    assert result.saved_bytes > 0
    assert result.reduction_percent > 0


@pytestmark_ffmpeg
def test_compare_files_analiza_calidad_real(tmp_path: Path) -> None:
    wav = tmp_path / "tono.wav"
    opus = tmp_path / "tono.opus"
    subprocess.run(
        [
            str(FFMPEG),
            "-y",
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:duration=2",
            "-ac",
            "2",
            "-ar",
            "44100",
            str(wav),
        ],
        check=True,
    )
    subprocess.run(
        [
            str(FFMPEG),
            "-y",
            "-v",
            "error",
            "-i",
            str(wav),
            "-c:a",
            "libopus",
            "-b:a",
            "96k",
            str(opus),
        ],
        check=True,
    )

    result = compare_files(wav, opus, ab_duration=0.5)

    assert result.error is None
    assert result.loudness_before is not None
    assert result.loudness_after is not None
    assert result.spectral_similarity is not None
    assert result.spectral_similarity > 90.0
    assert result.quality_score is not None


@pytestmark_ffmpeg
def test_extract_ab_preview_crea_dos_wavs(tmp_path: Path) -> None:
    wav = tmp_path / "tono.wav"
    opus = tmp_path / "tono.opus"
    subprocess.run(
        [
            str(FFMPEG),
            "-y",
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:duration=2",
            str(wav),
        ],
        check=True,
    )
    subprocess.run(
        [str(FFMPEG), "-y", "-v", "error", "-i", str(wav), "-c:a", "libopus", str(opus)],
        check=True,
    )
    preview = build_ab_preview(wav, opus, start=0.5, duration=0.5)

    outputs = extract_ab_preview(preview, tmp_path / "ab", ffmpeg=FFMPEG)

    assert all(output.is_file() for output in outputs)
    assert outputs[0].suffix == ".wav"
