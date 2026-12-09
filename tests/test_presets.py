"""Tests de presets y bitrate."""

from __future__ import annotations

import pytest

from opusmate.core.presets import (
    AUTO_PRESET,
    CUSTOM_PRESET,
    DEFAULT_BITRATE,
    PRESETS,
    QUALITY_PRESETS,
    is_auto_preset,
    resolve_bitrate,
)


@pytest.mark.parametrize("kbps", QUALITY_PRESETS)
def test_resuelve_todos_los_presets(kbps: int) -> None:
    assert resolve_bitrate(str(kbps)) == kbps


def test_valores_de_los_presets() -> None:
    assert QUALITY_PRESETS == (64, 96, 128, 160, 192, 256)
    assert PRESETS["64"] == 64
    assert PRESETS["256"] == 256


def test_preset_es_insensible_a_mayusculas() -> None:
    assert resolve_bitrate(" 128 ") == 128


def test_preset_numerico_tambien_acepta_entero() -> None:
    assert resolve_bitrate(192) == 192


def test_kbps_manual_tiene_prioridad_sin_preset() -> None:
    assert resolve_bitrate(None, 200) == 200


def test_sin_opciones_usa_bitrate_por_defecto() -> None:
    assert resolve_bitrate() == DEFAULT_BITRATE == 128


def test_personalizado_exige_kbps() -> None:
    with pytest.raises(ValueError, match="personalizado"):
        resolve_bitrate(CUSTOM_PRESET)


def test_personalizado_usa_el_bitrate_manual() -> None:
    assert resolve_bitrate("personalizado", 200) == 200


def test_preset_y_kbps_juntos_son_error() -> None:
    with pytest.raises(ValueError, match="no ambos"):
        resolve_bitrate("128", 128)


def test_preset_desconocido_es_error() -> None:
    with pytest.raises(ValueError, match="desconocido"):
        resolve_bitrate("ultra")


def test_presets_historicos_siguen_funcionando() -> None:
    assert resolve_bitrate("ahorro") == 64
    assert resolve_bitrate("movil") == 96
    assert resolve_bitrate("calidad") == 160


def test_kbps_invalido_es_error() -> None:
    with pytest.raises(ValueError, match="mayor que 0"):
        resolve_bitrate(None, 0)


def test_preset_auto_devuelve_el_valor_por_defecto() -> None:
    assert resolve_bitrate(AUTO_PRESET) == DEFAULT_BITRATE


def test_auto_se_detecta_sin_importar_mayusculas() -> None:
    assert is_auto_preset(" AUTO ") is True
    assert is_auto_preset("128") is False
    assert is_auto_preset(None) is False


def test_auto_no_se_combina_con_kbps() -> None:
    with pytest.raises(ValueError, match="auto"):
        resolve_bitrate(AUTO_PRESET, 128)


def test_la_lista_de_la_gui_no_cambia() -> None:
    from opusmate.core.presets import PRESET_CHOICES

    assert AUTO_PRESET not in PRESET_CHOICES
