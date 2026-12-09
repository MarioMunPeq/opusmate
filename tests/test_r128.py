"""Tests de normalización R128 para Opus."""

from __future__ import annotations

import struct
from pathlib import Path

import pytest
from mutagen.ogg import OggPage

from opusmate.core import r128
from opusmate.core.r128 import (
    LoudnessMeasurement,
    R128Result,
    compute_gain_db,
    gain_to_q7_8,
    normalize_opus_file,
    normalize_opus_files,
    parse_loudness,
    q7_8_to_gain,
    write_r128_gain,
)

SAMPLE_OUTPUT = """
[Parsed_ebur128_0 @ 0000] Summary:
  Integrated loudness:
    I:         -21.8 LUFS
    Threshold: -31.8 LUFS
  True peak:
    Peak:       -1.2 dBFS
"""


def test_parse_loudness_lee_lufs_y_pico() -> None:
    measurement = parse_loudness(SAMPLE_OUTPUT)

    assert measurement.lufs == pytest.approx(-21.8)
    assert measurement.true_peak == pytest.approx(-1.2)
    assert measurement.error is None


def test_parse_loudness_sin_datos_informa_error() -> None:
    measurement = parse_loudness("nada útil")

    assert measurement.lufs is None
    assert measurement.error is not None


def test_parse_loudness_ignora_infinito() -> None:
    measurement = parse_loudness("I: inf LUFS")

    assert measurement.lufs is None
    assert measurement.error is not None


def test_conversion_q7_8_ida_y_vuelta() -> None:
    value = gain_to_q7_8(-3.0)

    assert value == -768
    assert q7_8_to_gain(value) == pytest.approx(-3.0)


def test_conversion_q7_8_se_limita_al_rango() -> None:
    assert gain_to_q7_8(-1000.0) == -32768
    assert gain_to_q7_8(1000.0) == 32767


def test_ganancia_para_llevar_al_objetivo() -> None:
    assert compute_gain_db(-21.0, -18.0) == pytest.approx(3.0)


def test_write_r128_dry_run_no_toca_el_archivo(tmp_path: Path) -> None:
    path = tmp_path / "tema.opus"
    path.write_bytes(b"datos")

    result = write_r128_gain(path, 3.0, dry_run=True)

    assert result.success is True
    assert result.tag_value == 768
    assert path.read_bytes() == b"datos"


def test_write_r128_actualiza_gain_de_opushead_y_crc(tmp_path: Path) -> None:
    path = tmp_path / "tema.opus"
    header = b"OpusHead" + struct.pack("<BBHIhB", 1, 2, 312, 48_000, 256, 0)
    page = OggPage()
    page.packets = [header]
    page.first = True
    page.last = True
    page.serial = 1
    path.write_bytes(page.write())

    result = write_r128_gain(path, 3.0)

    with path.open("rb") as stream:
        updated_page = OggPage(stream)
    assert result.success is True
    assert result.output_gain_q7_8 == 1024
    assert struct.unpack_from("<h", updated_page.packets[0], 16)[0] == 1024
    assert updated_page.write() == path.read_bytes()


def test_write_r128_rechaza_ganancia_de_album(tmp_path: Path) -> None:
    result = write_r128_gain(tmp_path / "tema.opus", 1.0, album_gain_db=1.0)

    assert result.success is False
    assert "ganancia de álbum" in (result.error or "")


def test_write_r128_archivo_invalido_informa_error(tmp_path: Path) -> None:
    result = write_r128_gain(tmp_path / "no-existe.opus", 1.0)

    assert result.success is False
    assert result.error is not None


def test_normalize_aplica_ganancia(monkeypatch, tmp_path: Path) -> None:
    path = tmp_path / "tema.opus"
    path.write_bytes(b"datos")
    captured: dict[str, float] = {}

    monkeypatch.setattr(
        r128,
        "measure_loudness",
        lambda *args, **kwargs: LoudnessMeasurement(lufs=-21.0),
    )

    def fake_write(target, gain, **kwargs):
        captured["gain"] = gain
        return R128Result(path=Path(target), success=True, target_lufs=-18.0, gain_db=gain)

    monkeypatch.setattr(r128, "write_r128_gain", fake_write)

    result = normalize_opus_file(path, target_lufs=-18.0)

    assert result.success is True
    assert result.measured_lufs == pytest.approx(-21.0)
    assert result.gain_db == pytest.approx(3.0)
    assert captured["gain"] == pytest.approx(3.0)


def test_normalize_dry_run_no_escribe(monkeypatch, tmp_path: Path) -> None:
    path = tmp_path / "tema.opus"
    path.write_bytes(b"datos")

    monkeypatch.setattr(
        r128,
        "measure_loudness",
        lambda *args, **kwargs: LoudnessMeasurement(lufs=-21.0),
    )

    def fail_write(*args, **kwargs):  # pragma: no cover - no debe llamarse
        raise AssertionError("no debe escribir en dry-run")

    monkeypatch.setattr(r128, "write_r128_gain", fail_write)

    result = normalize_opus_file(path, target_lufs=-18.0, dry_run=True)

    assert result.success is True
    assert result.dry_run is True
    assert result.gain_db == pytest.approx(3.0)


def test_normalize_sin_medicion_informa_error(monkeypatch, tmp_path: Path) -> None:
    path = tmp_path / "tema.opus"
    path.write_bytes(b"datos")

    monkeypatch.setattr(
        r128,
        "measure_loudness",
        lambda *args, **kwargs: LoudnessMeasurement(error="sin audio"),
    )

    result = normalize_opus_file(path)

    assert result.success is False
    assert result.error == "sin audio"


def test_normalize_valida_el_objetivo(tmp_path: Path) -> None:
    with pytest.raises(ValueError, match="entre"):
        normalize_opus_file(tmp_path / "tema.opus", target_lufs=-100)


def test_normalize_lista(monkeypatch, tmp_path: Path) -> None:
    monkeypatch.setattr(
        r128,
        "measure_loudness",
        lambda *args, **kwargs: LoudnessMeasurement(lufs=-20.0),
    )
    monkeypatch.setattr(
        r128,
        "write_r128_gain",
        lambda target, gain, **kwargs: R128Result(
            path=Path(target), success=True, target_lufs=-18.0, gain_db=gain
        ),
    )

    results = normalize_opus_files([tmp_path / "a.opus", tmp_path / "b.opus"])

    assert len(results) == 2
    assert all(result.success for result in results)
