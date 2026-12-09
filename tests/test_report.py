"""Tests de informes JSON y CSV."""

from __future__ import annotations

import csv
import json
from pathlib import Path

import pytest

from opusmate.core.pipeline import JobStatus
from opusmate.core.report import report_format, write_report


def test_formato_por_extension(tmp_path: Path) -> None:
    assert report_format(tmp_path / "a.json") == "json"
    assert report_format(tmp_path / "a.CSV") == "csv"


def test_formato_explicito_tiene_prioridad(tmp_path: Path) -> None:
    assert report_format(tmp_path / "a.txt", "json") == "json"


def test_extension_desconocida_es_error(tmp_path: Path) -> None:
    with pytest.raises(ValueError, match="json o .csv"):
        report_format(tmp_path / "a.txt")


def test_informe_json_serializa_rutas_y_enums(tmp_path: Path) -> None:
    target = tmp_path / "informe.json"
    rows = [
        {
            "path": tmp_path / "tema.mp3",
            "status": JobStatus.CONVERTED,
            "bitrate": 128,
            "cover": True,
            "error": None,
        }
    ]

    written = write_report(rows, target)

    assert written == target
    payload = json.loads(target.read_text(encoding="utf-8"))
    assert payload[0]["path"] == str(tmp_path / "tema.mp3")
    assert payload[0]["status"] == "converted"
    assert payload[0]["error"] is None


def test_informe_csv_usa_las_columnas_de_las_filas(tmp_path: Path) -> None:
    target = tmp_path / "informe.csv"
    rows = [
        {"path": tmp_path / "a.mp3", "status": "ok"},
        {"path": tmp_path / "b.mp3", "status": "error", "extra": 1},
    ]

    write_report(rows, target)

    with target.open(encoding="utf-8", newline="") as handle:
        reader = csv.DictReader(handle)
        data = list(reader)

    assert reader.fieldnames == ["path", "status", "extra"]
    assert data[0]["path"] == str(tmp_path / "a.mp3")
    assert data[1]["extra"] == "1"


def test_formato_explicito_invalido() -> None:
    with pytest.raises(ValueError, match="JSON o CSV"):
        write_report([], "informe.txt", format="xml")
