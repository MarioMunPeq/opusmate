"""Copias de seguridad y deshacer de cambios en tags."""

from __future__ import annotations

import json
import os
import shutil
from dataclasses import dataclass
from datetime import datetime
from pathlib import Path


def backup_root() -> Path:
    """Carpeta donde se guardan las copias si no se indica otra."""
    override = os.environ.get("OPUSMATE_BACKUP_DIR")
    if override:
        return Path(override).expanduser()
    base = os.environ.get("LOCALAPPDATA")
    if base:
        return Path(base) / "opusmate" / "backups"
    return Path.home() / ".cache" / "opusmate" / "backups"


@dataclass
class BackupEntry:
    """Relación entre el archivo original y su copia."""

    original: Path
    backup: Path


@dataclass
class Backup:
    """Copia de seguridad creada en disco."""

    directory: Path
    entries: list[BackupEntry]

    def to_dict(self) -> dict[str, str]:
        return {
            "directory": str(self.directory),
            "files": {str(entry.original): str(entry.backup) for entry in self.entries},
        }


def _unique_destination(directory: Path, name: str, used: set[str]) -> Path:
    candidate = directory / name
    counter = 1
    while candidate.exists() or os.path.normcase(str(candidate)) in used:
        candidate = directory / f"{Path(name).stem}-{counter}{Path(name).suffix}"
        counter += 1
    used.add(os.path.normcase(str(candidate)))
    return candidate


def create_backup(
    paths: list[Path | str],
    destination: Path | str | None = None,
    *,
    label: str = "tags",
) -> Backup:
    """Copia los archivos indicados y escribe un ``manifest.json``.

    La copia conserva los nombres (con sufijos numéricos si hay repetidos) y el
    manifiesto guarda rutas absolutas para poder restaurarlas después.
    """
    label = "".join(char if char.isalnum() or char in "-_" else "-" for char in label)
    stamp = datetime.now().strftime("%Y%m%d-%H%M%S")
    base = Path(destination).expanduser() if destination else backup_root()
    directory = base / f"{stamp}-{label or 'backup'}"
    counter = 1
    while directory.exists():
        directory = base / f"{stamp}-{label or 'backup'}-{counter}"
        counter += 1
    directory.mkdir(parents=True, exist_ok=True)

    entries: list[BackupEntry] = []
    used: set[str] = set()
    for item in paths:
        source = Path(item).expanduser()
        if not source.is_file():
            continue
        target = _unique_destination(directory, source.name, used)
        shutil.copy2(source, target)
        entries.append(BackupEntry(original=source.resolve(), backup=target.resolve()))

    manifest = {"created": stamp, "label": label, "files": []}
    for entry in entries:
        manifest["files"].append({"original": str(entry.original), "backup": str(entry.backup)})
    (directory / "manifest.json").write_text(
        json.dumps(manifest, ensure_ascii=False, indent=2),
        encoding="utf-8",
    )
    return Backup(directory=directory.resolve(), entries=entries)


def read_backup(source: Path | str | Backup) -> Backup:
    """Carga un manifiesto o reutiliza un objeto :class:`Backup`."""
    if isinstance(source, Backup):
        return source
    directory = Path(source).expanduser()
    manifest_path = directory / "manifest.json" if directory.is_dir() else directory
    try:
        data = json.loads(manifest_path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as exc:
        raise ValueError(f"No se pudo leer el manifiesto {manifest_path}: {exc}") from exc

    entries = [
        BackupEntry(original=Path(item["original"]), backup=Path(item["backup"]))
        for item in data.get("files", [])
        if item.get("original") and item.get("backup")
    ]
    return Backup(directory=manifest_path.parent.resolve(), entries=entries)


def restore_backup(
    source: Path | str | Backup,
    *,
    dry_run: bool = False,
) -> list[BackupEntry]:
    """Restaura los archivos de una copia. Devuelve lo que se restauró."""
    backup = read_backup(source)
    restored: list[BackupEntry] = []
    for entry in backup.entries:
        if not entry.backup.is_file():
            continue
        if not dry_run:
            entry.original.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(entry.backup, entry.original)
        restored.append(entry)
    return restored


def list_backups(destination: Path | str | None = None) -> list[Path]:
    """Lista las copias disponibles, de la más reciente a la más antigua."""
    base = Path(destination).expanduser() if destination else backup_root()
    if not base.is_dir():
        return []
    directories = [path for path in base.iterdir() if (path / "manifest.json").is_file()]
    return sorted(directories, key=lambda path: path.name, reverse=True)
