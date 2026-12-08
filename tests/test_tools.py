"""Tests de localización de binarios empaquetados."""

from __future__ import annotations

from pathlib import Path

from opusmate.core.convert import find_ffmpeg, find_ffprobe
from opusmate.core.tools import find_bundled_tool


def test_encuentra_binario_en_opusmate_bin_dir(tmp_path: Path, monkeypatch) -> None:
    executable = tmp_path / "ffmpeg.exe"
    executable.write_bytes(b"")
    monkeypatch.setenv("OPUSMATE_BIN_DIR", str(tmp_path))

    assert find_bundled_tool("ffmpeg") == executable


def test_devuelve_none_si_no_existe(tmp_path: Path, monkeypatch) -> None:
    monkeypatch.setenv("OPUSMATE_BIN_DIR", str(tmp_path))

    assert find_bundled_tool("herramienta-inexistente") is None


def test_find_ffmpeg_prefiere_el_empaquetado(tmp_path: Path, monkeypatch) -> None:
    bundled = tmp_path / "ffmpeg.exe"
    bundled.write_bytes(b"")
    monkeypatch.setattr("opusmate.core.convert.find_bundled_tool", lambda _name: bundled)
    monkeypatch.setattr(
        "opusmate.core.convert.shutil.which",
        lambda _name: r"C:\Windows\ffmpeg.exe",
    )

    assert find_ffmpeg() == bundled


def test_find_ffprobe_usa_el_path_si_no_hay_empaquetado(tmp_path: Path, monkeypatch) -> None:
    from_path = tmp_path / "ffprobe.exe"
    from_path.write_bytes(b"")
    monkeypatch.setattr("opusmate.core.convert.find_bundled_tool", lambda _name: None)
    monkeypatch.setattr(
        "opusmate.core.convert.shutil.which",
        lambda _name: str(from_path),
    )

    assert find_ffprobe() == from_path
