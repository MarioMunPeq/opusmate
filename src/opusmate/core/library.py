"""Biblioteca SQLite con escaneo incremental y estado de conversión."""

from __future__ import annotations

import hashlib
import json
import os
import sqlite3
from collections.abc import Iterator
from contextlib import contextmanager
from dataclasses import dataclass, field
from datetime import datetime, timezone
from pathlib import Path

from opusmate.core.audio import probe_audio
from opusmate.core.files import SUPPORTED_EXTENSIONS, iter_audio_files
from opusmate.core.metatags import first_value, read_tags

LIBRARY_ENV = "OPUSMATE_LIBRARY"
_SCHEMA = """
CREATE TABLE IF NOT EXISTS files (
    path TEXT PRIMARY KEY,
    size INTEGER NOT NULL DEFAULT 0,
    mtime_ns INTEGER NOT NULL DEFAULT 0,
    hash TEXT,
    duration REAL,
    bitrate INTEGER,
    lossless INTEGER NOT NULL DEFAULT 0,
    format TEXT,
    artist TEXT,
    title TEXT,
    album TEXT,
    track TEXT,
    tags TEXT,
    status TEXT NOT NULL DEFAULT 'pending',
    converted_path TEXT,
    error TEXT,
    updated_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_files_status ON files(status);
CREATE INDEX IF NOT EXISTS idx_files_format ON files(format);
"""


def default_library_path() -> Path:
    """Ruta de la base de datos (``OPUSMATE_LIBRARY`` o datos locales)."""
    override = os.environ.get(LIBRARY_ENV)
    if override:
        return Path(override).expanduser()
    local = os.environ.get("LOCALAPPDATA")
    if local:
        return Path(local) / "opusmate" / "library.sqlite3"
    xdg = os.environ.get("XDG_DATA_HOME")
    base = Path(xdg) if xdg else Path.home() / ".local" / "share"
    return base / "opusmate" / "library.sqlite3"


def _now() -> str:
    return datetime.now(timezone.utc).isoformat(timespec="seconds")


def _path_key(path: Path | str) -> str:
    return str(Path(path).expanduser().resolve())


def _sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        while chunk := handle.read(1024 * 1024):
            digest.update(chunk)
    return digest.hexdigest()


@contextmanager
def _connect(db_path: Path | str | None = None) -> Iterator[sqlite3.Connection]:
    target = Path(db_path).expanduser() if db_path else default_library_path()
    target.parent.mkdir(parents=True, exist_ok=True)
    connection = sqlite3.connect(target, timeout=30)
    connection.row_factory = sqlite3.Row
    try:
        connection.execute("PRAGMA journal_mode=WAL")
        connection.executescript(_SCHEMA)
        yield connection
        connection.commit()
    finally:
        connection.close()


@dataclass
class LibraryEntry:
    """Fila de la biblioteca."""

    path: Path
    size: int = 0
    mtime_ns: int = 0
    hash: str | None = None
    duration: float | None = None
    bitrate: int | None = None
    lossless: bool = False
    format: str = ""
    artist: str = ""
    title: str = ""
    album: str = ""
    track: str = ""
    tags: dict[str, list[str]] = field(default_factory=dict)
    status: str = "pending"
    converted_path: Path | None = None
    error: str | None = None
    updated_at: str = ""

    @classmethod
    def from_row(cls, row: sqlite3.Row) -> LibraryEntry:
        try:
            tags = json.loads(row["tags"] or "{}")
        except (TypeError, json.JSONDecodeError):
            tags = {}
        converted = row["converted_path"]
        return cls(
            path=Path(row["path"]),
            size=int(row["size"] or 0),
            mtime_ns=int(row["mtime_ns"] or 0),
            hash=row["hash"],
            duration=row["duration"],
            bitrate=row["bitrate"],
            lossless=bool(row["lossless"]),
            format=row["format"] or "",
            artist=row["artist"] or "",
            title=row["title"] or "",
            album=row["album"] or "",
            track=row["track"] or "",
            tags=tags if isinstance(tags, dict) else {},
            status=row["status"] or "pending",
            converted_path=Path(converted) if converted else None,
            error=row["error"],
            updated_at=row["updated_at"] or "",
        )


@dataclass
class LibraryScanResult:
    """Resumen de un escaneo incremental."""

    db_path: Path
    root: Path
    total: int = 0
    added: int = 0
    updated: int = 0
    unchanged: int = 0


@dataclass
class LibraryStats:
    """Totales de la biblioteca y ahorro de las conversiones registradas."""

    total_files: int = 0
    total_size: int = 0
    total_duration: float = 0.0
    converted: int = 0
    pending: int = 0
    failed: int = 0
    by_format: dict[str, int] = field(default_factory=dict)
    converted_source_size: int = 0
    converted_output_size: int = 0
    missing_outputs: int = 0

    @property
    def saved_bytes(self) -> int:
        return self.converted_source_size - self.converted_output_size

    @property
    def savings_percent(self) -> float:
        if self.converted_source_size <= 0:
            return 0.0
        return self.saved_bytes / self.converted_source_size * 100.0


