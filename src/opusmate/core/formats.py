"""Formatos de salida de la conversión (Opus, MP3, AAC y FLAC)."""

from __future__ import annotations

from dataclasses import dataclass


@dataclass(frozen=True)
class OutputFormat:
    """Formato de salida y argumentos de codec para ffmpeg."""

    key: str
    label: str
    extension: str
    lossless: bool = False

    def codec_args(self, bitrate: int) -> list[str]:
        """Argumentos de ffmpeg para este formato."""
        if self.key == "opus":
            return ["-c:a", "libopus", "-b:a", f"{bitrate}k", "-vbr", "on"]
        if self.key == "mp3":
            return ["-c:a", "libmp3lame", "-b:a", f"{bitrate}k"]
        if self.key == "aac":
            return ["-c:a", "aac", "-b:a", f"{bitrate}k"]
        if self.key == "flac":
            return ["-c:a", "flac", "-compression_level", "8"]
        raise ValueError(f"Formato de salida desconocido: {self.key!r}")


OPUS = OutputFormat("opus", "Opus", ".opus")
MP3 = OutputFormat("mp3", "MP3", ".mp3")
AAC = OutputFormat("aac", "AAC", ".m4a")
FLAC = OutputFormat("flac", "FLAC", ".flac", lossless=True)

FORMATS: dict[str, OutputFormat] = {
    output_format.key: output_format for output_format in (OPUS, MP3, AAC, FLAC)
}
FORMAT_CHOICES: tuple[str, ...] = tuple(FORMATS)


def resolve_format(value: str | OutputFormat | None = None) -> OutputFormat:
    """Devuelve el formato de salida a partir de su nombre."""
    if isinstance(value, OutputFormat):
        return value
    if value is None:
        return OPUS
    try:
        return FORMATS[value.strip().lower()]
    except KeyError as exc:
        available = ", ".join(FORMAT_CHOICES)
        raise ValueError(
            f"Formato de salida desconocido {value!r}. Disponibles: {available}"
        ) from exc
