"""Búsqueda de archivos de audio y utilidades de rutas."""

from __future__ import annotations

from collections.abc import Collection, Iterable, Sequence
from pathlib import Path

# Formatos de entrada que el script original sabía abrir con ffmpeg.
AUDIO_EXTENSIONS: frozenset[str] = frozenset(
    {".mp3", ".m4a", ".flac", ".wav", ".ogg", ".wma", ".aac"}
)
OPUS_EXTENSION = ".opus"
# Para limpiar, escanear o normalizar también aceptamos los .opus generados.
SUPPORTED_EXTENSIONS: frozenset[str] = AUDIO_EXTENSIONS | {OPUS_EXTENSION}


def is_audio_file(path: Path) -> bool:
    """True si la ruta tiene una extensión de audio soportada."""
    return path.is_file() and path.suffix.lower() in AUDIO_EXTENSIONS


def _is_relative_to(path: Path, parent: Path) -> bool:
    try:
        path.relative_to(parent)
    except ValueError:
        return False
    return True


def _is_hidden(path: Path, root: Path) -> bool:
    """Ignora archivos y carpetas ocultos (p. ej. ``.git``)."""
    return any(part.startswith(".") for part in path.relative_to(root).parts)


def iter_audio_files(
    root: Path | str,
    *,
    recursive: bool = True,
    exclude_dirs: Iterable[Path] = (),
    extensions: Collection[str] | None = None,
) -> list[Path]:
    """Devuelve los archivos de audio de ``root``, ordenados.

    - Si ``root`` es un archivo, se devuelve (si es de audio) sin mirar nada más.
    - Si es una carpeta, se recorre respetando subcarpetas cuando ``recursive``.
    - ``exclude_dirs`` permite dejar fuera la carpeta de salida, por ejemplo.
    - ``extensions`` cambia las extensiones aceptadas (por defecto, formatos de
      entrada; usa ``SUPPORTED_EXTENSIONS`` para incluir ``.opus``).
    """
    root = Path(root).expanduser()
    allowed = (
        frozenset(extension.lower() for extension in extensions)
        if extensions is not None
        else AUDIO_EXTENSIONS
    )

    if root.is_file():
        return [root] if root.suffix.lower() in allowed else []

    if not root.is_dir():
        return []

    excluded = [path.resolve() for path in exclude_dirs]
    candidates = root.rglob("*") if recursive else root.iterdir()
    files = [
        path
        for path in candidates
        if path.is_file()
        and path.suffix.lower() in allowed
        and not _is_hidden(path, root)
        and not any(_is_relative_to(path.resolve(), directory) for directory in excluded)
    ]
    return sorted(files)


def default_output_dir(inputs: Sequence[Path | str]) -> Path:
    """Carpeta de salida por defecto para una o varias entradas.

    Se toma la primera entrada: si es una carpeta, ``<carpeta>/opus``; si es un
    archivo, ``<carpeta del archivo>/opus``.
    """
    if not inputs:
        raise ValueError("Hace falta al menos una entrada para calcular la salida")
    first = Path(inputs[0]).expanduser()
    base = first if first.is_dir() else first.parent
    return base / "opus"
