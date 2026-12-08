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
    for command in ("convert", "clean", "normalize", "scan", "gui"):
        assert command in result.stdout


def test_preset_invalido_falla_antes_de_convertir(tmp_path: Path) -> None:
    result = runner.invoke(app, ["convert", str(tmp_path), "--preset", "ultra"])
    assert result.exit_code == 1
    assert "desconocido" in result.stdout


def test_gui_sin_dependencias_explica_como_instalarlas(monkeypatch) -> None:
    import builtins

    real_import = builtins.__import__

    def fake_import(name, *args, **kwargs):
        if name == "opusmate.gui":
            raise ImportError("No module named 'customtkinter'")
        return real_import(name, *args, **kwargs)

    monkeypatch.setattr(builtins, "__import__", fake_import)

    result = runner.invoke(app, ["gui"])

    assert result.exit_code == 1
    assert "interfaz gráfica" in result.stdout
    assert "pip install" in result.stdout