def _upsert(
    connection: sqlite3.Connection,
    path: Path,
    *,
    size: int,
    mtime_ns: int,
    hash_value: str | None,
    duration: float | None,
    bitrate: int | None,
    lossless: bool,
    format_name: str,
    tags: dict[str, list[str]],
    status: str,
    converted_path: str | None = None,
    error: str | None = None,
) -> None:
    connection.execute(
        """
        INSERT INTO files (
            path, size, mtime_ns, hash, duration, bitrate, lossless, format,
            artist, title, album, track, tags, status, converted_path, error, updated_at
        ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
        ON CONFLICT(path) DO UPDATE SET
            size=excluded.size,
            mtime_ns=excluded.mtime_ns,
            hash=COALESCE(excluded.hash, files.hash),
            duration=excluded.duration,
            bitrate=excluded.bitrate,
            lossless=excluded.lossless,
            format=excluded.format,
            artist=excluded.artist,
            title=excluded.title,
            album=excluded.album,
            track=excluded.track,
            tags=excluded.tags,
            status=excluded.status,
            converted_path=excluded.converted_path,
            error=excluded.error,
            updated_at=excluded.updated_at
        """,
        (
            _path_key(path),
            size,
            mtime_ns,
            hash_value,
            duration,
            bitrate,
            1 if lossless else 0,
            format_name,
            first_value(tags, "artist"),
            first_value(tags, "title"),
            first_value(tags, "album"),
            first_value(tags, "track"),
            json.dumps(tags, ensure_ascii=False),
            status,
            converted_path,
            error,
            _now(),
        ),
    )


def scan_library(
    root: Path | str,
    db_path: Path | str | None = None,
    *,
    recursive: bool = True,
    compute_hash: bool = True,
) -> LibraryScanResult:
    """Escanea solo archivos nuevos o modificados (tamaño + fecha)."""
    root = Path(root).expanduser()
    target = Path(db_path).expanduser() if db_path else default_library_path()
    files = iter_audio_files(
        root,
        recursive=recursive,
        extensions=SUPPORTED_EXTENSIONS,
    )
    result = LibraryScanResult(db_path=target, root=root, total=len(files))
    with _connect(target) as connection:
        for path in files:
            try:
                stat = path.stat()
            except OSError:
                continue
            key = _path_key(path)
            existing = connection.execute(
                "SELECT size, mtime_ns, hash, status, converted_path FROM files WHERE path = ?",
                (key,),
            ).fetchone()
            if (
                existing is not None
                and int(existing["size"]) == stat.st_size
                and int(existing["mtime_ns"]) == stat.st_mtime_ns
            ):
                result.unchanged += 1
                continue

            stats = probe_audio(path)
            tags = read_tags(path)
            hash_value = _sha256(path) if compute_hash else (existing["hash"] if existing else None)
            status = "pending"
            converted_path = None
            # Si el archivo cambió, la conversión anterior ya no es válida.
            if existing is not None:
                result.updated += 1
            else:
                result.added += 1
            _upsert(
                connection,
                path,
                size=stat.st_size,
                mtime_ns=stat.st_mtime_ns,
                hash_value=hash_value,
                duration=stats.duration,
                bitrate=stats.effective_bitrate,
                lossless=stats.lossless,
                format_name=stats.format,
                tags=tags,
                status=status,
                converted_path=converted_path,
            )
    return result


def record_conversion(
    source: Path | str,
    destination: Path | str,
    db_path: Path | str | None = None,
    *,
    status: str = "converted",
    error: str | None = None,
    compute_hash: bool = False,
) -> None:
    """Guarda que ``source`` se convirtió correctamente a ``destination``."""
    source = Path(source)
    destination = Path(destination)
    target = Path(db_path).expanduser() if db_path else default_library_path()
    try:
        stat = source.stat()
    except OSError:
        stat = None
    if stat is not None and target.is_file():
        with _connect(target) as connection:
            row = connection.execute(
                "SELECT size, mtime_ns FROM files WHERE path = ?",
                (_path_key(source),),
            ).fetchone()
            if (
                row is not None
                and int(row["size"]) == stat.st_size
                and int(row["mtime_ns"]) == stat.st_mtime_ns
            ):
                connection.execute(
                    """
                    UPDATE files
                    SET status = ?, converted_path = ?, error = ?, updated_at = ?
                    WHERE path = ?
                    """,
                    (
                        status,
                        _path_key(destination),
                        error,
                        _now(),
                        _path_key(source),
                    ),
                )
                return
    stats = probe_audio(source)
    tags = read_tags(source)
    hash_value = _sha256(source) if compute_hash and source.is_file() else None
    with _connect(target) as connection:
        _upsert(
            connection,
            source,
            size=stat.st_size if stat else stats.size,
            mtime_ns=stat.st_mtime_ns if stat else 0,
            hash_value=hash_value,
            duration=stats.duration,
            bitrate=stats.effective_bitrate,
            lossless=stats.lossless,
            format_name=stats.format,
            tags=tags,
            status=status,
            converted_path=_path_key(destination),
            error=error,
        )


