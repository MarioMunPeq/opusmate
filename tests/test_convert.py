"""Tests de la conversión con ffmpeg, sin depender de ffmpeg real."""

from __future__ import annotations

import sys

from opusmate.core.convert import _run_ffmpeg


def test_run_ffmpeg_se_puede_cancelar() -> None:
    code, error, cancelled = _run_ffmpeg(
        [sys.executable, "-c", "import time; time.sleep(5)"],
        should_cancel=lambda: True,
    )

    assert code is None
    assert cancelled is True
    assert error == "cancelado"


def test_run_ffmpeg_informa_si_no_puede_lanzar() -> None:
    code, error, cancelled = _run_ffmpeg(["ejecutable-que-no-existe-12345"])

    assert code is None
    assert cancelled is False
    assert "No se encontró" in error
