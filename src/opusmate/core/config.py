"""Configuración persistente del usuario (TOML)."""

from __future__ import annotations

import dataclasses
import json
import os
from collections.abc import Mapping
from dataclasses import dataclass
from pathlib import Path
from typing import Any

from opusmate.core.formats import FORMATS
from opusmate.core.naming import DEFAULT_TEMPLATE
from opusmate.core.presets import DEFAULT_BITRATE
from opusmate.core.replaygain import (
    DEFAULT_TARGET_LUFS,
    MAX_TARGET_LUFS,
    MIN_TARGET_LUFS,
)

try:  # Python >= 3.11
    import tomllib
except ModuleNotFoundError:  # pragma: no cover - solo en Python 3.10
    import tomli as tomllib

CONFIG_KEYS: tuple[str, ...] = (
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
)


def config_path() -> Path:
    """Ruta del archivo de ajustes del usuario."""
    override = os.environ.get("OPUSMATE_CONFIG")
    if override:
        return Path(override).expanduser()
    appdata = os.environ.get("APPDATA")
    if appdata:
        return Path(appdata) / "opusmate" / "config.toml"
    xdg = os.environ.get("XDG_CONFIG_HOME")
    base = Path(xdg) if xdg else Path.home() / ".config"
    return base / "opusmate" / "config.toml"


@dataclass(frozen=True)
class Config:
    """Ajustes que la CLI usa como valores por defecto."""

    bitrate: int = DEFAULT_BITRATE
    format: str = "opus"
    jobs: int | None = None
    normalize: bool = True
    clean_tags: bool = True
    copy_covers: bool = True
    target_lufs: float = DEFAULT_TARGET_LUFS
    template: str = DEFAULT_TEMPLATE
    output: str | None = None
    rules: str | None = None
    theme: str = "system"

    def to_dict(self) -> dict[str, Any]:
        return dataclasses.asdict(self)

    @classmethod
    def from_dict(cls, data: Mapping[str, Any]) -> Config:
        """Valida y construye una configuración desde un diccionario."""
        values: Mapping[str, Any] = data.get("opusmate", data)
        unknown = set(values) - set(CONFIG_KEYS)
        if unknown:
            names = ", ".join(sorted(unknown))
            raise ValueError(f"Claves desconocidas en la configuración: {names}")
        defaults = cls()
        config = cls(
            bitrate=int(values.get("bitrate", defaults.bitrate)),
            format=str(values.get("format", defaults.format)).lower(),
            jobs=_optional_int(values.get("jobs", defaults.jobs)),
            normalize=_as_bool(values.get("normalize", defaults.normalize)),
            clean_tags=_as_bool(values.get("clean_tags", defaults.clean_tags)),
            copy_covers=_as_bool(values.get("copy_covers", defaults.copy_covers)),
            target_lufs=float(values.get("target_lufs", defaults.target_lufs)),
            template=str(values.get("template", defaults.template)),
            output=_optional_str(values.get("output", defaults.output)),
            rules=_optional_str(values.get("rules", defaults.rules)),
            theme=str(values.get("theme", defaults.theme)).lower(),
        )
        return validate_config(config)


def _as_bool(value: Any) -> bool:
    if isinstance(value, bool):
        return value
    if isinstance(value, str):
        lowered = value.strip().lower()
        if lowered in {"1", "true", "yes", "si", "sí", "on"}:
            return True
        if lowered in {"0", "false", "no", "off"}:
            return False
    return bool(value)


def _optional_int(value: Any) -> int | None:
    if value is None or value == "":
        return None
    if isinstance(value, str) and value.strip().lower() in {"auto", "none", "ninguno"}:
        return None
    return int(value)


def _optional_str(value: Any) -> str | None:
    if value is None:
        return None
    text = str(value).strip()
    return text or None


def validate_config(config: Config) -> Config:
    """Comprueba los valores y devuelve la configuración normalizada."""
    if config.bitrate <= 0:
        raise ValueError("'bitrate' debe ser mayor que 0")
    if config.format not in FORMATS:
        available = ", ".join(FORMATS)
        raise ValueError(f"'format' debe ser uno de: {available}")
    if config.jobs is not None and config.jobs < 1:
        raise ValueError("'jobs' debe ser mayor o igual que 1")
    if not MIN_TARGET_LUFS <= config.target_lufs <= MAX_TARGET_LUFS:
        raise ValueError(
            f"'target_lufs' debe estar entre {MIN_TARGET_LUFS:g} y {MAX_TARGET_LUFS:g}"
        )
    if not config.template.strip():
        raise ValueError("'template' no puede estar vacío")
    if config.theme not in {"system", "light", "dark"}:
        raise ValueError("'theme' debe ser system, light o dark")
    return config


def load_config(path: Path | str | None = None) -> Config:
    """Carga la configuración; si no existe, usa los valores por defecto."""
    target = Path(path).expanduser() if path else config_path()
    if not target.is_file():
        return Config()
    try:
        with target.open("rb") as handle:
            data = tomllib.load(handle)
    except OSError as exc:
        raise ValueError(f"No se pudo leer la configuración {target}: {exc}") from exc
    except tomllib.TOMLDecodeError as exc:
        raise ValueError(f"TOML inválido en {target}: {exc}") from exc
    return Config.from_dict(data)


def _toml_value(value: Any) -> str:
    if isinstance(value, bool):
        return "true" if value else "false"
    if isinstance(value, (int, float)):
        return f"{value:g}"
    return json.dumps(str(value), ensure_ascii=False)


def save_config(config: Config, path: Path | str | None = None) -> Path:
    """Guarda la configuración y devuelve la ruta escrita."""
    target = Path(path).expanduser() if path else config_path()
    target.parent.mkdir(parents=True, exist_ok=True)
    lines = ["# Configuración de opusmate", ""]
    for key in CONFIG_KEYS:
        value = getattr(config, key)
        if value is None:
            continue
        lines.append(f"{key} = {_toml_value(value)}")
    target.write_text("\n".join(lines) + "\n", encoding="utf-8")
    return target


def _parse_value(key: str, raw: str) -> Any:
    text = raw.strip()
    if key in {"normalize", "clean_tags", "copy_covers"}:
        return _as_bool(text)
    if key == "bitrate":
        return int(text)
    if key == "jobs":
        return _optional_int(text)
    if key == "target_lufs":
        return float(text)
    if key == "format":
        return text.lower()
    return text


def set_config_value(
    config: Config,
    key: str,
    raw: str,
) -> Config:
    """Devuelve una configuración nueva con ``key`` actualizada y validada."""
    name = key.strip().lower()
    if name not in CONFIG_KEYS:
        available = ", ".join(CONFIG_KEYS)
        raise ValueError(f"Clave desconocida {key!r}. Disponibles: {available}")
    if name in {"format", "bitrate", "jobs", "target_lufs"} or name in {
        "normalize",
        "clean_tags",
        "copy_covers",
    }:
        value = _parse_value(name, raw)
    elif name in {"output", "rules"}:
        value = _optional_str(raw)
    elif name == "theme":
        value = raw.strip().lower()
    else:
        value = raw
    return validate_config(dataclasses.replace(config, **{name: value}))
