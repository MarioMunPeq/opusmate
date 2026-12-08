"""Tests de las utilidades del script de compilación del .exe."""

from __future__ import annotations

import importlib.util
from pathlib import Path
from types import ModuleType

import pytest

SCRIPT = Path(__file__).resolve().parents[1] / "build_exe.py"


def _load_build_script() -> ModuleType:
    spec = importlib.util.spec_from_file_location("build_exe", SCRIPT)
    if spec is None or spec.loader is None:  # pragma: no cover - defensivo
        raise RuntimeError("No se pudo cargar build_exe.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def test_elige_el_asset_win64_de_rsgain() -> None:
    module = _load_build_script()
    assets = [
        {
            "name": "rsgain-3.8-Linux.tar.xz",
            "browser_download_url": "https://example.com/linux",
        },
        {
            "name": "rsgain-3.8-win64.zip",
            "browser_download_url": "https://example.com/win64",
        },
    ]

    assert module.select_rsgain_asset(assets) == "https://example.com/win64"


def test_falla_si_la_release_no_tiene_win64() -> None:
    module = _load_build_script()

    with pytest.raises(RuntimeError):
        module.select_rsgain_asset(
            [{"name": "rsgain-3.8-source.tar.xz", "browser_download_url": "https://example.com"}]
        )
