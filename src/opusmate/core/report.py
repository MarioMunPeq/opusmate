"""Informes en JSON o CSV."""

from __future__ import annotations

import csv
import json
from collections.abc import Mapping, Sequence
from datetime import date, datetime
from enum import Enum
from pathlib import Path
from typing import Any

SUPPORTED_REPORTS = (".json", ".csv")


def _plain(value: Any) -> Any:
    if isinstance(value, Path):
        return str(value)
    if isinstance(value, Enum):
        return value.value
    if isinstance(value, (date, datetime)):
        return value.isoformat()
    if isinstance(value, (str, int, float, bool)) or value is None:
        return value
    return str(value)


def report_format(path: Path | str, format: str | None = None) -> str:
    """Deduce el formato del informe por la extensión o por ``format``."""
    if format is not None:
        name = format.strip().lower().lstrip(".")
        if name not in {"json", "csv"}:
            raise ValueError("El informe solo puede ser JSON o CSV")
        return name
    suffix = Path(path).suffix.lower()
    if suffix == ".json":
        return "json"
    if suffix == ".csv":
        return "csv"
    raise ValueError("Usa una extensión .json o .csv para el informe")


def write_report(
    rows: Sequence[Mapping[str, Any]],
    path: Path | str,
    *,
    format: str | None = None,
    fieldnames: Sequence[str] | None = None,
) -> Path:
    """Escribe una lista de filas como JSON o CSV y devuelve la ruta."""
    destination = Path(path).expanduser()
    kind = report_format(destination, format)
    normalised = [{key: _plain(value) for key, value in row.items()} for row in rows]

    if kind == "json":
        destination.parent.mkdir(parents=True, exist_ok=True)
        destination.write_text(
            json.dumps(normalised, ensure_ascii=False, indent=2) + "\n",
            encoding="utf-8",
        )
        return destination

    columns = list(fieldnames or [])
    if not columns:
        for row in normalised:
            for key in row:
                if key not in columns:
                    columns.append(key)
    destination.parent.mkdir(parents=True, exist_ok=True)
    with destination.open("w", encoding="utf-8", newline="") as handle:
        writer = csv.DictWriter(handle, fieldnames=columns, extrasaction="ignore")
        writer.writeheader()
        for row in normalised:
            writer.writerow({key: row.get(key, "") for key in columns})
    return destination
