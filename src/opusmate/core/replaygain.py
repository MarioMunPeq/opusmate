"""Localización y ejecución de rsgain (ReplayGain)."""

from __future__ import annotations

import shutil
import subprocess
from dataclasses import dataclass
from pathlib import Path

from opusmate.core.convert import ToolInfo
from opusmate.core.files import SUPPORTED_EXTENSIONS, iter_audio_files
from opusmate.core.tools import find_bundled_tool

RSGAIN_HELP = (
    "Instala rsgain y ponlo en el PATH, o indica su ruta con --rsgain. "
    "Descárgalo en https://github.com/complexlogic/rsgain/releases"
)

# Objetivo de volumen recomendado por rsgain y por el script original.
DEFAULT_TARGET_LUFS = -18.0
MIN_TARGET_LUFS = -30.0
MAX_TARGET_LUFS = -5.0

# Evita superar el límite de longitud de línea de comandos en Windows.
BATCH_SIZE = 100


def validate_target_lufs(target_lufs: float) -> float:
    """Comprueba que el objetivo LUFS está en el rango que acepta rsgain."""
    if not MIN_TARGET_LUFS <= target_lufs <= MAX_TARGET_LUFS:
        raise ValueError(
            f"El objetivo debe estar entre {MIN_TARGET_LUFS:g} y {MAX_TARGET_LUFS:g} LUFS"
        )
    return target_lufs


@dataclass(frozen=True)
class NormalizeResult:
    """Resultado de normalizar uno o varios archivos."""

    success: bool
    commands: list[list[str]]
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
    """Busca rsgain: ruta explícita, empaquetado, PATH y Documentos."""
    if explicit is not None:
        candidate = Path(explicit).expanduser()
        return candidate if candidate.is_file() else None

    bundled = find_bundled_tool("rsgain")
    if bundled is not None:
        return bundled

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


def _custom_options(target_lufs: float) -> list[str]:
    return [
        "custom",
        "-s",
        "i",
        "-l",
        f"{target_lufs:g}",
        "-c",
        "p",
        "-m",
        "0",
        "-S",
        "-q",
    ]


def build_commands(
    paths: list[Path],
    executable: Path | str,
    *,
    target_lufs: float = DEFAULT_TARGET_LUFS,
) -> list[list[str]]:
    """Construye los comandos de rsgain según lo que se le pase.

    ``easy`` solo acepta una carpeta y no permite cambiar el objetivo LUFS. Para
    archivos sueltos (o para un objetivo distinto) se usa ``custom`` en lotes.
    """
    validate_target_lufs(target_lufs)
    if len(paths) == 1 and paths[0].is_dir():
        if target_lufs == DEFAULT_TARGET_LUFS:
            return [
                [
                    str(executable),
                    "easy",
                    "-p",
                    "no_album",
                    "-S",
                    "-q",
                    "-m",
                    "4",
                    str(paths[0]),
                ]
            ]
        paths = iter_audio_files(paths[0], recursive=True, extensions=SUPPORTED_EXTENSIONS)
    elif any(path.is_dir() for path in paths):
        expanded: list[Path] = []
        for path in paths:
            if path.is_dir():
                expanded.extend(
                    iter_audio_files(path, recursive=True, extensions=SUPPORTED_EXTENSIONS)
                )
            else:
                expanded.append(path)
        paths = expanded

    files = [str(path) for path in paths]
    if not files:
        return []
    options = _custom_options(target_lufs)
    return [
        [str(executable), *options, *files[index : index + BATCH_SIZE]]
        for index in range(0, len(files), BATCH_SIZE)
    ]


def normalize_files(
    paths: list[Path],
    executable: Path | str,
    *,
    dry_run: bool = False,
    target_lufs: float = DEFAULT_TARGET_LUFS,
) -> NormalizeResult:
    """Aplica ReplayGain a una carpeta o a una lista de archivos.

    - Una carpeta se procesa con ``rsgain easy -p no_album`` (recursivo y con
      4 hilos), igual que el script original.
    - Una lista de archivos se procesa con ``rsgain custom`` en modo pista.
    - En ambos casos se saltan los archivos que ya tengan ReplayGain.
    - ``target_lufs`` permite cambiar el objetivo de volumen.
    """
    commands = build_commands(paths, executable, target_lufs=target_lufs)
    if dry_run or not commands:
        return NormalizeResult(success=True, commands=commands)

    for command in commands:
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
                commands=commands,
                error="No se encontró el ejecutable de rsgain",
            )
        except OSError as exc:
            return NormalizeResult(
                success=False,
                commands=commands,
                error=f"No se pudo ejecutar rsgain: {exc}",
            )

        if process.returncode != 0:
            detail = (process.stderr or process.stdout or "").strip()
            last_line = detail.splitlines()[-1] if detail else "error desconocido"
            return NormalizeResult(
                success=False,
                commands=commands,
                error=f"rsgain falló: {last_line}",
            )

    return NormalizeResult(success=True, commands=commands)
