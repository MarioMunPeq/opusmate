"""Tests de normalización, autorrelleno y auditoría de metadatos."""

from __future__ import annotations

from collections.abc import Callable
from pathlib import Path

import pytest

from opusmate.core.metadata import (
    DEFAULT_UNWANTED,
    TextRules,
    batch_update,
    find_incomplete,
    normalize_tags,
    normalize_text,
    parse_filename,
    prune_tags,
    tags_from_filename,
    tags_to_filename,
)
from opusmate.core.metatags import first_value, read_tags


@pytest.mark.parametrize(
    ("original", "esperado"),
    [
        ("Tema (Official Video)", "Tema"),
        ("Tema [Lyrics]", "Tema"),
        ("Tema (Audio)", "Tema"),
        ("Tema [Official Music Video]", "Tema"),
        ("Tema 1080p", "Tema"),
        ("Tema (HD)", "Tema"),
        ("Tema - Official Video", "Tema"),
        ("Tema (Video Oficial)", "Tema"),
    ],
)
def test_normalize_text_quita_ruido(original: str, esperado: str) -> None:
    assert normalize_text(original) == esperado


def test_normalize_text_compacta_espacios() -> None:
    assert normalize_text("  Hola    mundo  ") == "Hola Mundo"


def test_normalize_text_no_toca_texto_limpio() -> None:
    assert normalize_text("Artista - Tema") == "Artista - Tema"


def test_normalize_text_casing() -> None:
    assert normalize_text("hola mundo", TextRules(casing="sentence")) == "Hola mundo"
    assert normalize_text("HOLA MUNDO", TextRules(casing="lower")) == "hola mundo"
    assert normalize_text("hola mundo", TextRules(casing="upper")) == "HOLA MUNDO"
    assert normalize_text("hola mundo", TextRules(casing="none")) == "hola mundo"


def test_normalize_text_title_con_palabras_pequenas() -> None:
    assert normalize_text("the dark side of the moon") == "The Dark Side of the Moon"


def test_text_rules_desde_toml(tmp_path: Path) -> None:
    rules_path = tmp_path / "rules.toml"
    rules_path.write_text(
        """
[text]
casing = "lower"
noise_patterns = ["\\\\[PROMO\\\\]"]
small_words = ["de"]
""",
        encoding="utf-8",
    )

    rules = TextRules.from_file(rules_path)

    assert normalize_text("Tema [PROMO]", rules) == "tema"


def test_text_rules_validan_entradas() -> None:
    with pytest.raises(ValueError, match="casing"):
        TextRules.from_dict({"casing": "capitalize"})
    with pytest.raises(ValueError, match="inválida"):
        TextRules.from_dict({"noise_patterns": ["("]})
    with pytest.raises(ValueError, match="small_words"):
        TextRules.from_dict({"small_words": "de"})


def test_parse_filename() -> None:
    assert parse_filename("Artista - Tema", "{artist} - {title}") == {
        "artist": "Artista",
        "title": "Tema",
    }
    assert parse_filename("03. Artista - Tema", "{track}. {artist} - {title}") == {
        "track": "03",
        "artist": "Artista",
        "title": "Tema",
    }


def test_parse_filename_sin_coincidencia() -> None:
    assert parse_filename("Tema", "{artist} - {title}") == {}


def test_parse_filename_rechaza_campo_desconocido() -> None:
    with pytest.raises(ValueError, match="desconocido"):
        parse_filename("x", "{artista}")


def test_autofill_rellena_solo_lo_que_falta(mp3_factory: Callable[..., Path]) -> None:
    path = mp3_factory(
        name="Nuevo Artista - Nueva Cancion.mp3",
        artist=None,
        title="Antiguo",
        album=None,
    )

    results = tags_from_filename([path])
    tags = read_tags(path)

    assert len(results) == 1
    assert results[0].parsed == {"artist": "Nuevo Artista", "title": "Nueva Cancion"}
    assert results[0].updated == ["artist"]
    assert first_value(tags, "artist") == "Nuevo Artista"
    assert first_value(tags, "title") == "Antiguo"


def test_autofill_puede_sobrescribir(mp3_factory: Callable[..., Path]) -> None:
    path = mp3_factory(name="Otro - Distinto.mp3")

    results = tags_from_filename([path], overwrite=True)

    assert results[0].updated == ["artist", "title"]
    assert first_value(read_tags(path), "title") == "Distinto"


