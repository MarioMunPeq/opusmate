"""Planificación y ejecución del lote de conversión."""

from __future__ import annotations

import os
from collections.abc import Callable, Sequence
from concurrent.futures import FIRST_COMPLETED, Future, ThreadPoolExecutor, wait
from dataclasses import dataclass, field
from enum import Enum
from pathlib import Path

from opusmate.core.audio import AudioStats
from opusmate.core.bitrate import plan_bitrate
from opusmate.core.convert import ConversionResult, convert_file
from opusmate.core.covers import copy_cover
from opusmate.core.files import iter_audio_files
from opusmate.core.formats import OPUS, OutputFormat
from opusmate.core.library import (
    LibraryEntry,
    already_converted,
    get_library_entries,
    record_conversion,
)
from opusmate.core.metatags import first_value
from opusmate.core.naming import DEFAULT_TEMPLATE, build_destination
from opusmate.core.spectrum import detect_fake_lossless
from opusmate.core.tags import CleanupRules, TrackMetadata, clean_tags


class JobStatus(str, Enum):
    """Estado de un archivo dentro del lote."""

    PENDING = "pending"
    CONVERTED = "converted"
    SKIPPED = "skipped"
    FAILED = "failed"
    DRY_RUN = "dry-run"
    CANCELLED = "cancelled"


@dataclass
class ConversionJob:
    """Un archivo pendiente de convertir."""

    source: Path
    destination: Path
    status: JobStatus = JobStatus.PENDING
    error: str | None = None
    used_cover: bool = False
    tag_changes: bool = False
    bitrate: int | None = None
    warnings: list[str] = field(default_factory=list)
    audio_stats: AudioStats | None = None


@dataclass
class ConversionOptions:
    """Opciones del pipeline de conversión."""

    input_path: Path
    output_dir: Path
    bitrate: int
    output_format: OutputFormat = OPUS
    template: str = DEFAULT_TEMPLATE
    rules: CleanupRules = field(default_factory=CleanupRules.default)
    recursive: bool = True
    overwrite: bool = False
    clean_tags: bool = True
    copy_covers: bool = True
    dry_run: bool = False
    workers: int = 1
    ffmpeg: Path | str = "ffmpeg"
    auto_bitrate: bool = False
    detect_fake_lossless: bool = False
    library_path: Path | None = None


ProgressCallback = Callable[[ConversionJob], None]
"""(job) -> None: se llama cuando un archivo termina (o se salta)."""


def default_workers() -> int:
    """Número de conversiones en paralelo razonable para ffmpeg."""
    return max(1, min(4, os.cpu_count() or 1))


def _excluded_output_dirs(root: Path, output_dir: Path) -> list[Path]:
    """Carpetas de salida que hay que dejar fuera del recorrido de entrada."""
    if not root.is_dir():
        return []
    resolved_root = root.resolve()
    resolved_output = output_dir.resolve()
    try:
        resolved_output.relative_to(resolved_root)
    except ValueError:
        return []  # la salida está fuera de la entrada
    if resolved_output == resolved_root:
        return []  # se escribe en la misma carpeta; los .opus no son entrada
    return [output_dir]


def _cached_source_data(entry: LibraryEntry) -> tuple[TrackMetadata, AudioStats]:
    tags = entry.tags
    artist = ", ".join(tags.get("artist", [])) or entry.artist
    metadata = TrackMetadata(
        artist=artist,
        title=entry.title or first_value(tags, "title"),
        album=entry.album or first_value(tags, "album"),
        track=entry.track or first_value(tags, "track"),
        albumartist=first_value(tags, "albumartist"),
        disc=first_value(tags, "discnumber"),
        year=first_value(tags, "date"),
        genre=first_value(tags, "genre"),
    )
    stats = AudioStats(
        path=entry.path,
        size=entry.size,
        duration=entry.duration,
        bitrate=entry.bitrate,
        lossless=entry.lossless,
        format=entry.format,
    )
    return metadata, stats


