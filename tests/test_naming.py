"""Tests de plantillas y nombres de archivo."""

from __future__ import annotations

from pathlib import Path

import pytest

from opusmate.core.naming import (
    DEFAULT_TEMPLATE,
    MAX_NAME_LENGTH,
    build_destination,
    render_filename,
    sanitize_filename,
)
from opusmate.core.tags import TrackMetadata


def test_nombre_por_defecto_artista_y_titulo() -> None:
    metadata = TrackMetadata(artist="Artista", title="Tema")
    assert render_filename(DEFAULT_TEMPLATE, metadata, Path("x.mp3")) == "Artista - Tema"


def test_nombre_sin_artista() -> None:
    metadata = TrackMetadata(title="Solo titulo")
    assert render_filename(DEFAULT_TEMPLATE, metadata, Path("x.mp3")) == "Solo titulo"


def test_nombre_limpia_caracteres_invalidos() -> None:
    metadata = TrackMetadata(artist="AC/DC", title='Back: in "Black"?')
    result = render_filename(DEFAULT_TEMPLATE, metadata, Path("x.mp3"))
    assert result == "AC-DC - Back- in Black"


def test_nombre_sin_titulo_usa_el_archivo_y_quita_numero() -> None:
    metadata = TrackMetadata(artist="Artista")
    result = render_filename(DEFAULT_TEMPLATE, metadata, Path("01 - Mi cancion.mp3"))
    assert result == "Mi cancion"


def test_nombre_con_plantilla_personalizada() -> None:
    metadata = TrackMetadata(artist="A", title="T", album="Album", track="3")
    result = render_filename("{track}. {artist} - {title} ({album})", metadata, Path("x.mp3"))
    assert result == "3. A - T (Album)"


def test_nombre_original_disponible_en_plantilla() -> None:
    metadata = TrackMetadata(title="Tema")
    result = render_filename("{original} - {title}", metadata, Path("archivo.mp3"))
    assert result == "archivo - Tema"


def test_nombre_rechaza_campo_desconocido() -> None:
    with pytest.raises(ValueError, match="desconocido"):
        render_filename("{bogus}", TrackMetadata(), Path("x.mp3"))


def test_nombre_se_trunca() -> None:
    metadata = TrackMetadata(title="a" * 300)
    result = render_filename(DEFAULT_TEMPLATE, metadata, Path("x.mp3"))
    assert len(result) <= MAX_NAME_LENGTH


def test_sanitize_filename_quita_separadores_de_ruta() -> None:
    assert sanitize_filename("a/b\\c:d") == "a-b-c-d"


def test_destino_conserva_subcarpetas(tmp_path: Path) -> None:
    root = tmp_path / "music"
    source = root / "Artista" / "Album" / "01 - Tema.mp3"
    source.parent.mkdir(parents=True)
    source.write_bytes(b"")

    destination = build_destination(source, root, tmp_path / "out")

    assert destination == tmp_path / "out" / "Artista" / "Album" / "Tema.opus"
