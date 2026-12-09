"""Tests de lectura y escritura de tags entre formatos."""

from __future__ import annotations

from collections.abc import Callable
from pathlib import Path

from mutagen.id3 import ID3, TXXX

from opusmate.core.metatags import (
    canonical_field,
    first_value,
    read_tags,
    write_tags,
)


def test_lee_los_tags_de_un_mp3(mp3_factory: Callable[..., Path]) -> None:
    path = mp3_factory(
        artist="Artista",
        title="Tema",
        album="Album",
        genre="Pop",
        year="1999",
        track="3",
        comment="hola",
        description="descripcion",
    )

    tags = read_tags(path)

    assert tags["artist"] == ["Artista"]
    assert tags["title"] == ["Tema"]
    assert tags["album"] == ["Album"]
    assert tags["genre"] == ["Pop"]
    assert tags["year"] == ["1999"]
    assert tags["track"] == ["3"]
    assert tags["comment"] == ["hola"]
    assert tags["description"] == ["descripcion"]


def test_first_value_y_alias(mp3_factory: Callable[..., Path]) -> None:
    path = mp3_factory(year="2001")

    tags = read_tags(path)

    assert first_value(tags, "year") == "2001"
    assert first_value(tags, "date") == "2001"
    assert first_value(tags, "inexistente") == ""
    assert canonical_field("DATE") == "year"
    assert canonical_field("tracknumber") == "track"
    assert canonical_field("www") == "website"


def test_dry_run_no_escribe(mp3_factory: Callable[..., Path]) -> None:
    path = mp3_factory(title="Antes")

    result = write_tags(path, {"title": "Después"}, dry_run=True)

    assert result.changed is True
    assert result.updated == ["title"]
    assert first_value(read_tags(path), "title") == "Antes"


def test_edita_solo_los_campos_indicados(mp3_factory: Callable[..., Path]) -> None:
    path = mp3_factory(artist="Artista", title="Tema", album="Album")

    result = write_tags(path, {"artist": "Nuevo", "track": "7"})
    tags = read_tags(path)

    assert result.changed is True
    assert sorted(result.updated) == ["artist", "track"]
    assert tags["artist"] == ["Nuevo"]
    assert tags["track"] == ["7"]
    assert tags["title"] == ["Tema"]
    assert tags["album"] == ["Album"]


def test_valor_none_elimina_el_campo(mp3_factory: Callable[..., Path]) -> None:
    path = mp3_factory(comment="hola", description="texto")

    result = write_tags(path, {"comment": None, "description": None})

    assert result.changed is True
    assert sorted(result.removed) == ["comment", "description"]
    assert "comment" not in read_tags(path)
    assert "description" not in read_tags(path)


def test_sin_cambios_no_marca_el_archivo(mp3_factory: Callable[..., Path]) -> None:
    path = mp3_factory(title="Tema")
    result = write_tags(path, {"title": "Tema"})
    assert result.changed is False
    assert result.updated == []


def test_archivo_roto_devuelve_error(tmp_path: Path) -> None:
    path = tmp_path / "roto.mp3"
    path.write_bytes(b"no es audio")

    result = write_tags(path, {"title": "Tema"})

    assert result.changed is False
    assert result.error is not None


def test_read_tags_de_archivo_inexistente(tmp_path: Path) -> None:
    assert read_tags(tmp_path / "no-existe.mp3") == {}


def test_campos_multivalor_se_conservan(mp3_factory: Callable[..., Path]) -> None:
    path = mp3_factory(title="Tema")
    audio = ID3(path)
    audio.add(TXXX(encoding=3, desc="custom", text=["uno", "dos"]))
    audio.save(path)

    assert read_tags(path)["custom"] == ["uno", "dos"]
