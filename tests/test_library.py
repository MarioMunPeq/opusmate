"""Tests de la biblioteca SQLite."""

from __future__ import annotations

import os
from collections.abc import Callable
from pathlib import Path

import pytest

from opusmate.core.library import (
    already_converted,
    default_library_path,
    get_library_entry,
    library_list,
    library_stats,
    record_conversion,
    scan_library,
)


def test_ruta_por_defecto_respeta_la_variable(
    tmp_path: Path, monkeypatch, mp3_factory: Callable[..., Path]
) -> None:
    target = tmp_path / "mi.sqlite3"
    monkeypatch.setenv("OPUSMATE_LIBRARY", str(target))

    assert default_library_path() == target


def test_scan_incremental(tmp_path: Path, mp3_factory: Callable[..., Path]) -> None:
    root = tmp_path / "music"
    db = tmp_path / "lib.sqlite3"
    mp3_factory(name="uno.mp3", directory=root)

    first = scan_library(root, db)
    second = scan_library(root, db)

    assert first.total == 1
    assert first.added == 1
    assert first.unchanged == 0
    assert second.added == 0
    assert second.unchanged == 1


def test_conversion_reutiliza_metadatos_cacheados(
    tmp_path: Path,
    mp3_factory: Callable[..., Path],
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    source = mp3_factory(name="tema.mp3", artist="Artista", title="Tema")
    db = tmp_path / "library.sqlite3"
    destination = tmp_path / "out" / "tema.opus"
    scan_library(source.parent, db)
    entry = get_library_entry(source, db)

    assert entry is not None
    assert entry.artist == "Artista"
    assert entry.title == "Tema"

    destination.parent.mkdir()
    destination.write_bytes(b"opus")
    monkeypatch.setattr(
        "opusmate.core.library.probe_audio",
        lambda *_args, **_kwargs: pytest.fail("no se debe volver a leer el audio"),
    )
    monkeypatch.setattr(
        "opusmate.core.library.read_tags",
        lambda *_args, **_kwargs: pytest.fail("no se deben volver a leer los tags"),
    )

    record_conversion(source, destination, db)

    assert already_converted(source, destination, db)


def test_cache_se_invalida_si_cambia_el_archivo(
    tmp_path: Path,
    mp3_factory: Callable[..., Path],
) -> None:
    source = mp3_factory(name="tema.mp3")
    db = tmp_path / "library.sqlite3"
    scan_library(source.parent, db)
    source.write_bytes(source.read_bytes() + b"cambio")

    assert get_library_entry(source, db) is None


def test_scan_detecta_archivos_modificados(
    tmp_path: Path, mp3_factory: Callable[..., Path]
) -> None:
    root = tmp_path / "music"
    db = tmp_path / "lib.sqlite3"
    path = mp3_factory(name="uno.mp3", directory=root)

    scan_library(root, db)
    path.write_bytes(path.read_bytes() + b"mas")
    os.utime(path, None)
    result = scan_library(root, db)

    assert result.updated == 1
    assert result.added == 0


def test_list_filtra_por_busqueda_y_limite(
    tmp_path: Path, mp3_factory: Callable[..., Path]
) -> None:
    root = tmp_path / "music"
    db = tmp_path / "lib.sqlite3"
    mp3_factory(name="uno.mp3", directory=root, artist="Artista Uno", title="Tema")
    mp3_factory(name="dos.mp3", directory=root, artist="Otro", title="Cosa")
    scan_library(root, db)

    everything = library_list(db)
    found = library_list(db, search="Artista Uno")
    limited = library_list(db, limit=1)

    assert len(everything) == 2
    assert len(found) == 1
    assert found[0].artist == "Artista Uno"
    assert len(limited) == 1


def test_record_conversion_y_salto(tmp_path: Path, mp3_factory: Callable[..., Path]) -> None:
    root = tmp_path / "music"
    db = tmp_path / "lib.sqlite3"
    source = mp3_factory(name="uno.mp3", directory=root)
    destination = tmp_path / "out" / "uno.opus"
    destination.parent.mkdir()
    destination.write_bytes(b"x" * 50)
    scan_library(root, db)

    assert already_converted(source, destination, db) is False
    record_conversion(source, destination, db)

    assert already_converted(source, destination, db) is True
    entries = library_list(db, status="converted")
    assert len(entries) == 1
    assert entries[0].converted_path == destination.resolve()


def test_cambio_del_origen_invalida_la_conversion(
    tmp_path: Path, mp3_factory: Callable[..., Path]
) -> None:
    db = tmp_path / "lib.sqlite3"
    source = mp3_factory(name="uno.mp3", directory=tmp_path / "music")
    destination = tmp_path / "out" / "uno.opus"
    destination.parent.mkdir()
    destination.write_bytes(b"x")
    record_conversion(source, destination, db)

    source.write_bytes(source.read_bytes() + b"cambio")
    os.utime(source, None)

    assert already_converted(source, destination, db) is False


def test_destino_borrado_invalida_la_conversion(
    tmp_path: Path, mp3_factory: Callable[..., Path]
) -> None:
    db = tmp_path / "lib.sqlite3"
    source = mp3_factory(name="uno.mp3", directory=tmp_path / "music")
    destination = tmp_path / "out" / "uno.opus"
    destination.parent.mkdir()
    destination.write_bytes(b"x")
    record_conversion(source, destination, db)
    destination.unlink()

    assert already_converted(source, destination, db) is False


def test_stats_calculan_ahorro(tmp_path: Path, mp3_factory: Callable[..., Path]) -> None:
    root = tmp_path / "music"
    db = tmp_path / "lib.sqlite3"
    source = mp3_factory(name="uno.mp3", directory=root)
    destination = tmp_path / "out" / "uno.opus"
    destination.parent.mkdir()
    destination.write_bytes(b"x" * 100)
    scan_library(root, db)
    record_conversion(source, destination, db)

    stats = library_stats(db)

    assert stats.total_files == 1
    assert stats.converted == 1
    assert stats.converted_source_size == source.stat().st_size
    assert stats.converted_output_size == 100
    assert stats.saved_bytes == source.stat().st_size - 100
    assert stats.savings_percent > 0


def test_base_inexistente_devuelve_vacio(tmp_path: Path) -> None:
    db = tmp_path / "no-existe.sqlite3"

    assert library_list(db) == []
    stats = library_stats(db)
    assert stats.total_files == 0
    assert stats.saved_bytes == 0
