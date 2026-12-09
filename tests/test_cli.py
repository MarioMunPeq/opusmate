"""Tests básicos de la interfaz de línea de comandos."""

from __future__ import annotations

import json
import shutil
from collections.abc import Callable
from pathlib import Path

import pytest
from typer.testing import CliRunner

from opusmate import __version__
from opusmate.cli import app
from opusmate.core.covers import embed_cover, has_cover
from opusmate.core.metatags import first_value, read_tags

runner = CliRunner()


def test_version() -> None:
    result = runner.invoke(app, ["--version"])
    assert result.exit_code == 0
    assert __version__ in result.stdout


def test_help_lista_los_comandos() -> None:
    result = runner.invoke(app, ["--help"])
    assert result.exit_code == 0
    for command in (
        "convert",
        "clean",
        "normalize",
        "scan",
        "watermarks",
        "dupes",
        "organize",
        "playlist",
        "covers",
        "meta",
        "config",
        "backups",
        "restore",
        "compare",
        "split",
        "library",
        "gui",
    ):
        assert command in result.stdout


def test_preset_invalido_falla_antes_de_convertir(tmp_path: Path) -> None:
    result = runner.invoke(app, ["convert", str(tmp_path), "--preset", "ultra"])
    assert result.exit_code == 1
    assert "desconocido" in result.stdout


def test_gui_sin_dependencias_explica_como_instalarlas(monkeypatch) -> None:
    import builtins

    real_import = builtins.__import__

    def fake_import(name, *args, **kwargs):
        if name == "opusmate.gui":
            raise ImportError("No module named 'customtkinter'")
        return real_import(name, *args, **kwargs)

    monkeypatch.setattr(builtins, "__import__", fake_import)

    result = runner.invoke(app, ["gui"])

    assert result.exit_code == 1
    assert "interfaz gráfica" in result.stdout
    assert "pip install" in result.stdout


def test_preset_y_kbps_juntos_es_error(tmp_path: Path) -> None:
    result = runner.invoke(app, ["convert", str(tmp_path), "--preset", "128", "--kbps", "128"])

    assert result.exit_code == 1
    assert "no ambos" in result.stdout


def test_formato_desconocido_es_error(tmp_path: Path) -> None:
    result = runner.invoke(app, ["convert", str(tmp_path), "--format", "ogg"])

    assert result.exit_code == 1
    assert "desconocido" in result.stdout


def test_watermarks_analiza_sin_modificar(
    mp3_factory: Callable[..., Path],
) -> None:
    path = mp3_factory(description="downloaded from example.com")

    result = runner.invoke(app, ["watermarks", str(path)])

    assert result.exit_code == 0
    assert "Marcas encontradas" in result.stdout
    assert "downloaded from" in result.stdout
    assert "example.com" in result.stdout
    assert first_value(read_tags(path), "description") == "downloaded from example.com"


def test_watermarks_aplica_con_confirmacion(
    mp3_factory: Callable[..., Path],
) -> None:
    path = mp3_factory(
        comment="https://spotdown.org/x",
        description="downloaded from example.com",
    )

    result = runner.invoke(app, ["watermarks", str(path), "--apply", "--yes", "--no-filenames"])

    assert result.exit_code == 0
    tags = read_tags(path)
    assert "comment" not in tags
    assert "description" not in tags


def test_watermarks_genera_informe(mp3_factory: Callable[..., Path], tmp_path: Path) -> None:
    path = mp3_factory(description="downloaded from example.com")
    report = tmp_path / "marcas.json"

    result = runner.invoke(app, ["watermarks", str(path), "--report", str(report)])

    assert result.exit_code == 0
    rows = json.loads(report.read_text(encoding="utf-8"))
    assert rows[0]["field"] == "description"
    assert "downloaded" in rows[0]["text"]


def test_meta_edit_cambia_un_campo(mp3_factory: Callable[..., Path]) -> None:
    path = mp3_factory(artist="Antiguo")

    result = runner.invoke(app, ["meta", "edit", str(path), "--artist", "Nuevo"])

    assert result.exit_code == 0
    assert first_value(read_tags(path), "artist") == "Nuevo"


