"""Tests de detección y limpieza de marcas de agua."""

from __future__ import annotations

from collections.abc import Callable
from pathlib import Path

import pytest

from opusmate.core.metatags import first_value, read_tags
from opusmate.core.watermarks import (
    WatermarkRules,
    apply_watermarks,
    clean_text,
    detect_watermarks,
    load_watermark_rules,
)


def test_detecta_urls_y_frases_tipicas(
    mp3_factory: Callable[..., Path],
) -> None:
    path = mp3_factory(
        comment="https://spotdown.org/abc",
        description="downloaded from example.com",
    )

    hits = detect_watermarks([path])
    fields = {(hit.field, hit.reason) for hit in hits}

    assert ("comment", "patrón") in fields
    assert ("description", "patrón") in fields


def test_detecta_marcas_en_el_nombre(mp3_factory: Callable[..., Path]) -> None:
    path = mp3_factory(name="Tema [y2mate.com].mp3")

    hits = detect_watermarks([path])

    assert any(hit.field == "nombre de archivo" for hit in hits)


def test_no_detecta_texto_limpio(mp3_factory: Callable[..., Path]) -> None:
    path = mp3_factory(comment="Una nota normal", description=None)
    assert detect_watermarks([path]) == []


def test_lista_blanca_evita_falsos_positivos(
    mp3_factory: Callable[..., Path],
) -> None:
    path = mp3_factory(description="downloaded from example.com")
    rules = WatermarkRules(
        whitelist=("downloaded from example.com",),
    )

    assert detect_watermarks([path], rules=rules) == []


def test_detecta_textos_repetidos(
    mp3_factory: Callable[..., Path],
) -> None:
    files = [
        mp3_factory(
            name=f"tema-{index}.mp3",
            album=None,
            comment="Promocion oficial",
        )
        for index in range(3)
    ]

    hits = detect_watermarks(files, rules=WatermarkRules(min_repeats=3))
    repeated = [hit for hit in hits if hit.reason.startswith("repetido")]

    assert len(repeated) == 3
    assert all(hit.field == "comment" for hit in repeated)


def test_repite_por_debajo_del_umbral_no_marca(
    mp3_factory: Callable[..., Path],
) -> None:
    files = [
        mp3_factory(name=f"tema-{index}.mp3", album=None, comment="Promo") for index in range(2)
    ]

    assert detect_watermarks(files) == []


def test_clean_text_quita_la_marca() -> None:
    assert clean_text("Mira https://example.com/x ahora") == "Mira ahora"
    assert clean_text("Tema [y2mate.com]") == "Tema"
    assert clean_text("Tema (Official Video)") == "Tema (Official Video)"


def test_apply_dry_run_y_real(mp3_factory: Callable[..., Path]) -> None:
    path = mp3_factory(comment="https://spotdown.org/x", description="downloaded from example.com")

    simulated = apply_watermarks([path], clean_filenames=False, dry_run=True)

    assert simulated[0].changed is True
    assert first_value(read_tags(path), "comment") == "https://spotdown.org/x"

    applied = apply_watermarks([path], clean_filenames=False)

    assert applied[0].changed is True
    tags = read_tags(path)
    assert "comment" not in tags
    assert "description" not in tags


def test_apply_limpia_el_nombre(mp3_factory: Callable[..., Path]) -> None:
    path = mp3_factory(name="Tema [y2mate.com].mp3", comment=None, description=None)

    results = apply_watermarks([path], clean_filenames=True)
    renamed = path.with_name("Tema.mp3")

    assert results[0].renamed_to == renamed
    assert renamed.is_file()
    assert not path.exists()


def test_apply_no_renombra_con_dry_run(
    mp3_factory: Callable[..., Path],
) -> None:
    path = mp3_factory(name="Tema [y2mate.com].mp3", comment=None, description=None)

    results = apply_watermarks([path], clean_filenames=True, dry_run=True)

    assert results[0].renamed_to is not None
    assert path.is_file()


def test_rules_desde_toml(tmp_path: Path) -> None:
    rules_path = tmp_path / "rules.toml"
    rules_path.write_text(
        """
[watermarks]
patterns = ["\\\\[PROMO\\\\]"]
whitelist = ["promo permitida"]
frequency_fields = ["comment"]
min_repeats = 4
""",
        encoding="utf-8",
    )

    rules = load_watermark_rules(rules_path)

    assert rules.patterns == (r"\[PROMO\]",)
    assert rules.whitelist == ("promo permitida",)
    assert rules.frequency_fields == ("comment",)
    assert rules.min_repeats == 4


def test_rules_validan_regex_y_umbral() -> None:
    with pytest.raises(ValueError, match="inválida"):
        WatermarkRules.from_dict({"patterns": ["("]})
    with pytest.raises(ValueError, match="inválida"):
        WatermarkRules.from_dict({"whitelist": ["("]})
    with pytest.raises(ValueError, match="min_repeats"):
        WatermarkRules.from_dict({"min_repeats": 1})
    with pytest.raises(ValueError, match="patterns"):
        WatermarkRules.from_dict({"patterns": []})
