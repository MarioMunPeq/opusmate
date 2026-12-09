"""Comprueba que el TOML de ejemplo sigue siendo válido y combinable."""

from __future__ import annotations

from pathlib import Path

from opusmate.core.metadata import load_text_rules
from opusmate.core.tags import load_rules
from opusmate.core.watermarks import load_watermark_rules

EXAMPLE = Path(__file__).resolve().parent.parent / "rules.example.toml"


def test_el_toml_de_ejemplo_carga_en_los_tres_modulos() -> None:
    cleanup = load_rules(EXAMPLE)
    watermarks = load_watermark_rules(EXAMPLE)
    text = load_text_rules(EXAMPLE)

    assert cleanup.patterns
    assert watermarks.patterns
    assert watermarks.min_repeats >= 2
    assert text.noise_patterns
    assert text.casing == "title"
