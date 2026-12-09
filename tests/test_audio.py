"""Tests de la sonda técnica de audio."""

from __future__ import annotations

from collections.abc import Callable
from pathlib import Path

from opusmate.core.audio import AudioStats, probe_audio, source_bitrate_kbps


def test_probe_mp3_detecta_bitrate_y_duracion(
    mp3_factory: Callable[..., Path],
) -> None:
    stats = probe_audio(mp3_factory())

    assert stats.size > 0
    assert stats.bitrate == 128000
    assert stats.lossless is False
    assert stats.format == "mp3"
    assert stats.duration is not None and stats.duration > 0
    assert stats.effective_bitrate_kbps == 128


def test_probe_wav_es_sin_perdida(wav_factory: Callable[..., Path]) -> None:
    stats = probe_audio(wav_factory())

    assert stats.lossless is True
    assert stats.format == "wav"
    assert stats.sample_rate == 8000
    assert stats.channels == 1
    assert stats.duration is not None and stats.duration > 0


def test_probe_archivo_inexistente_no_lanza(tmp_path: Path) -> None:
    stats = probe_audio(tmp_path / "no-existe.flac")

    assert stats.size == 0
    assert stats.duration is None
    assert stats.effective_bitrate is None
    assert stats.effective_bitrate_kbps is None


def test_bitrate_efectivo_se_estima_por_tamano() -> None:
    stats = AudioStats(path=Path("x.mp3"), size=1_000_000, duration=60.0)

    assert stats.effective_bitrate == round(1_000_000 * 8 / 60.0)
    assert stats.effective_bitrate_kbps is not None


def test_source_bitrate_kbps(mp3_factory: Callable[..., Path]) -> None:
    assert source_bitrate_kbps(mp3_factory()) == 128
