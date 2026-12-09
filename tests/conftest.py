"""Fixtures comunes: audio mínimo real y aislamiento de configuración."""

from __future__ import annotations

import struct
import wave
import zlib
from collections.abc import Callable
from pathlib import Path

import pytest
from mutagen.id3 import COMM, ID3, TALB, TCON, TDRC, TIT2, TPE1, TRCK, TXXX

# Cuatro frames MPEG-1 Layer III válidos (128 kbps, 44,1 kHz, estéreo).
_MP3_HEADER = bytes([0xFF, 0xFB, 0x90, 0x00])
_MP3_FRAME = _MP3_HEADER + b"\x00" * (int(144 * 128000 / 44100) - 4)
MP3_BYTES = _MP3_FRAME * 4


def _png_chunk(tag: bytes, data: bytes) -> bytes:
    crc = zlib.crc32(tag + data) & 0xFFFFFFFF
    return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", crc)


def _make_png() -> bytes:
    """PNG 1x1 rojo generado sin dependencias externas."""
    header = struct.pack(">IIBBBBB", 1, 1, 8, 2, 0, 0, 0)
    return (
        b"\x89PNG\r\n\x1a\n"
        + _png_chunk(b"IHDR", header)
        + _png_chunk(b"IDAT", zlib.compress(b"\x00\xff\x00\x00"))
        + _png_chunk(b"IEND", b"")
    )


PNG_1X1 = _make_png()


@pytest.fixture(autouse=True)
def isolate_user_files(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    """Evita que los tests lean o escriban configuración/copias reales."""
    monkeypatch.setenv("OPUSMATE_CONFIG", str(tmp_path / "config" / "config.toml"))
    monkeypatch.setenv("OPUSMATE_BACKUP_DIR", str(tmp_path / "backups"))
    monkeypatch.setenv("OPUSMATE_LIBRARY", str(tmp_path / "library" / "library.sqlite3"))


@pytest.fixture
def png_bytes() -> bytes:
    """PNG 1x1 válido para probar carátulas sin depender de imágenes externas."""
    return PNG_1X1


@pytest.fixture
def mp3_factory(tmp_path: Path) -> Callable[..., Path]:
    """Crea un MP3 mínimo pero válido, con los tags indicados."""

    def make(
        name: str = "tema.mp3",
        *,
        artist: str | None = "Artista",
        title: str | None = "Tema",
        album: str | None = "Album",
        genre: str | None = None,
        year: str | None = None,
        track: str | None = None,
        comment: str | None = None,
        description: str | None = None,
        directory: Path | None = None,
    ) -> Path:
        path = (directory or tmp_path) / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(MP3_BYTES)
        tags = ID3()
        for frame, value in (
            (TPE1, artist),
            (TIT2, title),
            (TALB, album),
            (TCON, genre),
            (TDRC, year),
            (TRCK, track),
        ):
            if value is not None:
                tags.add(frame(encoding=3, text=[value]))
        if comment is not None:
            tags.add(COMM(encoding=3, lang="und", desc="", text=[comment]))
        if description is not None:
            tags.add(TXXX(encoding=3, desc="description", text=[description]))
        tags.save(path)
        return path

    return make


@pytest.fixture
def wav_factory(tmp_path: Path) -> Callable[..., Path]:
    """Crea un WAV corto y válido (sin tags) para pruebas de archivos."""

    def make(name: str = "tema.wav", *, seconds: float = 0.2) -> Path:
        path = tmp_path / name
        path.parent.mkdir(parents=True, exist_ok=True)
        rate = 8000
        with wave.open(str(path), "wb") as handle:
            handle.setnchannels(1)
            handle.setsampwidth(2)
            handle.setframerate(rate)
            handle.writeframes(b"\x00\x00" * int(rate * seconds))
        return path

    return make
