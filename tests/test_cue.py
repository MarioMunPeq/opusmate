"""Tests del parser CUE y de la división de álbumes."""

from __future__ import annotations

import shutil
import wave
from pathlib import Path

import pytest

from opusmate.core.cue import (
    build_split_command,
    load_cue,
    parse_cue_text,
    parse_cue_time,
    split_cue,
)
from opusmate.core.metatags import first_value, read_tags

FFMPEG = shutil.which("ffmpeg")

CUE_TEXT = """\
PERFORMER "Artista"
TITLE "Album"
REM GENRE "Rock"
REM DATE "2001"
FILE "album.wav" WAVE
  TRACK 01 AUDIO
    TITLE "Primera"
    INDEX 01 00:00:00
  TRACK 02 AUDIO
    PERFORMER "Invitado"
    TITLE "Segunda"
    INDEX 00 00:01:00
    INDEX 01 00:01:10
  TRACK 03 AUDIO
    TITLE "Tercera"
    INDEX 01 00:02:00
"""


def test_parse_cue_time_formatos() -> None:
    assert parse_cue_time("01:02") == pytest.approx(62.0)
    assert parse_cue_time("01:02:03") == pytest.approx(62.04)
    assert parse_cue_time("01:02:03:04") == pytest.approx(3723.053333, abs=1e-5)


def test_parse_cue_time_invalido() -> None:
    with pytest.raises(ValueError, match="inválido"):
        parse_cue_time("hola")


def test_parse_cue_extrae_album_y_pistas() -> None:
    sheet = parse_cue_text(CUE_TEXT)

    assert sheet.album == "Album"
    assert sheet.performer == "Artista"
    assert sheet.genre == "Rock"
    assert sheet.date == "2001"
    assert len(sheet.tracks) == 3
    assert sheet.tracks[0].title == "Primera"
    assert sheet.tracks[0].start == pytest.approx(0.0)
    assert sheet.tracks[1].performer == "Invitado"
    # INDEX 01 manda sobre INDEX 00.
    assert sheet.tracks[1].start == pytest.approx(1.0 + 10 / 75.0)
    assert sheet.files == ("album.wav",)


def test_parse_cue_sin_tracks_es_error() -> None:
    with pytest.raises(ValueError, match="ninguna pista"):
        parse_cue_text('TITLE "Solo album"')


def test_load_cue_lee_cp1252(tmp_path: Path) -> None:
    path = tmp_path / "album.cue"
    path.write_bytes(
        'PERFORMER "José"\nTITLE "Álbum"\n'
        'FILE "album.wav" WAVE\n'
        '  TRACK 01 AUDIO\n    TITLE "Canción"\n    INDEX 01 00:00:00\n'.encode("cp1252")
    )

    sheet = load_cue(path)

    assert sheet.performer == "José"
    assert sheet.album == "Álbum"
    assert sheet.tracks[0].title == "Canción"


def test_split_dry_run_no_crea_nada(tmp_path: Path) -> None:
    cue = tmp_path / "album.cue"
    cue.write_text(CUE_TEXT, encoding="utf-8")
    out = tmp_path / "out"

    results = split_cue(cue, out, dry_run=True)

    assert len(results) == 3
    assert all(result.status == "simulada" for result in results)
    assert all(result.destination is not None for result in results)
    assert not out.exists()


def test_split_desambigua_titulos_repetidos(tmp_path: Path) -> None:
    cue = tmp_path / "album.cue"
    cue.write_text(
        'PERFORMER "A"\nTITLE "B"\nFILE "album.wav" WAVE\n'
        '  TRACK 01 AUDIO\n    TITLE "Igual"\n    INDEX 01 00:00:00\n'
        '  TRACK 02 AUDIO\n    TITLE "Igual"\n    INDEX 01 00:01:00\n',
        encoding="utf-8",
    )

    results = split_cue(cue, tmp_path / "out", template="{title}", dry_run=True)

    destinations = [result.destination for result in results]
    assert len(set(destinations)) == 2
    assert any("(2)" in destination.name for destination in destinations if destination)


def test_split_salta_pistas_existentes(tmp_path: Path) -> None:
    cue = tmp_path / "album.cue"
    cue.write_text(CUE_TEXT, encoding="utf-8")
    out = tmp_path / "out"
    out.mkdir()
    (out / "01 - Primera.opus").write_bytes(b"existente")

    results = split_cue(cue, out, dry_run=True)

    assert results[0].status == "saltada"


def test_split_overwrite_no_desambigua_pistas_existentes(tmp_path: Path) -> None:
    cue = tmp_path / "album.cue"
    cue.write_text(CUE_TEXT, encoding="utf-8")
    out = tmp_path / "out"
    out.mkdir()
    existing = out / "01 - Primera.opus"
    existing.write_bytes(b"existente")

    results = split_cue(cue, out, dry_run=True, overwrite=True)

    assert results[0].destination == existing
    assert results[0].status == "simulada"


def test_build_split_command_corta_directo_a_opus(tmp_path: Path) -> None:
    sheet = parse_cue_text(CUE_TEXT)
    track = sheet.tracks[0]

    command = build_split_command(
        "album.wav",
        tmp_path / "salida.opus",
        sheet=sheet,
        track=track,
        cue_path=tmp_path / "album.cue",
        start=0.0,
        duration=30.0,
        bitrate=128,
    )

    assert "libopus" in command
    assert command[command.index("-t") + 1] == "30.000"
    assert command[-1].endswith("salida.opus")


@pytest.mark.skipif(FFMPEG is None, reason="ffmpeg no está disponible")
def test_split_real_genera_pistas_opus_con_tags(tmp_path: Path) -> None:
    image = tmp_path / "album.wav"
    with wave.open(str(image), "wb") as handle:
        handle.setnchannels(1)
        handle.setsampwidth(2)
        handle.setframerate(8000)
        handle.writeframes(b"\x00\x00" * 8000 * 3)
    cue = tmp_path / "album.cue"
    cue.write_text(CUE_TEXT, encoding="utf-8")

    results = split_cue(cue, tmp_path / "out", bitrate=64)

    assert all(result.status == "dividida" for result in results)
    first = results[0].destination
    assert first is not None and first.is_file()
    tags = read_tags(first)
    assert first_value(tags, "title") == "Primera"
    assert first_value(tags, "album") == "Album"
    assert first_value(tags, "albumartist") == "Artista"
    assert first_value(tags, "track") == "1"
