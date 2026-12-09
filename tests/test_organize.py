"""Tests de organización por Artista/Álbum."""

from __future__ import annotations

from collections.abc import Callable
from pathlib import Path

from opusmate.core.organize import (
    DEFAULT_ORGANIZE_TEMPLATE,
    organize_files,
    render_relative_path,
)


def test_render_relative_path_usa_los_tags(
    mp3_factory: Callable[..., Path],
) -> None:
    path = mp3_factory(artist="Artista", album="Album", title="Tema", track="3")

    relative = render_relative_path(DEFAULT_ORGANIZE_TEMPLATE, path)

    assert relative == Path("Artista", "Album", "3 - Tema.mp3")


def test_render_relative_path_omite_campos_vacios(
    mp3_factory: Callable[..., Path],
) -> None:
    path = mp3_factory(artist="Artista", album=None, title="Tema", track=None)

    relative = render_relative_path(DEFAULT_ORGANIZE_TEMPLATE, path)

    assert relative == Path("Artista", "Tema.mp3")


def test_render_relative_path_cambia_la_extension(
    mp3_factory: Callable[..., Path],
) -> None:
    path = mp3_factory(artist="Artista", album="Album", title="Tema")

    relative = render_relative_path("{artist}/{title}", path, extension=".opus")

    assert relative == Path("Artista", "Tema.opus")


def test_render_relative_path_con_plantilla_invalida(
    mp3_factory: Callable[..., Path],
) -> None:
    path = mp3_factory()
    try:
        render_relative_path("{desconocido}", path)
    except ValueError as exc:
        assert "Campo desconocido" in str(exc)
    else:  # pragma: no cover
        raise AssertionError("Debía lanzar ValueError")


def test_organize_copia_y_conserva_el_origen(
    mp3_factory: Callable[..., Path], tmp_path: Path
) -> None:
    source = mp3_factory(
        name="tema.mp3",
        directory=tmp_path / "entrada",
        artist="Artista",
        album="Album",
        title="Tema",
        track="3",
    )
    destination = tmp_path / "salida"

    results = organize_files([source], destination)

    target = destination / "Artista" / "Album" / "3 - Tema.mp3"
    assert results[0].error is None
    assert results[0].destination == target
    assert results[0].moved is False
    assert target.is_file()
    assert source.is_file()


def test_organize_mueve(mp3_factory: Callable[..., Path], tmp_path: Path) -> None:
    source = mp3_factory(
        name="tema.mp3",
        directory=tmp_path / "entrada",
        artist="Artista",
        album="Album",
        title="Tema",
    )
    destination = tmp_path / "salida"

    results = organize_files([source], destination, move=True)

    assert results[0].moved is True
    assert results[0].destination.is_file()
    assert not source.exists()


def test_organize_dry_run_no_crea_nada(mp3_factory: Callable[..., Path], tmp_path: Path) -> None:
    source = mp3_factory(
        name="tema.mp3",
        directory=tmp_path / "entrada",
        artist="Artista",
        album="Album",
        title="Tema",
    )
    destination = tmp_path / "salida"

    results = organize_files([source], destination, dry_run=True)

    assert results[0].destination is not None
    assert not destination.exists()
    assert source.is_file()


def test_organize_errores_no_detienen_el_lote(
    mp3_factory: Callable[..., Path], tmp_path: Path
) -> None:
    good = mp3_factory(name="a.mp3", directory=tmp_path / "entrada")
    bad = mp3_factory(name="b.mp3", directory=tmp_path / "entrada")

    results = organize_files(
        [good, bad],
        tmp_path / "salida",
        template="{artist}/{album}/{title}",
    )

    assert all(result.error is None for result in results)


def test_render_relative_path_usa_artista_principal(
    mp3_factory: Callable[..., Path],
) -> None:
    path = mp3_factory(artist="A feat. B", album="Album", title="Tema", track="3")

    relative = render_relative_path("{primary_artist}/{album}/{track:02} - {title}", path)

    assert relative == Path("A", "Album", "03 - Tema.mp3")


def test_render_relative_path_conserva_artista_completo(
    mp3_factory: Callable[..., Path],
) -> None:
    path = mp3_factory(artist="A feat. B", title="Tema")

    relative = render_relative_path("{artist_full}/{title}", path)

    assert relative == Path("A feat. B", "Tema.mp3")