def build_jobs(
    options: ConversionOptions,
    inputs: Sequence[Path | str] | None = None,
) -> list[ConversionJob]:
    """Busca archivos de audio y calcula su destino.

    ``inputs`` permite planificar varias carpetas o archivos en un solo lote
    (lo usa la GUI al arrastrar varios elementos). Si se omite, se usa
    ``options.input_path``.
    """
    roots = [Path(item).expanduser() for item in (inputs or [options.input_path])]
    # Procesa primero las carpetas para que las rutas relativas sean estables
    # aunque también se haya soltado un archivo suelto dentro de una de ellas.
    roots.sort(key=lambda path: 0 if path.is_dir() else 1)
    jobs: list[ConversionJob] = []
    used_destinations: set[str] = set()
    seen_sources: set[str] = set()

    root_files: list[tuple[Path, Path, list[Path]]] = []
    sources_to_cache: list[Path] = []
    cache_seen: set[str] = set()
    for root in roots:
        input_root = root if root.is_dir() else root.parent
        exclude = _excluded_output_dirs(root, options.output_dir)
        sources = iter_audio_files(root, recursive=options.recursive, exclude_dirs=exclude)
        root_files.append((root, input_root, sources))
        for source in sources:
            source_key = os.path.normcase(str(source.resolve()))
            if source_key not in cache_seen:
                sources_to_cache.append(source)
                cache_seen.add(source_key)

    cached_entries = (
        get_library_entries(sources_to_cache, options.library_path)
        if options.library_path is not None
        else {}
    )
    for _root, input_root, sources in root_files:
        for source in sources:
            source_key = os.path.normcase(str(source.resolve()))
            if source_key in seen_sources:
                continue
            seen_sources.add(source_key)
            cached = (
                cached_entries.get(str(source.expanduser().resolve()))
                if options.library_path is not None
                else None
            )
            metadata, audio_stats = (
                _cached_source_data(cached) if cached is not None else (None, None)
            )
            destination = build_destination(
                source,
                input_root,
                options.output_dir,
                template=options.template,
                rules=options.rules,
                extension=options.output_format.extension,
                metadata=metadata,
            )

            # Dos archivos con el mismo artista/título en la misma carpeta no
            # deben pisarse. Añadimos el nombre original para desambiguar.
            destination_key = os.path.normcase(str(destination))
            if destination_key in used_destinations:
                counter = 1
                candidate = destination
                while destination_key in used_destinations:
                    suffix = f" ({source.stem})" if counter == 1 else f" ({source.stem} {counter})"
                    candidate = destination.with_name(
                        f"{destination.stem}{suffix}{destination.suffix}"
                    )
                    destination_key = os.path.normcase(str(candidate))
                    counter += 1
                destination = candidate
            used_destinations.add(destination_key)

            cached_conversion = (
                cached is not None
                and cached.status == "converted"
                and cached.converted_path is not None
                and cached.converted_path.resolve() == destination.resolve()
                and cached.converted_path.is_file()
            )
            library_says_converted = (
                cached_conversion
                if cached is not None
                else (
                    options.library_path is not None
                    and already_converted(source, destination, options.library_path)
                )
            )
            status = JobStatus.PENDING
            if not options.overwrite and (destination.exists() or library_says_converted):
                status = JobStatus.SKIPPED
            jobs.append(
                ConversionJob(
                    source=source,
                    destination=destination,
                    status=status,
                    audio_stats=audio_stats,
                )
            )
    return jobs


def _process_job(
    job: ConversionJob,
    options: ConversionOptions,
    should_cancel: Callable[[], bool] | None = None,
) -> ConversionJob:
    try:
        plan = plan_bitrate(
            options.bitrate,
            job.audio_stats or job.source,
            auto=options.auto_bitrate,
            lossless_output=options.output_format.lossless,
        )
        job.bitrate = plan.bitrate
        if plan.warning:
            job.warnings.append(plan.warning)
        if options.detect_fake_lossless:
            analysis = detect_fake_lossless(job.source, options.ffmpeg)
            if analysis is not None and analysis.suspicious:
                job.warnings.append(f"Posible falso sin pérdida: {analysis.reason}")

        result: ConversionResult = convert_file(
            job.source,
            job.destination,
            plan.bitrate,
            ffmpeg=options.ffmpeg,
            output_format=options.output_format,
            should_cancel=should_cancel,
        )
        if not result.success:
            job.status = JobStatus.CANCELLED if result.cancelled else JobStatus.FAILED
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

        if options.library_path is not None:
            try:
                record_conversion(job.source, job.destination, options.library_path)
            except Exception as exc:  # noqa: BLE001 - la biblioteca no rompe el lote
                job.warnings.append(f"No se pudo actualizar la biblioteca: {exc}")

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
    should_cancel: Callable[[], bool] | None = None,
) -> list[ConversionJob]:
    """Ejecuta los trabajos pendientes, en paralelo si ``workers`` > 1.

    ``should_cancel`` se consulta antes de lanzar cada archivo y, durante la
    conversión, permite cancelar el ffmpeg en curso. Los trabajos que aún no
    hayan empezado quedan como ``JobStatus.CANCELLED``.
    """
    callback = on_progress or (lambda _job: None)
    cancelled = should_cancel or (lambda: False)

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
            if cancelled():
                job.status = JobStatus.CANCELLED
                callback(job)
                continue
            _process_job(job, options, cancelled)
            callback(job)
        return jobs

    remaining = list(pending)
    with ThreadPoolExecutor(max_workers=workers) as executor:
        futures: dict[Future[ConversionJob], ConversionJob] = {}
        while remaining or futures:
            if cancelled() and remaining:
                for job in remaining:
                    job.status = JobStatus.CANCELLED
                    callback(job)
                remaining.clear()

            while remaining and len(futures) < workers and not cancelled():
                job = remaining.pop(0)
                futures[executor.submit(_process_job, job, options, cancelled)] = job

            if not futures:
                break

            done, _ = wait(futures, return_when=FIRST_COMPLETED)
            for future in done:
                futures.pop(future)
                callback(future.result())
    return jobs


def run_pipeline(
    options: ConversionOptions,
    *,
    on_progress: ProgressCallback | None = None,
    should_cancel: Callable[[], bool] | None = None,
    inputs: Sequence[Path | str] | None = None,
) -> list[ConversionJob]:
    """Atajo: planifica y ejecuta el lote completo."""
    jobs = build_jobs(options, inputs)
    return run_jobs(jobs, options, on_progress=on_progress, should_cancel=should_cancel)
