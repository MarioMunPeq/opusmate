"""Tests de listas de reproducción M3U."""

from __future__ import annotations

from collections.abc import Callable
from pathlib import Path

from opusmate.core.playlist import build_m3u, write_m3u


def test_build_m3u_usa_rutas_relativas(mp3_factory: Callable[..., Path], tmp_path: Path) -> None:
    first = mp3_factory(name="a.mp3")
    second = mp3_factory(name="b.mp3")

    content = build_m3u([first, second], base_dir=tmp_path)

    lines = content.splitlines()
    assert lines[0] == "#EXTM3U"
    assert lines[1:] == ["a.mp3", "b.mp3"]


def test_build_m3u_extendido_incluye_metadatos(
    mp3_factory: Callable[..., Path], tmp_path: Path
) -> None:
    path = mp3_factory(name="tema.mp3", artist="Artista", title="Tema")

    content = build_m3u([path], base_dir=tmp_path, extended=True)
    lines = content.splitlines()

    assert lines[1].startswith("#EXTINF:")
    assert lines[1].endswith(",Artista - Tema")
    assert lines[2] == "tema.mp3"


def test_write_m3u_crea_el_archivo(mp3_factory: Callable[..., Path], tmp_path: Path) -> None:
    path = mp3_factory(name="a.mp3")
    target = tmp_path / "listas" / "lista.m3u"

    written = write_m3u([path], target, base_dir=tmp_path)

    assert written == target
    assert target.is_file()
    assert "a.mp3" in target.read_text(encoding="utf-8")


def test_write_m3u_dry_run(mp3_factory: Callable[..., Path], tmp_path: Path) -> None:
    path = mp3_factory(name="a.mp3")
    target = tmp_path / "lista.m3u"

    written = write_m3u([path], target, base_dir=tmp_path, dry_run=True)

    assert written == target
    assert not target.exists()
