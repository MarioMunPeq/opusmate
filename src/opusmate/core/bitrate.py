"""Elección inteligente de bitrate: modo automático y límite del original."""

from __future__ import annotations

from dataclasses import dataclass
from pathlib import Path

from opusmate.core.audio import AudioStats, probe_audio
from opusmate.core.presets import DEFAULT_BITRATE, QUALITY_PRESETS


@dataclass(frozen=True)
class BitratePlan:
    """Bitrate efectivo que se usará para convertir un archivo."""

    bitrate: int
    source_kbps: int | None = None
    auto: bool = False
    warning: str | None = None


def _source_kbps(stats: AudioStats | None) -> int | None:
    if stats is None:
        return None
    value = stats.effective_bitrate_kbps
    return value if value and value > 0 else None


def choose_auto_bitrate(
    source: AudioStats | str | Path | None,
    *,
    default: int = DEFAULT_BITRATE,
) -> int:
    """Elige un bitrate razonable según el original.

    - Sin datos suficientes se usa el preset por defecto.
    - Un archivo sin pérdida usa el preset por defecto (no se sobredimensiona).
    - Un archivo con pérdida usa el preset más alto que no supere su bitrate.
      Si el original está por debajo del preset mínimo, se conserva su bitrate.
    """
    stats = probe_audio(source) if isinstance(source, (str, Path)) else source
    if stats is None:
        return default
    if stats.lossless:
        return default
    source_kbps = _source_kbps(stats)
    if source_kbps is None:
        return default
    candidates = [kbps for kbps in QUALITY_PRESETS if kbps <= source_kbps]
    return max(candidates) if candidates else source_kbps


def plan_bitrate(
    requested: int,
    source: AudioStats | str | Path | None = None,
    *,
    auto: bool = False,
    lossless_output: bool = False,
) -> BitratePlan:
    """Calcula el bitrate final sin superar nunca el del original.

    ``auto`` ignora ``requested`` y elige según el origen. El resto de modos
    respeta el bitrate pedido salvo que supere el del archivo de entrada, en
    cuyo caso se limita y se devuelve un aviso.
    """
    if requested <= 0:
        raise ValueError("El bitrate debe ser mayor que 0")

    stats = probe_audio(source) if isinstance(source, (str, Path)) else source
    source_kbps = _source_kbps(stats)

    if lossless_output:
        return BitratePlan(bitrate=requested, source_kbps=source_kbps, auto=auto)

    chosen = choose_auto_bitrate(stats) if auto else requested
    warning = None
    if source_kbps is not None and chosen > source_kbps:
        warning = (
            f"El original es de {source_kbps} kbps; se limita la salida a "
            f"{source_kbps} kbps para no aumentar el bitrate."
        )
        chosen = source_kbps

    return BitratePlan(
        bitrate=chosen,
        source_kbps=source_kbps,
        auto=auto,
        warning=warning,
    )
