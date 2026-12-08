"""Tests de presets y bitrate."""

from __future__ import annotations

import pytest

from opusmate.core.presets import DEFAULT_BITRATE, PRESETS, resolve_bitrate


@pytest.mark.parametrize("name", ["movil", "calidad", "ahorro"])
def test_resuelve_todos_los_presets(name: str) -> None:
    assert resolve_bitrate(name) == PRESETS[name].kbps


def test_valores_de_los_presets() -> None:
    assert PRESETS["ahorro"].kbps == 64
    assert PRESETS["movil"].kbps == 96
    assert PRESETS["calidad"].kbps == 160


def test_preset_es_insensible_a_mayusculas() -> None:
    assert resolve_bitrate("MOVIL") == PRESETS["movil"].kbps


def test_kbps_manual_tiene_prioridad() -> None:
    assert resolve_bitrate(None, 200) == 200


def test_sin_opciones_usa_bitrate_historico() -> None:
    assert resolve_bitrate() == DEFAULT_BITRATE == 128


def test_preset_y_kbps_juntos_son_error() -> None:
    with pytest.raises(ValueError, match="no ambos"):
        resolve_bitrate("movil", 128)


def test_preset_desconocido_es_error() -> None:
    with pytest.raises(ValueError, match="desconocido"):
        resolve_bitrate("ultra")


def test_kbps_invalido_es_error() -> None:
    with pytest.raises(ValueError, match="mayor que 0"):
        resolve_bitrate(None, 0)
