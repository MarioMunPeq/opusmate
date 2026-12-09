"""Tests de detección y movimiento de duplicados."""

from __future__ import annotations

from collections.abc import Callable
from pathlib import Path

import pytest

from opusmate.core.duplicates import (
    AudioInfo,
    DuplicateGroup,
    chromaprint_fingerprint,
    file_sha256,
    group_duplicates,
    inspect_audio,
    move_duplicates,
    normalize_key,
    rank_quality,
)


def test_normalize_key_quita_acentos_y_puntuacion() -> None:
    assert normalize_key("  Artísta - Canción!! ") == "artista cancion"
    assert normalize_key("AC/DC") == "ac dc"
    assert normalize_key("") == ""


def test_inspect_audio_lee_tags_y_tamano(mp3_factory: Callable[..., Path]) -> None:
    path = mp3_factory(artist="Artista", title="Tema", album="Album")

    info = inspect_audio(path)

    assert info.path == path
    assert info.artist == "Artista"
    assert info.title == "Tema"
    assert info.album == "Album"
    assert info.size > 0
    assert info.format == "mp3"


def test_rank_quality_prioriza_sin_perdida_y_bitrate() -> None:
    flac = AudioInfo(path=Path("a.flac"), lossless=True, bitrate=900, size=10)
    opus = AudioInfo(path=Path("b.opus"), bitrate=160, size=100)
    mp3 = AudioInfo(path=Path("c.mp3"), bitrate=128, size=200)

    assert rank_quality(flac) > rank_quality(opus) > rank_quality(mp3)


def test_grupo_por_tags_y_conserva_el_mejor() -> None:
    keeper = AudioInfo(path=Path("keeper.opus"), artist="Artista", title="Tema", bitrate=320)
    duplicate = AudioInfo(path=Path("otro.opus"), artist="artista", title="TEMA", bitrate=96)

    groups = group_duplicates([keeper, duplicate], by="tags")

    assert len(groups) == 1
    assert groups[0].keeper is keeper
    assert groups[0].duplicates == [duplicate]


def test_grupo_por_nombre() -> None:
    first = AudioInfo(path=Path("a") / "Tema.mp3")
    second = AudioInfo(path=Path("b") / "tema.mp3")

    groups = group_duplicates([first, second], by="name")

    assert len(groups) == 1
    assert {item.path for item in groups[0].files} == {first.path, second.path}


def test_grupo_por_duracion_con_tolerancia() -> None:
    files = [
        AudioInfo(path=Path("a.opus"), duration=10.0),
        AudioInfo(path=Path("b.opus"), duration=10.8),
        AudioInfo(path=Path("c.opus"), duration=20.0),
    ]

    groups = group_duplicates(files, by="duration", duration_tolerance=1.0)

    assert len(groups) == 1
    assert {item.path.name for item in groups[0].files} == {"a.opus", "b.opus"}


def test_grupo_por_hash(tmp_path: Path) -> None:
    first = tmp_path / "a.bin"
    second = tmp_path / "b.bin"
    first.write_bytes(b"contenido")
    second.write_bytes(b"contenido")

    assert file_sha256(first) == file_sha256(second)

    groups = group_duplicates([AudioInfo(path=first), AudioInfo(path=second)], by="hash")

    assert len(groups) == 1


def test_grupo_por_huella() -> None:
    first = AudioInfo(path=Path("a.opus"))
    second = AudioInfo(path=Path("b.opus"))

    groups = group_duplicates(
        [first, second],
        by="fingerprint",
        fingerprint_func=lambda path: (1, 2, 3),
    )

    assert len(groups) == 1


def test_metodo_desconocido() -> None:
    with pytest.raises(ValueError, match="Método desconocido"):
        group_duplicates([], by="color")


def test_move_duplicates_dry_run_y_real(tmp_path: Path) -> None:
    keeper_path = tmp_path / "keeper.mp3"
    duplicate_path = tmp_path / "duplicado.mp3"
    keeper_path.write_bytes(b"mejor")
    duplicate_path.write_bytes(b"peor")
    group = DuplicateGroup(
        key="artista|tema",
        files=[
            AudioInfo(path=keeper_path, artist="Artista", title="Tema", bitrate=320),
            AudioInfo(path=duplicate_path, artist="Artista", title="Tema", bitrate=96),
        ],
    )
    destination = tmp_path / "duplicados"

    simulated = move_duplicates([group], destination, dry_run=True)

    assert simulated[0].destination == destination / "duplicado.mp3"
    assert duplicate_path.is_file()
    assert not destination.exists()

    moved = move_duplicates([group], destination)

    assert moved[0].error is None
    assert keeper_path.is_file()
    assert not duplicate_path.exists()
    assert (destination / "duplicado.mp3").is_file()


def test_move_duplicates_evita_sobrescribir(tmp_path: Path) -> None:
    keeper = tmp_path / "keeper.mp3"
    first = tmp_path / "a" / "tema.mp3"
    second = tmp_path / "b" / "tema.mp3"
    first.parent.mkdir()
    second.parent.mkdir()
    keeper.write_bytes(b"k")
    first.write_bytes(b"a")
    second.write_bytes(b"b")
    destination = tmp_path / "duplicados"
    group = DuplicateGroup(
        key="tema",
        files=[
            AudioInfo(path=keeper, bitrate=320),
            AudioInfo(path=first, bitrate=128),
            AudioInfo(path=second, bitrate=128),
        ],
    )

    move_duplicates([group], destination)

    assert sorted(path.name for path in destination.iterdir()) == [
        "tema (2).mp3",
        "tema.mp3",
    ]


def test_move_duplicates_a_la_papelera(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    keeper = tmp_path / "keeper.mp3"
    duplicate = tmp_path / "duplicate.mp3"
    keeper.write_bytes(b"a")
    duplicate.write_bytes(b"b")
    group = DuplicateGroup(
        key="x",
        files=[
            AudioInfo(path=keeper, bitrate=320),
            AudioInfo(path=duplicate, bitrate=128),
        ],
    )
    trashed: list[Path] = []
    monkeypatch.setattr(
        "opusmate.core.duplicates._send_to_trash", lambda path: trashed.append(path)
    )

    results = move_duplicates([group], tmp_path / "duplicados", trash=True)

    assert results[0].error is None
    assert trashed == [duplicate]
    assert duplicate.is_file()


def test_chromaprint_sin_fpcalc(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr("opusmate.core.duplicates.shutil.which", lambda name: None)

    with pytest.raises(RuntimeError, match="fpcalc"):
        chromaprint_fingerprint("tema.mp3")

    with pytest.raises(RuntimeError, match="fpcalc"):
        group_duplicates([AudioInfo(path=Path("a.opus"))], by="fingerprint")
