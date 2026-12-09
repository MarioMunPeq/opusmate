"""Tests de carátulas: extracción, incrustación, borrado y búsqueda."""

from __future__ import annotations

import io
from collections.abc import Callable
from pathlib import Path

import pytest

from opusmate.core.covers import (
    embed_cover,
    embed_cover_file,
    extract_cover,
    find_missing_covers,
    has_cover,
    parse_release_id,
    remove_cover,
    resize_cover,
)


def test_incrusta_extrae_y_elimina_una_carátula(
    mp3_factory: Callable[..., Path], png_bytes: bytes
) -> None:
    path = mp3_factory()

    assert has_cover(path) is False
    assert embed_cover(path, png_bytes, "image/png") is True
    assert has_cover(path) is True

    cover = extract_cover(path)
    assert cover is not None
    assert cover[0] == png_bytes
    assert cover[1] == "image/png"

    assert embed_cover(path, png_bytes, "image/png") is False
    assert remove_cover(path) is True
    assert has_cover(path) is False
    assert remove_cover(path) is False


def test_dry_run_no_elimina_la_carátula(mp3_factory: Callable[..., Path], png_bytes: bytes) -> None:
    path = mp3_factory()
    embed_cover(path, png_bytes, "image/png")

    assert remove_cover(path, dry_run=True) is True
    assert has_cover(path) is True


def test_incrusta_desde_archivo_y_reemplaza(
    mp3_factory: Callable[..., Path], png_bytes: bytes, tmp_path: Path
) -> None:
    path = mp3_factory()
    image = tmp_path / "cover.png"
    image.write_bytes(png_bytes)

    assert embed_cover_file(path, image) is True
    assert has_cover(path) is True
    assert embed_cover_file(path, image) is False
    assert embed_cover_file(path, image, replace=True) is True
    assert has_cover(path) is True


def test_incrusta_desde_archivo_con_dry_run(
    mp3_factory: Callable[..., Path], png_bytes: bytes, tmp_path: Path
) -> None:
    path = mp3_factory()
    image = tmp_path / "cover.png"
    image.write_bytes(png_bytes)

    assert embed_cover_file(path, image, dry_run=True) is True
    assert has_cover(path) is False


def test_find_missing_covers(mp3_factory: Callable[..., Path], png_bytes: bytes) -> None:
    con_portada = mp3_factory(name="con.mp3")
    sin_portada = mp3_factory(name="sin.mp3")
    embed_cover(con_portada, png_bytes, "image/png")

    assert find_missing_covers([con_portada, sin_portada]) == [sin_portada]


def test_resize_cover_reduce_y_recomprime(png_bytes: bytes) -> None:
    pytest.importorskip("PIL")

    data, mime = resize_cover(png_bytes, max_px=32, quality=80)

    assert mime == "image/jpeg"
    assert data.startswith(b"\xff\xd8")

    from PIL import Image

    with Image.open(io.BytesIO(data)) as image:
        assert image.size == (1, 1)
        assert image.format == "JPEG"


def test_resize_cover_sin_pillow_explica_como_instalarlo(
    png_bytes: bytes, monkeypatch: pytest.MonkeyPatch
) -> None:
    import builtins

    real_import = builtins.__import__

    def fake_import(name, *args, **kwargs):
        if name == "PIL":
            raise ImportError("No module named 'PIL'")
        return real_import(name, *args, **kwargs)

    monkeypatch.setattr(builtins, "__import__", fake_import)

    with pytest.raises(RuntimeError, match="Pillow"):
        resize_cover(png_bytes)


def test_parse_release_id() -> None:
    assert parse_release_id({"releases": [{"id": "abc"}]}) == "abc"
    assert parse_release_id({"releases": []}) is None
    assert parse_release_id({}) is None
    assert parse_release_id({"releases": [{"title": "sin id"}]}) is None


def test_extract_cover_sin_caratula(
    mp3_factory: Callable[..., Path],
) -> None:
    assert extract_cover(mp3_factory()) is None


def test_caratula_en_wav_devuelve_none(wav_factory: Callable[..., Path]) -> None:
    path = wav_factory()
    assert extract_cover(path) is None
