"""Calidades de conversión: bitrates fijos y modo personalizado."""

from __future__ import annotations

# Bitrates que se ofrecen como preset. El valor por defecto es 128 kbps.
DEFAULT_BITRATE = 128
QUALITY_PRESETS: tuple[int, ...] = (64, 96, 128, 160, 192, 256)
CUSTOM_PRESET = "personalizado"
PRESETS: dict[str, int] = {str(kbps): kbps for kbps in QUALITY_PRESETS}
PRESET_CHOICES: tuple[str, ...] = (*PRESETS, CUSTOM_PRESET)

_CUSTOM_ALIASES = {CUSTOM_PRESET, "custom"}

# Nombres históricos que aún usa la interfaz gráfica. La CLI solo anuncia los
# presets numéricos, pero se mantienen para no romper versiones anteriores.
_LEGACY_PRESETS: dict[str, int] = {
    "ahorro": 64,
    "movil": 96,
    "calidad": 160,
}


def _normalize_preset(preset: str | int | None) -> str | None:
    if preset is None:
        return None
    return str(preset).strip().lower()


def resolve_bitrate(preset: str | int | None = None, kbps: int | None = None) -> int:
    """Resuelve el bitrate final a partir de un preset y/o un valor manual.

    - Un preset numérico (``64``...``256``) o su nombre como texto.
    - ``personalizado`` exige ``--kbps``.
    - Sin preset ni bitrate se usa 128 kbps.
    """
    name = _normalize_preset(preset)

    if name in _CUSTOM_ALIASES:
        if kbps is None:
            raise ValueError("El preset personalizado necesita --kbps")
        if kbps <= 0:
            raise ValueError("El bitrate debe ser mayor que 0")
        return kbps

    if name is not None and name in PRESETS:
        if kbps is not None:
            raise ValueError("Usa un preset o --kbps, pero no ambos a la vez")
        return PRESETS[name]

    if name is not None and name in _LEGACY_PRESETS:
        if kbps is not None:
            raise ValueError("Usa un preset o --kbps, pero no ambos a la vez")
        return _LEGACY_PRESETS[name]

    if name is not None:
        available = ", ".join(PRESET_CHOICES)
        raise ValueError(f"Preset desconocido {preset!r}. Disponibles: {available}")

    if kbps is None:
        return DEFAULT_BITRATE
    if kbps <= 0:
        raise ValueError("El bitrate debe ser mayor que 0")
    return kbps
