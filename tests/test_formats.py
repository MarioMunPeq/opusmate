"""Tests de los formatos de salida."""

from __future__ import annotations

import pytest

from opusmate.core.formats import (
    AAC,
    FLAC,
    FORMAT_CHOICES,
    FORMATS,
    MP3,
    OPUS,
    OutputFormat,
    resolve_format,
)


def test_extensiones_y_etiquetas() -> None:
    assert OPUS.extension == ".opus"
    assert MP3.extension == ".mp3"
    assert AAC.extension == ".m4a"
    assert FLAC.extension == ".flac"
    assert [item.label for item in (OPUS, MP3, AAC, FLAC)] == [
        "Opus",
        "MP3",
        "AAC",
        "FLAC",
    ]


def test_solo_flac_es_sin_perdida() -> None:
    assert FLAC.lossless is True
    assert not any(item.lossless for item in (OPUS, MP3, AAC))


def test_argumentos_de_codec() -> None:
    assert OPUS.codec_args(128) == [
        "-c:a",
        "libopus",
        "-b:a",
        "128k",
        "-vbr",
        "on",
    ]
    assert MP3.codec_args(192) == ["-c:a", "libmp3lame", "-b:a", "192k"]
    assert AAC.codec_args(96) == ["-c:a", "aac", "-b:a", "96k"]
    assert FLAC.codec_args(256) == ["-c:a", "flac", "-compression_level", "8"]


def test_formato_desconocido_en_objeto() -> None:
    with pytest.raises(ValueError, match="desconocido"):
        OutputFormat("wav", "WAV", ".wav").codec_args(128)


def test_resolve_format_acepta_mayusculas_y_espacios() -> None:
    assert resolve_format(" MP3 ") is MP3
    assert resolve_format("flac") is FLAC


def test_resolve_format_sin_valor_usa_opus() -> None:
    assert resolve_format() is OPUS
    assert resolve_format(OPUS) is OPUS


def test_resolve_format_desconocido() -> None:
    with pytest.raises(ValueError, match="Disponibles"):
        resolve_format("ogg")


def test_choices_coinciden_con_el_registro() -> None:
    assert tuple(FORMATS) == FORMAT_CHOICES
    assert FORMATS["aac"] is AAC
