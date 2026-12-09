"""Tests de la configuración persistente."""

from __future__ import annotations

from pathlib import Path

import pytest

from opusmate.core.config import (
    CONFIG_KEYS,
    Config,
    config_path,
    load_config,
    save_config,
    set_config_value,
    validate_config,
)


def test_config_path_respeta_la_variable_de_entorno(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    target = tmp_path / "personal" / "config.toml"
    monkeypatch.setenv("OPUSMATE_CONFIG", str(target))
    assert config_path() == target


def test_sin_archivo_devuelve_los_valores_por_defecto(tmp_path: Path) -> None:
    config = load_config(tmp_path / "no-existe.toml")
    assert config == Config()
    assert config.bitrate == 128
    assert config.format == "opus"


def test_guardar_y_cargar_conserva_los_valores(tmp_path: Path) -> None:
    target = tmp_path / "config.toml"
    original = Config(
        bitrate=192,
        format="flac",
        jobs=2,
        normalize=False,
        clean_tags=False,
        copy_covers=False,
        target_lufs=-16.0,
        template="{artist}/{title}",
        output=str(tmp_path / "salida"),
    )

    save_config(original, target)

    assert load_config(target) == original
    assert "bitrate = 192" in target.read_text(encoding="utf-8")


def test_seccion_opusmate_es_opcional(tmp_path: Path) -> None:
    target = tmp_path / "config.toml"
    target.write_text('[opusmate]\nbitrate = 96\nformat = "mp3"\n', encoding="utf-8")

    config = load_config(target)

    assert config.bitrate == 96
    assert config.format == "mp3"


def test_claves_desconocidas_son_error(tmp_path: Path) -> None:
    target = tmp_path / "config.toml"
    target.write_text('color = "azul"\n', encoding="utf-8")

    with pytest.raises(ValueError, match="desconocidas"):
        load_config(target)


def test_format_invalido_es_error() -> None:
    with pytest.raises(ValueError, match="format"):
        Config.from_dict({"format": "wav"})


def test_jobs_y_lufs_se_validan() -> None:
    with pytest.raises(ValueError, match="jobs"):
        Config.from_dict({"jobs": 0})
    with pytest.raises(ValueError, match="target_lufs"):
        Config.from_dict({"target_lufs": 0})


def test_plantilla_vacia_es_error() -> None:
    with pytest.raises(ValueError, match="template"):
        validate_config(Config(template="   "))


def test_set_config_value_tipado() -> None:
    config = Config()
    config = set_config_value(config, "bitrate", "256")
    config = set_config_value(config, "normalize", "no")
    config = set_config_value(config, "target_lufs", "-20")
    config = set_config_value(config, "jobs", "auto")
    config = set_config_value(config, "output", "")

    assert config.bitrate == 256
    assert config.normalize is False
    assert config.target_lufs == -20.0
    assert config.jobs is None
    assert config.output is None


def test_set_config_value_clave_desconocida() -> None:
    with pytest.raises(ValueError, match="Disponibles"):
        set_config_value(Config(), "color", "azul")


def test_config_persiste_reglas_y_tema(tmp_path: Path) -> None:
    target = tmp_path / "config.toml"
    original = Config(rules=str(tmp_path / "rules.toml"), theme="dark")

    save_config(original, target)

    assert load_config(target) == original
    with pytest.raises(ValueError, match="theme"):
        Config.from_dict({"theme": "azul"})


def test_config_keys_es_estable() -> None:
    assert set(CONFIG_KEYS) == {
        "bitrate",
        "format",
        "jobs",
        "normalize",
        "clean_tags",
        "copy_covers",
        "target_lufs",
        "template",
        "output",
        "rules",
        "theme",
    }