def get_library_entry(
    source: Path | str,
    db_path: Path | str | None = None,
) -> LibraryEntry | None:
    """Devuelve una fila cacheada solo si tamaño y mtime siguen vigentes."""
    source = Path(source)
    return get_library_entries([source], db_path).get(_path_key(source))


def get_library_entries(
    sources: list[Path | str],
    db_path: Path | str | None = None,
) -> dict[str, LibraryEntry]:
    """Carga filas vigentes de varios archivos usando una sola conexión SQLite."""
    target = Path(db_path).expanduser() if db_path else default_library_path()
    if not target.is_file():
        return {}
    candidates: dict[str, tuple[Path, os.stat_result]] = {}
    for item in sources:
        path = Path(item)
        try:
            candidates[_path_key(path)] = (path, path.stat())
        except OSError:
            continue
    if not candidates:
        return {}
    cached: dict[str, LibraryEntry] = {}
    with _connect(target) as connection:
        for key, (_path, stat) in candidates.items():
            row = connection.execute(
                "SELECT * FROM files WHERE path = ?",
                (key,),
            ).fetchone()
            if (
                row is not None
                and int(row["size"]) == stat.st_size
                and int(row["mtime_ns"]) == stat.st_mtime_ns
            ):
                cached[key] = LibraryEntry.from_row(row)
    return cached


def already_converted(
    source: Path | str,
    destination: Path | str,
    db_path: Path | str | None = None,
) -> bool:
    """True si la base confirma que ese origen ya generó este destino."""
    source = Path(source)
    destination = Path(destination)
    target = Path(db_path).expanduser() if db_path else default_library_path()
    if not target.is_file():
        return False
    try:
        stat = source.stat()
    except OSError:
        return False
    with _connect(target) as connection:
        row = connection.execute(
            "SELECT size, mtime_ns, status, converted_path FROM files WHERE path = ?",
            (_path_key(source),),
        ).fetchone()
    if row is None or row["status"] != "converted" or not row["converted_path"]:
        return False
    if int(row["size"]) != stat.st_size or int(row["mtime_ns"]) != stat.st_mtime_ns:
        return False
    if _path_key(destination) != row["converted_path"]:
        return False
    return Path(row["converted_path"]).is_file()


def library_list(
    db_path: Path | str | None = None,
    *,
    status: str | None = None,
    search: str | None = None,
    limit: int | None = None,
) -> list[LibraryEntry]:
    """Lista las filas de la biblioteca con filtros opcionales."""
    target = Path(db_path).expanduser() if db_path else default_library_path()
    if not target.is_file():
        return []
    clauses: list[str] = []
    values: list[object] = []
    if status:
        clauses.append("status = ?")
        values.append(status)
    if search:
        clauses.append("(artist LIKE ? OR title LIKE ? OR album LIKE ? OR path LIKE ?)")
        pattern = f"%{search}%"
        values.extend([pattern, pattern, pattern, pattern])
    query = "SELECT * FROM files"
    if clauses:
        query += " WHERE " + " AND ".join(clauses)
    query += " ORDER BY artist, album, track, path"
    if limit is not None:
        query += " LIMIT ?"
        values.append(limit)
    with _connect(target) as connection:
        rows = connection.execute(query, values).fetchall()
    return [LibraryEntry.from_row(row) for row in rows]


def library_stats(db_path: Path | str | None = None) -> LibraryStats:
    """Calcula totales, estados y ahorro de las conversiones registradas."""
    target = Path(db_path).expanduser() if db_path else default_library_path()
    if not target.is_file():
        return LibraryStats()
    with _connect(target) as connection:
        rows = connection.execute("SELECT * FROM files").fetchall()
    stats = LibraryStats()
    for row in rows:
        stats.total_files += 1
        stats.total_size += int(row["size"] or 0)
        if row["duration"]:
            stats.total_duration += float(row["duration"])
        status = row["status"] or "pending"
        if status == "converted":
            stats.converted += 1
            stats.converted_source_size += int(row["size"] or 0)
            converted_path = row["converted_path"]
            if converted_path and Path(converted_path).is_file():
                stats.converted_output_size += Path(converted_path).stat().st_size
            else:
                stats.missing_outputs += 1
        elif status == "failed":
            stats.failed += 1
        else:
            stats.pending += 1
        format_name = row["format"] or "desconocido"
        stats.by_format[format_name] = stats.by_format.get(format_name, 0) + 1
    return stats
