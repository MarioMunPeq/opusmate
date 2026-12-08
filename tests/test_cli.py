"""Tests básicos de la interfaz de línea de comandos."""

from __future__ import annotations

from pathlib import Path

from typer.testing import CliRunner

from opusmate import __version__
from opusmate.cli import app

runner = CliRunner()


def test_version() -> None:
    result = runner.invoke(app, ["--version"])
    assert result.exit_code == 0
    assert __version__ in result.stdout


def test_help_lista_los_comandos() -> None:
    result = runner.invoke(app, ["--help"])
    assert result.exit_code == 0
    for command in ("convert", "clean", "normalize", "scan"):
        assert command in result.stdout


def test_preset_invalido_falla_antes_de_convertir(tmp_path: Path) -> None:
    result = runner.invoke(app, ["convert", str(tmp_path), "--preset", "ultra"])
    assert result.exit_code == 1
    assert "desconocido" in result.stdout
