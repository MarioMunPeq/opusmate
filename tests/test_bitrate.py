"""Tests de elección inteligente de bitrate."""

from __future__ import annotations

from pathlib import Path

import pytest

from opusmate.core.audio import AudioStats
from opusmate.core.bitrate import BitratePlan, choose_auto_bitrate, plan_bitrate
from opusmate.core.presets import DEFAULT_BITRATE


def _lossy(kbps: int) -> AudioStats:
    return AudioStats(path=Path("x.mp3"), bitrate=kbps * 1000)


def _lossless() -> AudioStats:
    return AudioStats(path=Path("x.flac"), lossless=True)


def test_auto_sin_datos_usa_el_valor_por_defecto() -> None:
    assert choose_auto_bitrate(None) == DEFAULT_BITRATE


def test_auto_sin_perdida_usa_el_valor_por_defecto() -> None:
    assert choose_auto_bitrate(_lossless()) == DEFAULT_BITRATE


def test_auto_elige_el_preset_mas_alto_que_no_supere_el_original() -> None:
    assert choose_auto_bitrate(_lossy(320)) == 256
    assert choose_auto_bitrate(_lossy(150)) == 128
    assert choose_auto_bitrate(_lossy(96)) == 96


def test_auto_conserva_bitrate_muy_bajo() -> None:
    assert choose_auto_bitrate(_lossy(40)) == 40


def test_no_supera_el_bitrate_del_original() -> None:
    plan = plan_bitrate(256, _lossy(128))

    assert isinstance(plan, BitratePlan)
    assert plan.bitrate == 128
    assert plan.warning is not None
    assert "128" in plan.warning


def test_bitrate_igual_al_original_no_avisa() -> None:
    plan = plan_bitrate(128, _lossy(128))

    assert plan.bitrate == 128
    assert plan.warning is None


def test_salida_sin_perdida_no_se_limita() -> None:
    plan = plan_bitrate(256, _lossy(128), lossless_output=True)

    assert plan.bitrate == 256
    assert plan.warning is None


def test_modo_auto_ignora_el_bitrate_pedido() -> None:
    plan = plan_bitrate(64, _lossy(320), auto=True)

    assert plan.auto is True
    assert plan.bitrate == 256


def test_bitrate_invalido_es_error() -> None:
    with pytest.raises(ValueError, match="mayor que 0"):
        plan_bitrate(0, _lossy(128))
