"""Tests de limpieza de tags y reglas TOML."""

from __future__ import annotations

from pathlib import Path

from mutagen.id3 import COMM, TIT2, TXXX

from opusmate.core.tags import (
    CleanupRules,
    clean_mapping,
    load_rules,
    strip_marks,
)


def test_strip_marks_elimina_spotdown_y_compacta_espacios() -> None:
    original = "Cancion https://open.spotdown.org/abc123  "
    assert strip_marks(original) == "Cancion"


def test_strip_marks_elimina_marcas_entre_corchetes() -> None:
    assert strip_marks("Tema [spotdownloader.com]") == "Tema"
    assert strip_marks("Tema [y2mate.com]") == "Tema"


def test_strip_marks_no_toca_texto_limpio() -> None:
    # Sin marcas se conserva el texto tal cual, incluidos espacios.
    assert strip_marks("  Artista - Tema  ") == "  Artista - Tema  "


def test_clean_mapping_actualiza_y_borra_campos_libres() -> None:
    tags: dict[str, list[str]] = {
        "title": ["Tema [y2mate.com]"],
        "comment": ["https://spotdown.org/x"],
        "artist": ["Artista"],
        "picture": ["no se debe tocar"],
    }

    result = clean_mapping(tags, CleanupRules.default())

    assert tags["title"] == ["Tema"]
    assert "comment" not in tags
    assert tags["artist"] == ["Artista"]
    assert tags["picture"] == ["no se debe tocar"]
    assert result.changed is True
    assert result.removed == ["comment"]
    assert result.updated == ["title"]


def test_clean_mapping_conserva_campos_no_libres_vacios() -> None:
    # El script original no borra un álbum que queda vacío tras limpiar.
    tags = {"album": ["https://spotdown.org/x"]}
    result = clean_mapping(tags, CleanupRules.default())
    assert tags["album"] == ["https://spotdown.org/x"]
    assert result.changed is False


def test_clean_mapping_ignora_valores_no_string() -> None:
    tags: dict[str, object] = {"title": ["Tema [y2mate.com]"], "custom": [123]}
    result = clean_mapping(tags, CleanupRules.default())  # type: ignore[arg-type]
    assert tags["title"] == ["Tema"]
    assert tags["custom"] == [123]
    assert result.updated == ["title"]


def test_clean_mapping_limpia_frames_id3() -> None:
    from mutagen.id3 import ID3

    tags = ID3()
    tags.add(TIT2(encoding=3, text=["Tema [y2mate.com]"]))
    tags.add(COMM(encoding=3, lang="eng", desc="", text=["https://spotdown.org/x"]))
    tags.add(TXXX(encoding=3, desc="url", text=["https://spotdown.org/x"]))

    result = clean_mapping(tags, CleanupRules.default())

    assert tags.getall("TIT2")[0].text == ["Tema"]
    assert tags.getall("COMM") == []
    assert tags.getall("TXXX:url") == []
    assert result.removed == ["COMM::eng", "TXXX:url"]
    assert result.updated == ["TIT2"]


def test_clean_mapping_usa_keys_no_iteracion_de_items() -> None:
    """OggOpus itera como pares (clave, valor); debe usarse ``keys()``."""

    class TupleIterDict(dict[str, list[str]]):
        def __iter__(self):  # type: ignore[override]
            return iter(self.items())

    tags = TupleIterDict({"title": ["Tema [y2mate.com]"], "comment": ["https://spotdown.org/x"]})
    result = clean_mapping(tags, CleanupRules.default())
    assert tags["title"] == ["Tema"]
    assert "comment" not in tags
    assert result.changed is True


def test_load_rules_desde_toml(tmp_path: Path) -> None:
    rules_path = tmp_path / "rules.toml"
    rules_path.write_text(
        'patterns = ["\\\\[PROMO\\\\]"]\nfree_fields = ["comment"]\ntrim_chars = " ._-"\n',
        encoding="utf-8",
    )

    rules = load_rules(rules_path)

    assert strip_marks("Tema [PROMO]", rules) == "Tema"
    assert "comment" in rules.free_fields


def test_rules_admite_seccion_cleanup() -> None:
    rules = CleanupRules.from_dict(
        {
            "cleanup": {
                "patterns": [r"\[TEST\]"],
                "free_fields": ["comment"],
            }
        }
    )
    assert strip_marks("Hola [TEST]", rules) == "Hola"


def test_rules_rechaza_claves_desconocidas() -> None:
    try:
        CleanupRules.from_dict({"pattern": ["x"]})
    except ValueError as exc:
        assert "desconocidas" in str(exc)
    else:  # pragma: no cover
        raise AssertionError("Debía lanzar ValueError")


def test_rules_rechaza_regex_invalida() -> None:
    try:
        CleanupRules.from_dict({"patterns": ["("]})
    except ValueError as exc:
        assert "inválida" in str(exc)
    else:  # pragma: no cover
        raise AssertionError("Debía lanzar ValueError")
