"""Localización y ejecución de rsgain (ReplayGain)."""

from __future__ import annotations

import shutil
import subprocess
from dataclasses import dataclass
from pathlib import Path

from opusmate.core.convert import ToolInfo

RSGAIN_HELP = (
    "Instala rsgain y ponlo en el PATH, o indica su ruta con --rsgain. "
    "Descárgalo en https://github.com/complexlogic/rsgain/releases"
)


@dataclass(frozen=True)
class NormalizeResult:
    """Resultado de normalizar uno o varios archivos."""

    success: bool
    command: list[str]
    error: str | None = None


def _version(executable: Path) -> str | None:
    for flag in ("--version", "-v"):
        try:
            process = subprocess.run(
                [str(executable), flag],
                capture_output=True,
                text=True,
                encoding="utf-8",
                errors="replace",
                timeout=10,
            )
        except (OSError, subprocess.SubprocessError):
            continue
        if process.returncode == 0:
            lines = (process.stdout or process.stderr).splitlines()
            if lines:
                return lines[0].strip()
    return None


def find_rsgain(explicit: Path | str | None = None) -> Path | None:
    """Busca rsgain en la ruta indicada, en el PATH o en Documentos."""
    if explicit is not None:
        candidate = Path(explicit).expanduser()
        return candidate if candidate.is_file() else None

    executable = shutil.which("rsgain")
    if executable:
        return Path(executable)

    # Compatibilidad con la instalación que usaba el script original.
    documents = Path.home() / "Documents"
    candidates = [
        documents / "rsgain-3.8-win64" / "rsgain.exe",
        documents / "rsgain-win64" / "rsgain.exe",
    ]
    candidates.extend(sorted(documents.glob("rsgain-*-win64/rsgain.exe")))
    return next((candidate for candidate in candidates if candidate.is_file()), None)


def check_rsgain(explicit: Path | str | None = None) -> ToolInfo:
    """Comprueba rsgain y devuelve un mensaje útil si no está."""
    executable = find_rsgain(explicit)
    if executable is None:
        if explicit is not None:
            message = f"No existe el ejecutable de rsgain indicado: {explicit}"
        else:
            message = f"No encuentro rsgain. {RSGAIN_HELP}"
        return ToolInfo(name="rsgain", path=None, message=message)

    return ToolInfo(
        name="rsgain",
        path=executable,
        version=_version(executable),
        message=f"rsgain encontrado en {executable}",
    )


def normalize_files(
    paths: list[Path],
    executable: Path | str,
    *,
    dry_run: bool = False,
) -> NormalizeResult:
    """Aplica ReplayGain a los archivos indicados.

    Se mantienen las opciones del script original: modo pista (sin álbum),
    saltar archivos que ya tengan ReplayGain y usar 4 hilos.
    """
    command = [
        str(executable),
        "easy",
        "-p",
        "no_album",
        "-S",
        "-m",
        "4",
        *[str(path) for path in paths],
    ]
    if dry_run:
        return NormalizeResult(success=True, command=command)

    try:
        process = subprocess.run(
            command,
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
        )
    except FileNotFoundError:
        return NormalizeResult(
            success=False,
            command=command,
            error="No se encontró el ejecutable de rsgain",
        )
    except OSError as exc:
        return NormalizeResult(
            success=False,
            command=command,
            error=f"No se pudo ejecutar rsgain: {exc}",
        )

    if process.returncode != 0:
        detail = (process.stderr or process.stdout or "").strip()
        last_line = detail.splitlines()[-1] if detail else "error desconocido"
        return NormalizeResult(success=False, command=command, error=f"rsgain falló: {last_line}")

    return NormalizeResult(success=True, command=command)
