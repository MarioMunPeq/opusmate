"""Tests de copias de seguridad y restauración."""

from __future__ import annotations

import json
from pathlib import Path

from opusmate.core.backup import (
    create_backup,
    list_backups,
    read_backup,
    restore_backup,
)


def test_crea_copia_y_manifiesto(tmp_path: Path) -> None:
    source = tmp_path / "tema.mp3"
    source.write_bytes(b"original")
    destination = tmp_path / "copias"

    backup = create_backup([source], destination, label="prueba")

    assert backup.directory.is_dir()
    assert (backup.directory / "manifest.json").is_file()
    assert len(backup.entries) == 1
    copied = backup.entries[0].backup
    assert copied.read_bytes() == b"original"
    assert backup.entries[0].original == source.resolve()

    manifest = json.loads((backup.directory / "manifest.json").read_text("utf-8"))
    assert manifest["label"] == "prueba"
    assert manifest["files"][0]["original"] == str(source.resolve())


def test_lista_las_copias_mas_recientes_primero(tmp_path: Path) -> None:
    source = tmp_path / "tema.mp3"
    source.write_bytes(b"x")
    destination = tmp_path / "copias"

    first = create_backup([source], destination, label="uno")
    second = create_backup([source], destination, label="dos")

    listed = list_backups(destination)

    assert set(listed) == {first.directory, second.directory}
    assert listed[0].name >= listed[1].name


def test_restaura_el_contenido_original(tmp_path: Path) -> None:
    source = tmp_path / "tema.mp3"
    source.write_bytes(b"original")
    backup = create_backup([source], tmp_path / "copias")
    source.write_bytes(b"modificado")

    restored = restore_backup(backup)

    assert len(restored) == 1
    assert source.read_bytes() == b"original"


def test_dry_run_no_modifica_nada(tmp_path: Path) -> None:
    source = tmp_path / "tema.mp3"
    source.write_bytes(b"original")
    backup = create_backup([source], tmp_path / "copias")
    source.write_bytes(b"modificado")

    restored = restore_backup(backup, dry_run=True)

    assert len(restored) == 1
    assert source.read_bytes() == b"modificado"


def test_read_backup_acepta_manifest(tmp_path: Path) -> None:
    source = tmp_path / "tema.mp3"
    source.write_bytes(b"x")
    backup = create_backup([source], tmp_path / "copias")

    loaded = read_backup(backup.directory / "manifest.json")

    assert loaded.directory == backup.directory
    assert loaded.entries == backup.entries


def test_ignora_entradas_inexistentes(tmp_path: Path) -> None:
    backup = create_backup([tmp_path / "no-existe.mp3"], tmp_path / "copias")
    assert backup.entries == []
    assert list_backups(tmp_path / "copias") == [backup.directory]
