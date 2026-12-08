"""Perfiles de calidad para la conversión a Opus."""

from __future__ import annotations

from dataclasses import dataclass

# Bitrate histórico del script original. Se usa cuando no se indica preset ni
# bitrate manual.
DEFAULT_BITRATE = 128


@dataclass(frozen=True)
class Preset:
    """Preset de conversión con su bitrate en kbps."""

    name: str
    kbps: int
    description: str


PRESETS: dict[str, Preset] = {
    "movil": Preset("movil", 96, "Buen equilibrio para el móvil y auriculares normales."),
    "calidad": Preset("calidad", 160, "Más margen para equipos decentes; archivos algo mayores."),
    "ahorro": Preset("ahorro", 64, "Archivos pequeños para podcasts o almacenamiento limitado."),
}


def resolve_bitrate(preset: str | None = None, kbps: int | None = None) -> int:
    """Resuelve el bitrate final a partir de un preset y/o un valor manual.

    ``--kbps`` tiene prioridad, pero no se permite combinarlo con ``--preset``
    para evitar configuraciones ambiguas.
    """
    if preset is not None and kbps is not None:
        raise ValueError("Usa --preset o --kbps, pero no ambos a la vez")

    if kbps is not None:
        if kbps <= 0:
            raise ValueError("El bitrate debe ser mayor que 0")
        return kbps

    if preset is None:
        return DEFAULT_BITRATE

    try:
        return PRESETS[preset.lower()].kbps
    except KeyError as exc:
        available = ", ".join(PRESETS)
        raise ValueError(f"Preset desconocido {preset!r}. Disponibles: {available}") from exc
