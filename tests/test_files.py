"""Tests de búsqueda recursiva de archivos."""

from __future__ import annotations

from pathlib import Path

import pytest

from opusmate.core.files import (
    AUDIO_EXTENSIONS,
    SUPPORTED_EXTENSIONS,
    default_output_dir,
    iter_audio_files,
)


def _touch(path: Path) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(b"")


def test_busqueda_recursiva_y_ordenada(tmp_path: Path) -> None:
    _touch(tmp_path / "b.mp3")
    _touch(tmp_path / "sub" / "a.flac")
    _touch(tmp_path / "sub" / "nota.txt")

    files = iter_audio_files(tmp_path)

    assert [path.name for path in files] == ["b.mp3", "a.flac"]


def test_busqueda_no_recursiva(tmp_path: Path) -> None:
    _touch(tmp_path / "a.mp3")
    _touch(tmp_path / "sub" / "b.mp3")

    files = iter_audio_files(tmp_path, recursive=False)

    assert [path.name for path in files] == ["a.mp3"]


def test_ignora_ocultos_y_carpeta_de_salida(tmp_path: Path) -> None:
    _touch(tmp_path / "a.mp3")
    _touch(tmp_path / ".hidden.mp3")
    _touch(tmp_path / ".git" / "b.mp3")
    _touch(tmp_path / "out" / "c.mp3")

    files = iter_audio_files(tmp_path, exclude_dirs=[tmp_path / "out"])

    assert [path.name for path in files] == ["a.mp3"]


def test_archivo_suelto(tmp_path: Path) -> None:
    audio = tmp_path / "a.ogg"
    _touch(audio)
    assert iter_audio_files(audio) == [audio]
    assert iter_audio_files(tmp_path / "no-existe.mp3") == []


def test_opus_se_incluye_solo_si_se_pide(tmp_path: Path) -> None:
    _touch(tmp_path / "fuente.mp3")
    _touch(tmp_path / "salida.opus")

    assert [path.name for path in iter_audio_files(tmp_path)] == ["fuente.mp3"]
    assert AUDIO_EXTENSIONS | {".opus"} == SUPPORTED_EXTENSIONS
    assert [path.name for path in iter_audio_files(tmp_path, extensions=SUPPORTED_EXTENSIONS)] == [
        "fuente.mp3",
        "salida.opus",
    ]


def test_salida_por_defecto_para_carpeta(tmp_path: Path) -> None:
    folder = tmp_path / "musica"
    folder.mkdir()

    assert default_output_dir([folder]) == folder / "opus"


def test_salida_por_defecto_para_archivo(tmp_path: Path) -> None:
    audio = tmp_path / "tema.mp3"
    _touch(audio)

    assert default_output_dir([audio]) == tmp_path / "opus"


def test_salida_por_defecto_sin_entradas() -> None:
    with pytest.raises(ValueError):
        default_output_dir([])