def test_rename_usa_los_tags(mp3_factory: Callable[..., Path]) -> None:
    path = mp3_factory(name="pista.mp3", artist="Artista", title="Tema")

    results = tags_to_filename([path])
    renamed = path.with_name("Artista - Tema.mp3")

    assert results[0].changed is True
    assert results[0].destination == renamed
    assert renamed.is_file()
    assert not path.exists()


def test_rename_dry_run_no_toca_archivos(
    mp3_factory: Callable[..., Path],
) -> None:
    path = mp3_factory(name="pista.mp3", artist="Artista", title="Tema")

    results = tags_to_filename([path], dry_run=True)

    assert results[0].changed is True
    assert path.is_file()
    assert not path.with_name("Artista - Tema.mp3").exists()


def test_rename_dry_run_resuelve_colisiones_en_el_lote(
    mp3_factory: Callable[..., Path],
) -> None:
    first = mp3_factory(name="a.mp3", artist="Artista", title="Tema")
    second = mp3_factory(name="b.mp3", artist="Artista", title="Tema")

    results = tags_to_filename([first, second], dry_run=True)

    assert results[0].destination == first.with_name("Artista - Tema.mp3")
    assert results[1].destination == first.with_name("Artista - Tema (2).mp3")
    assert first.is_file()
    assert second.is_file()


def test_rename_acepta_numero_de_pista_y_artista_principal(
    mp3_factory: Callable[..., Path],
) -> None:
    path = mp3_factory(name="pista.mp3", artist="A feat. B", title="Tema", track="3")

    results = tags_to_filename(
        [path], template="{track:02} - {primary_artist} - {title}", dry_run=True
    )

    assert results[0].destination == path.with_name("03 - A - Tema.mp3")


def test_rename_con_plantilla_invalida(mp3_factory: Callable[..., Path]) -> None:
    path = mp3_factory(name="pista.mp3")

    results = tags_to_filename([path], template="{desconocido}")

    assert results[0].changed is False
    assert "Campo desconocido" in (results[0].error or "")


def test_find_incomplete(mp3_factory: Callable[..., Path]) -> None:
    completo = mp3_factory(name="completo.mp3")
    incompleto = mp3_factory(name="incompleto.mp3", album=None)

    entries = find_incomplete([completo, incompleto])
    missing = find_incomplete([completo], required=("genre",))

    assert [entry.path for entry in entries] == [incompleto]
    assert entries[0].missing == ["album"]
    assert len(missing) == 1
    assert missing[0].missing == ["genre"]


def test_prune_elimina_campos_indicados(
    mp3_factory: Callable[..., Path],
) -> None:
    path = mp3_factory(comment="hola", description="texto")

    results = prune_tags([path], remove=DEFAULT_UNWANTED)
    tags = read_tags(path)

    assert results[0][1].changed is True
    assert "comment" not in tags
    assert "description" not in tags
    assert first_value(tags, "artist") == "Artista"


def test_prune_sin_cambios(mp3_factory: Callable[..., Path]) -> None:
    path = mp3_factory(comment=None, description=None)
    results = prune_tags([path])
    assert results[0][1].changed is False


def test_batch_update(mp3_factory: Callable[..., Path]) -> None:
    first = mp3_factory(name="a.mp3")
    second = mp3_factory(name="b.mp3")

    results = batch_update([first, second], {"genre": "Jazz"})

    assert all(result.changed for _, result in results)
    assert first_value(read_tags(first), "genre") == "Jazz"
    assert first_value(read_tags(second), "genre") == "Jazz"


def test_normalize_tags_cambia_el_texto(
    mp3_factory: Callable[..., Path],
) -> None:
    path = mp3_factory(title="tema (official video) hd")

    changes = normalize_tags([path], fields=("title",))

    assert len(changes) == 1
    assert changes[0].before == "tema (official video) hd"
    assert changes[0].after == "Tema"
    assert first_value(read_tags(path), "title") == "Tema"


def test_normalize_tags_dry_run(mp3_factory: Callable[..., Path]) -> None:
    path = mp3_factory(title="tema (official video)")

    changes = normalize_tags([path], fields=("title",), dry_run=True)

    assert changes[0].after == "Tema"
    assert first_value(read_tags(path), "title") == "tema (official video)"
