"""Planificación y ejecución del lote de conversión."""

from __future__ import annotations

import os
from collections.abc import Callable
from concurrent.futures import ThreadPoolExecutor, as_completed
from dataclasses import dataclass, field
from enum import Enum
from pathlib import Path

from opusmate.core.convert import ConversionResult, convert_file
from opusmate.core.covers import copy_cover
from opusmate.core.files import iter_audio_files
from opusmate.core.naming import DEFAULT_TEMPLATE, build_destination
from opusmate.core.tags import CleanupRules, clean_tags


class JobStatus(str, Enum):
    """Estado de un archivo dentro del lote."""

    PENDING = "pending"
    CONVERTED = "converted"
    SKIPPED = "skipped"
    FAILED = "failed"
    DRY_RUN = "dry-run"


@dataclass
class ConversionJob:
    """Un archivo pendiente de convertir."""

    source: Path
    destination: Path
    status: JobStatus = JobStatus.PENDING
    error: str | None = None
    used_cover: bool = False
    tag_changes: bool = False
    warnings: list[str] = field(default_factory=list)


@dataclass
class ConversionOptions:
    """Opciones del pipeline de conversión."""

    input_path: Path
    output_dir: Path
    bitrate: int
    template: str = DEFAULT_TEMPLATE
    rules: CleanupRules = field(default_factory=CleanupRules.default)
    recursive: bool = True
    overwrite: bool = False
    clean_tags: bool = True
    copy_covers: bool = True
    dry_run: bool = False
    workers: int = 1
    ffmpeg: Path | str = "ffmpeg"


ProgressCallback = Callable[[ConversionJob], None]
"""(job) -> None: se llama cuando un archivo termina (o se salta)."""


def default_workers() -> int:
    """Número de conversiones en paralelo razonable para ffmpeg."""
    return max(1, min(4, os.cpu_count() or 1))


def build_jobs(options: ConversionOptions) -> list[ConversionJob]:
    """Busca archivos de audio y calcula su destino."""
    root = options.input_path
    input_root = root if root.is_dir() else root.parent
    exclude: list[Path] = []
    if root.is_dir():
        resolved_root = root.resolve()
        resolved_output = options.output_dir.resolve()
        try:
            resolved_output.relative_to(resolved_root)
        except ValueError:
            pass  # la salida está fuera de la entrada
        else:
            if resolved_output != resolved_root:
                exclude.append(options.output_dir)

    files = iter_audio_files(root, recursive=options.recursive, exclude_dirs=exclude)
    jobs: list[ConversionJob] = []
    used_destinations: set[str] = set()
    for source in files:
        destination = build_destination(
            source,
            input_root,
            options.output_dir,
            template=options.template,
            rules=options.rules,
        )

        # Dos archivos con el mismo artista/título en la misma carpeta no deben
        # pisarse. Añadimos el nombre original para desambiguar.
        destination_key = os.path.normcase(str(destination))
        if destination_key in used_destinations:
            counter = 1
            candidate = destination
            while destination_key in used_destinations:
                suffix = f" ({source.stem})" if counter == 1 else f" ({source.stem} {counter})"
                candidate = destination.with_name(f"{destination.stem}{suffix}{destination.suffix}")
                destination_key = os.path.normcase(str(candidate))
                counter += 1
            destination = candidate
        used_destinations.add(destination_key)

        status = JobStatus.PENDING
        if destination.exists() and not options.overwrite:
            status = JobStatus.SKIPPED
        jobs.append(ConversionJob(source=source, destination=destination, status=status))
    return jobs


def _process_job(job: ConversionJob, options: ConversionOptions) -> ConversionJob:
    try:
        result: ConversionResult = convert_file(
            job.source,
            job.destination,
            options.bitrate,
            ffmpeg=options.ffmpeg,
        )
        if not result.success:
            job.status = JobStatus.FAILED
            job.error = result.error
            return job

        job.status = JobStatus.CONVERTED
        job.used_cover = result.used_cover

        if options.clean_tags:
            cleaned = clean_tags(job.destination, options.rules)
            if cleaned.error:
                job.warnings.append(cleaned.error)
            else:
                job.tag_changes = cleaned.changed

        if options.copy_covers:
            # embed_cover ya comprueba si ffmpeg dejó la portada incrustada.
            copy_cover(job.source, job.destination)

        return job
    except Exception as exc:  # noqa: BLE001 - un fallo aislado no tumba el lote
        job.status = JobStatus.FAILED
        job.error = f"error inesperado: {exc}"
        return job


def run_jobs(
    jobs: list[ConversionJob],
    options: ConversionOptions,
    *,
    on_progress: ProgressCallback | None = None,
) -> list[ConversionJob]:
    """Ejecuta los trabajos pendientes, en paralelo si ``workers`` > 1."""
    callback = on_progress or (lambda _job: None)

    for job in jobs:
        if job.status is JobStatus.SKIPPED:
            callback(job)

    pending = [job for job in jobs if job.status is JobStatus.PENDING]
    if options.dry_run:
        for job in pending:
            job.status = JobStatus.DRY_RUN
            callback(job)
        return jobs

    workers = max(1, options.workers)
    if workers == 1:
        for job in pending:
            _process_job(job, options)
            callback(job)
        return jobs

    with ThreadPoolExecutor(max_workers=workers) as executor:
        futures = {executor.submit(_process_job, job, options): job for job in pending}
        for future in as_completed(futures):
            job = future.result()
            callback(job)
    return jobs


def run_pipeline(
    options: ConversionOptions,
    *,
    on_progress: ProgressCallback | None = None,
) -> list[ConversionJob]:
    """Atajo: planifica y ejecuta el lote completo."""
    jobs = build_jobs(options)
    return run_jobs(jobs, options, on_progress=on_progress)
