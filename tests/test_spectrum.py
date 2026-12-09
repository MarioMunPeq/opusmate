"""Tests del análisis espectral y la detección de falsos sin pérdida."""

from __future__ import annotations

import math
import random
import struct
from pathlib import Path

from opusmate.core import spectrum
from opusmate.core.spectrum import (
    analyze_pcm,
    average_power_spectrum,
    detect_fake_lossless,
)

RATE = 44100


def _pcm(samples: list[float]) -> bytes:
    values = [int(max(-32767, min(32767, sample * 32767))) for sample in samples]
    return struct.pack(f"<{len(values)}h", *values)


def _sine(frequency: float = 440.0, seconds: float = 2.0) -> list[float]:
    return [
        0.5 * math.sin(2 * math.pi * frequency * index / RATE)
        for index in range(int(RATE * seconds))
    ]


def _noise(seconds: float = 2.0) -> list[float]:
    generator = random.Random(1234)
    return [generator.uniform(-0.5, 0.5) for _ in range(int(RATE * seconds))]


def test_pcm_vacio_no_tiene_espectro() -> None:
    assert average_power_spectrum(b"", RATE) == []
    analysis = analyze_pcm(b"", RATE)
    assert analysis.error is not None
    assert analysis.suspicious is False


def test_silencio_se_detecta() -> None:
    analysis = analyze_pcm(_pcm([0.0] * 4096), RATE)

    assert analysis.error is not None
    assert "silencio" in analysis.error


def test_ruido_de_banda_completa_no_es_sospechoso() -> None:
    analysis = analyze_pcm(_pcm(_noise()), RATE)

    assert analysis.suspicious is False
    assert analysis.high_ratio_db is not None
    assert analysis.high_ratio_db > -45


def test_tono_puro_parece_origen_con_perdida() -> None:
    analysis = analyze_pcm(_pcm(_sine()), RATE)

    assert analysis.suspicious is True
    assert analysis.cutoff_hz is not None
    assert "16 kHz" in analysis.reason


def test_detect_fake_lossless_ignora_formatos_con_perdida(tmp_path: Path) -> None:
    assert detect_fake_lossless(tmp_path / "tema.mp3") is None


def test_detect_fake_lossless_analiza_flac(monkeypatch, tmp_path: Path) -> None:
    path = tmp_path / "tema.flac"
    path.write_bytes(b"flac")
    monkeypatch.setattr(spectrum, "decode_pcm_sample", lambda *args, **kwargs: _pcm(_sine()))

    analysis = detect_fake_lossless(path)

    assert analysis is not None
    assert analysis.suspicious is True


def test_detect_fake_lossless_sin_muestra_informa_error(monkeypatch, tmp_path: Path) -> None:
    path = tmp_path / "tema.flac"
    path.write_bytes(b"flac")
    monkeypatch.setattr(spectrum, "decode_pcm_sample", lambda *args, **kwargs: b"")

    analysis = detect_fake_lossless(path)

    assert analysis is not None
    assert analysis.error is not None
    assert analysis.suspicious is False