def test_meta_normalize_dry_run_y_real(
    mp3_factory: Callable[..., Path],
) -> None:
    path = mp3_factory(title="tema (official video) hd")

    simulated = runner.invoke(app, ["meta", "normalize", str(path), "--dry-run"])

    assert simulated.exit_code == 0
    assert first_value(read_tags(path), "title") == "tema (official video) hd"

    result = runner.invoke(app, ["meta", "normalize", str(path)])

    assert result.exit_code == 0
    assert first_value(read_tags(path), "title") == "Tema"


def test_meta_incomplete_sale_con_error(
    mp3_factory: Callable[..., Path],
) -> None:
    path = mp3_factory(album=None)

    result = runner.invoke(app, ["meta", "incomplete", str(path)])

    assert result.exit_code == 1
    assert "Tags incompletos" in result.stdout
    assert "album" in result.stdout


def test_meta_prune_elimina_comentarios(
    mp3_factory: Callable[..., Path],
) -> None:
    path = mp3_factory(comment="hola", description="texto")

    result = runner.invoke(app, ["meta", "prune", str(path)])

    assert result.exit_code == 0
    tags = read_tags(path)
    assert "comment" not in tags
    assert "description" not in tags


def test_meta_autofill_y_rename(
    mp3_factory: Callable[..., Path],
) -> None:
    path = mp3_factory(
        name="Nuevo Artista - Nueva Cancion.mp3",
        artist=None,
        title=None,
        album=None,
    )

    result = runner.invoke(app, ["meta", "autofill", str(path)])

    assert result.exit_code == 0
    tags = read_tags(path)
    assert first_value(tags, "artist") == "Nuevo Artista"
    assert first_value(tags, "title") == "Nueva Cancion"

    otro = mp3_factory(name="pista.mp3", artist="Otro", title="Tema")
    rename = runner.invoke(app, ["meta", "rename", str(otro)])

    assert rename.exit_code == 0
    assert otro.with_name("Otro - Tema.mp3").is_file()


def test_dupes_analiza_y_mueve(mp3_factory: Callable[..., Path], tmp_path: Path) -> None:
    first = mp3_factory(name="a.mp3")
    second = mp3_factory(name="b.mp3")

    analysis = runner.invoke(app, ["dupes", str(tmp_path)])

    assert analysis.exit_code == 0
    assert "Duplicados (tags)" in analysis.stdout
    assert "conservar" in analysis.stdout

    applied = runner.invoke(app, ["dupes", str(tmp_path), "--apply", "--yes"])

    assert applied.exit_code == 0
    moved = list((tmp_path / "duplicados").glob("*.mp3"))
    assert len(moved) == 1
    remaining = [path for path in (first, second) if path.is_file()]
    assert len(remaining) == 1


def test_organize_copia_a_artista_album(mp3_factory: Callable[..., Path], tmp_path: Path) -> None:
    source = mp3_factory(
        name="tema.mp3",
        directory=tmp_path / "entrada",
        artist="Artista",
        album="Album",
        title="Tema",
    )
    output = tmp_path / "salida"

    result = runner.invoke(app, ["organize", str(source.parent), "--output", str(output)])

    assert result.exit_code == 0
    assert (output / "Artista" / "Album" / "Tema.mp3").is_file()


def test_playlist_genera_m3u(mp3_factory: Callable[..., Path], tmp_path: Path) -> None:
    path = mp3_factory(name="tema.mp3")

    result = runner.invoke(app, ["playlist", str(path.parent)])

    assert result.exit_code == 0
    playlist = path.parent / "playlist.m3u"
    assert playlist.is_file()
    assert "tema.mp3" in playlist.read_text(encoding="utf-8")


def test_config_set_y_show() -> None:
    changed = runner.invoke(app, ["config", "set", "bitrate", "192"])
    shown = runner.invoke(app, ["config", "show"])

    assert changed.exit_code == 0
    assert shown.exit_code == 0
    assert "192" in shown.stdout


