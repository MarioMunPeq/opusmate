"""Tests de construcción de comandos de rsgain (sin ejecutarlo)."""

from __future__ import annotations

from pathlib import Path

import pytest

from opusmate.core.replaygain import (
    BATCH_SIZE,
    DEFAULT_TARGET_LUFS,
    build_commands,
    normalize_files,
    validate_target_lufs,
)


def test_una_carpeta_usa_el_modo_easy(tmp_path: Path) -> None:
    commands = build_commands([tmp_path], "rsgain.exe")

    assert len(commands) == 1
    assert "easy" in commands[0]
    assert "-p" in commands[0]
    assert "no_album" in commands[0]
    assert str(tmp_path) in commands[0]


def test_una_lista_de_archivos_usa_el_modo_custom(tmp_path: Path) -> None:
    files = [tmp_path / "a.opus", tmp_path / "b.opus"]

    commands = build_commands(files, "rsgain.exe")

    assert len(commands) == 1
    command = commands[0]
    assert command[1] == "custom"
    assert "-s" in command and "i" in command
    assert str(files[0]) in command
    assert str(files[1]) in command


def test_los_archivos_se_dividen_en_lotes(tmp_path: Path) -> None:
    files = [tmp_path / f"{index}.opus" for index in range(BATCH_SIZE + 1)]

    commands = build_commands(files, "rsgain.exe")

    assert len(commands) == 2


def test_dry_run_no_necesita_el_ejecutable(tmp_path: Path) -> None:
    result = normalize_files([tmp_path / "a.opus"], "rsgain-inexistente", dry_run=True)

    assert result.success
    assert result.commands


def test_objetivo_personalizado_usa_modo_custom(tmp_path: Path) -> None:
    (tmp_path / "a.opus").write_bytes(b"x")
    (tmp_path / "b.opus").write_bytes(b"x")

    commands = build_commands([tmp_path], "rsgain.exe", target_lufs=-16.0)

    assert len(commands) == 1
    command = commands[0]
    assert command[1] == "custom"
    assert "-l" in command
    assert "-16" in command
    assert str(tmp_path / "a.opus") in command
    assert str(tmp_path / "b.opus") in command


def test_objetivo_por_defecto_sigue_usando_easy(tmp_path: Path) -> None:
    commands = build_commands([tmp_path], "rsgain.exe", target_lufs=DEFAULT_TARGET_LUFS)
    assert commands[0][1] == "easy"


def test_valida_el_rango_del_objetivo() -> None:
    assert validate_target_lufs(-18.0) == -18.0
    with pytest.raises(ValueError, match="LUFS"):
        validate_target_lufs(-40.0)
    with pytest.raises(ValueError, match="LUFS"):
        validate_target_lufs(0.0)