def test_covers_extract_y_embed(
    mp3_factory: Callable[..., Path],
    png_bytes: bytes,
    tmp_path: Path,
) -> None:
    path = mp3_factory(name="tema.mp3")
    embed_cover(path, png_bytes, "image/png")
    output = tmp_path / "caratulas"

    extracted = runner.invoke(app, ["covers", "extract", str(path), "--output", str(output)])

    assert extracted.exit_code == 0
    assert (output / "tema.png").is_file()

    image = tmp_path / "nueva.png"
    image.write_bytes(png_bytes)
    other = mp3_factory(name="otro.mp3")
    embedded = runner.invoke(app, ["covers", "embed", str(other), "--image", str(image)])

    assert embedded.exit_code == 0
    assert has_cover(other)


def test_covers_missing_detecta_los_que_no_tienen(
    mp3_factory: Callable[..., Path], png_bytes: bytes
) -> None:
    con_portada = mp3_factory(name="con.mp3")
    mp3_factory(name="sin.mp3")
    embed_cover(con_portada, png_bytes, "image/png")

    result = runner.invoke(app, ["covers", "missing", str(con_portada.parent)])

    assert result.exit_code == 0
    assert "Sin carátula" in result.stdout
    assert "1 de 2" in result.stdout


def test_compare_archivos_sin_calidad(mp3_factory: Callable[..., Path], tmp_path: Path) -> None:
    original = mp3_factory(name="a.mp3", directory=tmp_path / "orig")
    converted = tmp_path / "a.opus"
    converted.write_bytes(b"x" * 200)

    result = runner.invoke(app, ["compare", str(original), str(converted), "--no-quality"])

    assert result.exit_code == 0
    assert "Comparación" in result.stdout
    assert "Reducción" in result.stdout


def test_compare_bibliotecas(mp3_factory: Callable[..., Path], tmp_path: Path) -> None:
    original_root = tmp_path / "orig"
    converted_root = tmp_path / "conv"
    mp3_factory(name="a.mp3", directory=original_root, artist=None, title=None)
    converted_root.mkdir()
    (converted_root / "a.mp3").write_bytes(b"x" * 100)

    result = runner.invoke(
        app,
        ["compare", str(original_root), str(converted_root), "--no-quality"],
    )

    assert result.exit_code == 0
    assert "Ahorro de la biblioteca" in result.stdout


def test_library_scan_list_y_stats(mp3_factory: Callable[..., Path], tmp_path: Path) -> None:
    root = tmp_path / "music"
    mp3_factory(name="tema.mp3", directory=root, artist="Artista", title="Tema")
    db = tmp_path / "lib.sqlite3"
    listing = tmp_path / "listado.json"

    scanned = runner.invoke(app, ["library", "scan", str(root), "--db", str(db)])
    listed = runner.invoke(app, ["library", "list", "--db", str(db), "--report", str(listing)])
    stats = runner.invoke(app, ["library", "stats", "--db", str(db)])

    assert scanned.exit_code == 0
    assert "Nuevos" in scanned.stdout
    assert listed.exit_code == 0
    rows = json.loads(listing.read_text(encoding="utf-8"))
    assert rows[0]["path"].endswith("tema.mp3")
    assert rows[0]["artist"] == "Artista"
    assert stats.exit_code == 0
    assert "Archivos" in stats.stdout


@pytest.mark.skipif(shutil.which("ffmpeg") is None, reason="ffmpeg no está disponible")
def test_split_dry_run_desde_la_cli(wav_factory: Callable[..., Path], tmp_path: Path) -> None:
    wav_factory("album.wav", seconds=2)
    cue = tmp_path / "album.cue"
    cue.write_text(
        'PERFORMER "Artista"\nTITLE "Album"\nFILE "album.wav" WAVE\n'
        '  TRACK 01 AUDIO\n    TITLE "Uno"\n    INDEX 01 00:00:00\n'
        '  TRACK 02 AUDIO\n    TITLE "Dos"\n    INDEX 01 00:01:00\n',
        encoding="utf-8",
    )
    output = tmp_path / "out"

    result = runner.invoke(app, ["split", str(cue), "--output", str(output), "--dry-run"])

    assert result.exit_code == 0
    assert "simulada" in result.stdout
    assert not output.exists()
