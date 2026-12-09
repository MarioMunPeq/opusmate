"""Interfaz de línea de comandos de opusmate (typer + rich)."""

from __future__ import annotations

import time
from collections.abc import Callable
from dataclasses import replace
from pathlib import Path
from typing import NoReturn

import typer
from rich import box
from rich.console import Console
from rich.markup import escape
from rich.panel import Panel
from rich.progress import (
    BarColumn,
    MofNCompleteColumn,
    Progress,
    SpinnerColumn,
    TextColumn,
    TimeElapsedColumn,
)
from rich.table import Table

from opusmate import __version__
from opusmate.core.backup import create_backup, list_backups, restore_backup
from opusmate.core.compare import (
    compare_files,
    compare_libraries,
    extract_ab_preview,
)
from opusmate.core.config import (
    Config,
    config_path,
    load_config,
    save_config,
    set_config_value,
)
from opusmate.core.convert import check_ffmpeg, find_ffprobe
from opusmate.core.covers import (
    CoverLookupError,
    embed_cover,
    embed_cover_file,
    extract_cover,
    fetch_cover,
    find_missing_covers,
    has_cover,
    remove_cover,
    resize_cover,
)
from opusmate.core.cue import DEFAULT_SPLIT_TEMPLATE, SPLIT_FIELDS, load_cue, split_cue
from opusmate.core.duplicates import (
    group_duplicates,
    inspect_audio,
    move_duplicates,
)
from opusmate.core.files import SUPPORTED_EXTENSIONS, default_output_dir, iter_audio_files
from opusmate.core.formats import FORMAT_CHOICES, resolve_format
from opusmate.core.library import (
    default_library_path,
    library_list,
    library_stats,
    scan_library,
)
from opusmate.core.metadata import (
    DEFAULT_UNWANTED,
    batch_update,
    find_incomplete,
    load_text_rules,
    normalize_tags,
    prune_tags,
    tags_from_filename,
    tags_to_filename,
)
from opusmate.core.naming import DEFAULT_TEMPLATE, TEMPLATE_FIELDS
from opusmate.core.organize import DEFAULT_ORGANIZE_TEMPLATE, ORGANIZE_FIELDS, organize_files
from opusmate.core.pipeline import (
    ConversionJob,
    ConversionOptions,
    JobStatus,
    build_jobs,
    default_workers,
    run_jobs,
)
from opusmate.core.playlist import build_m3u, write_m3u
from opusmate.core.presets import (
    CLI_PRESET_CHOICES,
    PRESET_CHOICES,
    is_auto_preset,
    resolve_bitrate,
)
from opusmate.core.r128 import RECOMMENDED_TARGETS, normalize_opus_files
from opusmate.core.replaygain import (
    check_rsgain,
    normalize_files,
    validate_target_lufs,
)
from opusmate.core.report import write_report
from opusmate.core.scan import ScanEntry, scan_audio
from opusmate.core.tags import CleanupRules, TagCleanResult, clean_tags, load_rules
from opusmate.core.watermarks import (
    apply_watermarks,
    detect_watermarks,
    load_watermark_rules,
)

console = Console()
app = typer.Typer(
    name="opusmate",
    help=(
        "Convierte música a Opus, limpia tags de spotdown y normaliza el volumen.\n\n"
        "La conversión no toca los originales: escribe archivos .opus nuevos."
    ),
    no_args_is_help=True,
    add_completion=False,
    rich_markup_mode="rich",
)

STATUS_LABEL = {
    JobStatus.CONVERTED: "[green]convertido[/green]",
    JobStatus.SKIPPED: "[yellow]saltado[/yellow]",
    JobStatus.FAILED: "[red]fallido[/red]",
    JobStatus.DRY_RUN: "[cyan]simulado[/cyan]",
    JobStatus.PENDING: "[dim]pendiente[/dim]",
    JobStatus.CANCELLED: "[yellow]cancelado[/yellow]",
}


def _fail(message: str, hint: str | None = None) -> NoReturn:
    """Muestra un error claro y sale con código 1."""
    body = escape(message)
    if hint:
        body += f"\n\n[dim]{escape(hint)}[/dim]"
    console.print(Panel(body, title="[red]Error[/red]", border_style="red"))
    raise typer.Exit(1)


def _warn(message: str) -> None:
    console.print(f"[yellow]![/yellow] {escape(message)}")


def _ok(message: str) -> None:
    console.print(f"[green]✓[/green] {escape(message)}")


def _print_tool(info: object) -> None:
    """Muestra el resultado de comprobar una herramienta externa."""
    path = getattr(info, "path", None)
    name = getattr(info, "name", "herramienta")
    if path is None:
        return
    version = getattr(info, "version", None)
    suffix = f" [dim]({escape(str(version))})[/dim]" if version else ""
    console.print(f"[green]✓[/green] {escape(str(name))}: [dim]{escape(str(path))}[/dim]{suffix}")


def _load_rules(path: Path | None) -> CleanupRules:
    try:
        return load_rules(path)
    except (OSError, ValueError) as exc:
        _fail("No se pudieron cargar las reglas de limpieza.", str(exc))


def _load_settings():
    try:
        return load_config()
    except ValueError as exc:
        _fail("No se pudo cargar la configuración de usuario.", str(exc))


def _backup_files(paths: list[Path], label: str) -> None:
    files = [path for path in paths if path.is_file()]
    if not files:
        return
    backup = create_backup(files, label=label)
    _ok(f"Copia de seguridad en {backup.directory}")


def _confirm_apply(prompt: str, yes: bool) -> bool:
    if yes:
        return True
    return typer.confirm(prompt, default=False)


def _write_report(rows: list[dict[str, object]], path: Path | None) -> None:
    if path is None:
        return
    try:
        written = write_report(rows, path)
    except (OSError, ValueError) as exc:
        _fail("No se pudo escribir el informe.", str(exc))
    _ok(f"Informe escrito en {written}")


def _split_fields(value: str | None, default: tuple[str, ...]) -> list[str]:
    if value is None or not value.strip():
        return list(default)
    return [item.strip().lower() for item in value.split(",") if item.strip()]


def _assign_fields(
    *,
    artist: str | None = None,
    album: str | None = None,
    albumartist: str | None = None,
    title: str | None = None,
    genre: str | None = None,
    year: str | None = None,
    track: str | None = None,
    comment: str | None = None,
) -> dict[str, str]:
    values = {
        "artist": artist,
        "album": album,
        "albumartist": albumartist,
        "title": title,
        "genre": genre,
        "year": year,
        "track": track,
        "comment": comment,
    }
    return {name: value for name, value in values.items() if value is not None}


def _format_quality_label(info: object) -> str:
    bitrate = getattr(info, "bitrate", None)
    duration = getattr(info, "duration", None)
    parts: list[str] = []
    if bitrate:
        parts.append(f"{int(bitrate) // 1000} kbps")
    if duration is not None:
        parts.append(_format_seconds(duration))
    if getattr(info, "lossless", False):
        parts.append("sin pérdida")
    return " · ".join(parts) or "-"


def _format_seconds(seconds: float | None) -> str:
    if seconds is None:
        return "-"
    total = int(round(seconds))
    minutes, seconds = divmod(total, 60)
    hours, minutes = divmod(minutes, 60)
    if hours:
        return f"{hours}:{minutes:02d}:{seconds:02d}"
    return f"{minutes}:{seconds:02d}"


def _format_elapsed(seconds: float) -> str:
    if seconds < 60:
        return f"{seconds:.1f} s"
    minutes, rest = divmod(int(seconds), 60)
    return f"{minutes} min {rest:02d} s"


def _counts(jobs: list[ConversionJob]) -> dict[JobStatus, int]:
    counts = {status: 0 for status in JobStatus}
    for job in jobs:
        counts[job.status] += 1
    return counts


def _make_progress() -> Progress:
    return Progress(
        SpinnerColumn(),
        TextColumn("[progress.description]{task.description}"),
        BarColumn(),
        MofNCompleteColumn(),
        TimeElapsedColumn(),
        console=console,
        transient=True,
    )


def _print_job_errors(jobs: list[ConversionJob]) -> None:
    failures = [job for job in jobs if job.status is JobStatus.FAILED]
    if not failures:
        return
    table = Table(title="Archivos con problemas", box=box.SIMPLE, title_justify="left")
    table.add_column("Archivo", overflow="fold")
    table.add_column("Motivo", style="red", overflow="fold")
    for job in failures:
        table.add_row(escape(str(job.source)), escape(job.error or "error desconocido"))
    console.print(table)


def _print_warnings(jobs: list[ConversionJob]) -> None:
    warnings = [(job.source, warning) for job in jobs for warning in job.warnings]
    if not warnings:
        return
    table = Table(title="Avisos", box=box.SIMPLE, title_justify="left")
    table.add_column("Archivo", overflow="fold")
    table.add_column("Aviso", style="yellow", overflow="fold")
    for source, warning in warnings:
        table.add_row(escape(str(source)), escape(warning))
    console.print(table)


def _print_summary(
    jobs: list[ConversionJob],
    output_dir: Path,
    elapsed: float,
    normalize_note: str,
) -> None:
    counts = _counts(jobs)
    table = Table(title="Resumen", box=box.ROUNDED, title_justify="left")
    table.add_column("Concepto", style="bold")
    table.add_column("Valor", justify="right")
    table.add_row("Convertidos", str(counts[JobStatus.CONVERTED]))
    table.add_row("Saltados (ya existían)", str(counts[JobStatus.SKIPPED]))
    table.add_row("Fallidos", str(counts[JobStatus.FAILED]))
    if counts[JobStatus.DRY_RUN]:
        table.add_row("Simulados", str(counts[JobStatus.DRY_RUN]))
    if counts[JobStatus.CANCELLED]:
        table.add_row("Cancelados", str(counts[JobStatus.CANCELLED]))
    table.add_row("Salida", escape(str(output_dir)))
    table.add_row("Normalización", escape(normalize_note))
    table.add_row("Tiempo", _format_elapsed(elapsed))
    console.print(table)


def _print_dry_run_table(jobs: list[ConversionJob]) -> None:
    planned = [job for job in jobs if job.status is JobStatus.DRY_RUN]
    if not planned:
        return
    table = Table(title="Conversiones previstas", box=box.SIMPLE, title_justify="left")
    table.add_column("Origen", overflow="fold")
    table.add_column("Destino", overflow="fold")
    limit = 50
    for job in planned[:limit]:
        table.add_row(escape(str(job.source)), escape(str(job.destination)))
    console.print(table)
    if len(planned) > limit:
        console.print(f"[dim]... y {len(planned) - limit} más[/dim]")


def _version_callback(value: bool | None) -> None:
    if value:
        console.print(f"opusmate {__version__}")
        raise typer.Exit()


@app.callback()
def _callback(
    version: bool | None = typer.Option(
        None,
        "--version",
        callback=_version_callback,
        is_eager=True,
        help="Muestra la versión y sale.",
    ),
) -> None:
    """Convierte, limpia y normaliza tu biblioteca musical."""


@app.command("convert")
def convert_command(
    source: Path = typer.Argument(
        ...,
        exists=True,
        readable=True,
        help="Archivo de audio o carpeta de entrada.",
    ),
    output: Path | None = typer.Option(
        None,
        "--output",
        "-o",
        help="Carpeta de salida. Por defecto: <entrada>/opus.",
    ),
    preset: str | None = typer.Option(
        None,
        "--preset",
        "-p",
        help=(
            "Calidad: "
            + ", ".join(CLI_PRESET_CHOICES)
            + ". 'auto' elige según el original. Por defecto: 128."
        ),
    ),
    kbps: int | None = typer.Option(
        None,
        "--kbps",
        help="Bitrate manual en kbps. Con 'personalizado' es obligatorio.",
    ),
    output_format: str | None = typer.Option(
        None,
        "--format",
        "-f",
        help="Formato de salida: " + ", ".join(FORMAT_CHOICES) + ". Por defecto: opus.",
    ),
    recursive: bool = typer.Option(
        True,
        "--recursive/--no-recursive",
        help="Buscar también dentro de subcarpetas.",
    ),
    jobs: int | None = typer.Option(
        None,
        "--jobs",
        "-j",
        min=1,
        help="Conversiones en paralelo. Por defecto: hasta 4 según la CPU.",
    ),
    template: str | None = typer.Option(
        None,
        "--template",
        help="Plantilla de nombre. Campos: " + ", ".join(TEMPLATE_FIELDS),
    ),
    rules: Path | None = typer.Option(
        None,
        "--rules",
        exists=True,
        dir_okay=False,
        readable=True,
        help="TOML con reglas de limpieza de tags.",
    ),
    clean: bool | None = typer.Option(
        None,
        "--clean/--no-clean",
        help="Limpiar tags de spotdown tras convertir.",
    ),
    covers: bool | None = typer.Option(
        None,
        "--covers/--no-covers",
        help="Copiar la carátula incrustada del original.",
    ),
    normalize: bool | None = typer.Option(
        None,
        "--normalize/--no-normalize",
        help="Normalizar volumen al terminar (R128 en Opus, rsgain en el resto).",
    ),
    rsgain: Path | None = typer.Option(
        None,
        "--rsgain",
        help="Ruta a rsgain si no está en el PATH.",
    ),
    target_lufs: float | None = typer.Option(
        None,
        "--target-lufs",
        help=(
            "Objetivo de volumen en LUFS (por defecto -18). "
            f"Recomendados: {', '.join(f'{value:g}' for value in RECOMMENDED_TARGETS)}."
        ),
    ),
    check_lossless: bool = typer.Option(
        True,
        "--check-lossless/--no-check-lossless",
        help="Analizar el espectro de FLAC/WAV para detectar falsos sin pérdida.",
    ),
    use_library: bool = typer.Option(
        True,
        "--library/--no-library",
        help="Usar la base SQLite para saltar conversiones ya registradas.",
    ),
    library_db: Path | None = typer.Option(
        None,
        "--library-path",
        help="Ruta de la base SQLite. Por defecto: la biblioteca del usuario.",
    ),
    report: Path | None = typer.Option(
        None,
        "--report",
        help="Guarda el resultado en un informe .json o .csv.",
    ),
    dry_run: bool = typer.Option(
        False,
        "--dry-run",
        help="Muestra lo que haría sin convertir ni escribir nada.",
    ),
    overwrite: bool = typer.Option(
        False,
        "--overwrite",
        help="Vuelve a convertir aunque el archivo de destino ya exista.",
    ),
) -> None:
    """Convierte archivos de audio, limpia tags y normaliza el volumen."""
    settings = _load_settings()
    auto_bitrate = is_auto_preset(preset)
    try:
        if preset is None and kbps is None:
            bitrate = resolve_bitrate(None, settings.bitrate)
        else:
            bitrate = resolve_bitrate(preset, kbps)
        selected_format = resolve_format(output_format or settings.format)
        selected_lufs = settings.target_lufs if target_lufs is None else target_lufs
        validate_target_lufs(selected_lufs)
    except ValueError as exc:
        _fail(str(exc))

    clean_enabled = settings.clean_tags if clean is None else clean
    covers_enabled = settings.copy_covers if covers is None else covers
    normalize_enabled = settings.normalize if normalize is None else normalize

    cleanup_rules = _load_rules(rules)
    if output is not None:
        output_dir = output
    elif settings.output:
        output_dir = Path(settings.output).expanduser()
    else:
        output_dir = default_output_dir([source])

    info = check_ffmpeg()
    if not info.found:
        _fail(info.message)
    _print_tool(info)

    rsgain_path = None
    normalize_note = "omitida (--no-normalize)"
    normalize_failed = False
    r128_mode = selected_format.key == "opus"
    if normalize_enabled:
        if r128_mode:
            normalize_note = "pendiente (R128)"
        else:
            rsgain_info = check_rsgain(rsgain)
            if rsgain_info.path is None:
                _warn(rsgain_info.message)
                normalize_note = "omitida (rsgain no encontrado)"
            else:
                _print_tool(rsgain_info)
                rsgain_path = rsgain_info.path
                normalize_note = "pendiente"

    selected_library = (library_db or default_library_path()) if use_library else None
    options = ConversionOptions(
        input_path=source,
        output_dir=output_dir,
        bitrate=bitrate,
        output_format=selected_format,
        template=template or settings.template,
        rules=cleanup_rules,
        recursive=recursive,
        overwrite=overwrite,
        clean_tags=clean_enabled,
        copy_covers=covers_enabled,
        dry_run=dry_run,
        workers=jobs or settings.jobs or default_workers(),
        ffmpeg=info.path,
        auto_bitrate=auto_bitrate,
        detect_fake_lossless=check_lossless,
        library_path=selected_library,
    )

    started = time.monotonic()
    try:
        job_list = build_jobs(options)
    except ValueError as exc:
        _fail("No se pudo preparar la lista de conversiones.", str(exc))
    if not job_list:
        _fail(
            f"No se encontraron archivos de audio en {source}",
            "Extensiones soportadas: mp3, m4a, flac, wav, ogg, wma y aac.",
        )

    if selected_format.lossless:
        bitrate_label = ""
    elif auto_bitrate:
        bitrate_label = "auto · "
    else:
        bitrate_label = f"{bitrate} kbps · "
    console.print(
        f"[bold]opusmate[/bold] · {len(job_list)} archivo(s) · "
        f"{selected_format.label} · {bitrate_label}{options.workers} en paralelo"
    )
    if dry_run:
        console.print("[cyan]Modo simulación: no se escribirá nada.[/cyan]")

    with _make_progress() as progress:
        task = progress.add_task("[cyan]Procesando…", total=len(job_list))

        def advance(job: ConversionJob) -> None:
            progress.update(task, description=f"[cyan]{escape(job.source.name)}[/cyan]")
            progress.advance(task)

        run_jobs(job_list, options, on_progress=advance)

    if dry_run:
        _print_dry_run_table(job_list)
        if normalize_enabled:
            normalize_note = "simulada (dry-run)"
    elif normalize_enabled:
        converted = [job.destination for job in job_list if job.status is JobStatus.CONVERTED]
        if not converted:
            normalize_note = "sin archivos nuevos"
        elif r128_mode:
            console.print("[cyan]Normalizando volumen con R128 (Opus)…[/cyan]")
            r128_results = normalize_opus_files(
                converted,
                info.path,
                target_lufs=selected_lufs,
            )
            failures = [result for result in r128_results if not result.success]
            if failures:
                for failure in failures:
                    _warn(f"{failure.path}: {failure.error or 'R128 falló'}")
                normalize_note = "con errores"
                normalize_failed = True
            else:
                _ok(f"R128 aplicado a {len(converted)} archivo(s)")
                normalize_note = f"ok ({len(converted)} archivo(s), {selected_lufs:g} LUFS)"
        elif rsgain_path is not None:
            console.print("[cyan]Normalizando volumen con rsgain…[/cyan]")
            result = normalize_files(converted, rsgain_path, target_lufs=selected_lufs)
            if result.success:
                _ok(f"ReplayGain aplicado a {len(converted)} archivo(s)")
                normalize_note = f"ok ({len(converted)} archivo(s), {selected_lufs:g} LUFS)"
            else:
                _warn(result.error or "rsgain falló")
                normalize_note = "con errores"
                normalize_failed = True
        else:
            normalize_note = "omitida (rsgain no encontrado)"

    elapsed = time.monotonic() - started
    _print_summary(job_list, output_dir, elapsed, normalize_note)
    _print_job_errors(job_list)
    _print_warnings(job_list)

    _write_report(
        [
            {
                "source": job.source,
                "destination": job.destination,
                "status": job.status,
                "format": selected_format.key,
                "bitrate": job.bitrate,
                "cover": job.used_cover,
                "error": job.error,
            }
            for job in job_list
        ],
        report,
    )

    if any(job.status is JobStatus.FAILED for job in job_list) or normalize_failed:
        raise typer.Exit(1)


@app.command("compare")
def compare_command(
    original: Path = typer.Argument(
        ...,
        exists=True,
        readable=True,
        help="Archivo original o carpeta de originales.",
    ),
    converted: Path = typer.Argument(
        ...,
        exists=True,
        readable=True,
        help="Archivo convertido o carpeta de conversiones.",
    ),
    position: float | None = typer.Option(
        None,
        "--position",
        help="Segundo donde preparar el A/B. Por defecto: mitad de la pista.",
    ),
    ab_duration: float = typer.Option(
        10.0,
        "--ab-duration",
        min=0.1,
        help="Duración del fragmento A/B en segundos.",
    ),
    quality: bool | None = typer.Option(
        None,
        "--quality/--no-quality",
        help="Calcular diferencia espectral y de loudness con ffmpeg.",
    ),
    ab_dir: Path | None = typer.Option(
        None,
        "--ab-dir",
        help="Extraer los dos fragmentos A/B a esta carpeta (WAV).",
    ),
    report: Path | None = typer.Option(
        None,
        "--report",
        help="Guarda el resultado en un informe .json o .csv.",
    ),
) -> None:
    """Compara original y convertido: tamaño, bitrate, calidad y A/B."""
    info = check_ffmpeg()
    if original.is_dir() or converted.is_dir():
        if not (original.is_dir() and converted.is_dir()):
            _fail("Para comparar una biblioteca indica dos carpetas.")
        if not info.found and quality:
            _fail(info.message)
        result = compare_libraries(
            original,
            converted,
            analyze_quality=quality is True,
            ffmpeg=info.path or "ffmpeg",
        )
        table = Table(title="Ahorro de la biblioteca", box=box.ROUNDED, title_justify="left")
        table.add_column("Concepto", style="bold")
        table.add_column("Valor", justify="right")
        table.add_row("Archivos originales", str(result.original_count))
        table.add_row("Archivos convertidos", str(result.converted_count))
        table.add_row("Parejas comparadas", str(result.matched_count))
        table.add_row("Tamaño original", _format_size(result.original_total))
        table.add_row("Tamaño convertido", _format_size(result.converted_total))
        table.add_row("Ahorro", _format_size(result.saved_bytes))
        table.add_row("Reducción", f"{result.reduction_percent:.1f} %")
        if result.unmatched_original or result.unmatched_converted:
            table.add_row(
                "Sin pareja",
                f"{result.unmatched_original} original(es), "
                f"{result.unmatched_converted} convertido(s)",
            )
        console.print(table)
        rows = [_comparison_row(pair) for pair in result.pairs]
        _write_report(rows, report)
        return

    if not info.found and quality is not False:
        _fail(info.message)
    result = compare_files(
        original,
        converted,
        ffmpeg=info.path or "ffmpeg",
        analyze_quality=quality is not False,
        ab_duration=ab_duration,
        ab_start=position,
    )
    table = Table(title="Comparación", box=box.ROUNDED, title_justify="left")
    table.add_column("Concepto", style="bold")
    table.add_column("Original", justify="right")
    table.add_column("Convertido", justify="right")
    table.add_row("Tamaño", _format_size(result.original_size), _format_size(result.converted_size))
    table.add_row(
        "Bitrate", _format_kbps(result.original_bitrate), _format_kbps(result.converted_bitrate)
    )
    table.add_row(
        "Duración",
        _format_seconds(result.original_duration),
        _format_seconds(result.converted_duration),
    )
    table.add_row(
        "Loudness",
        _format_lufs(result.loudness_before),
        _format_lufs(result.loudness_after),
    )
    console.print(table)

    quality_table = Table(title="Calidad objetiva", box=box.SIMPLE, title_justify="left")
    quality_table.add_column("Métrica", style="bold")
    quality_table.add_column("Valor", justify="right")
    quality_table.add_row("Ahorro", _format_size(result.saved_bytes))
    quality_table.add_row("Reducción", f"{result.reduction_percent:.1f} %")
    if result.loudness_delta is not None:
        quality_table.add_row("Diferencia de loudness", f"{result.loudness_delta:+.1f} LU")
    if result.spectral_similarity is not None:
        quality_table.add_row("Similitud espectral", f"{result.spectral_similarity:.1f} %")
    if result.spectral_difference_db is not None:
        quality_table.add_row("Diferencia espectral", f"{result.spectral_difference_db:.1f} dB")
    if result.quality_score is not None:
        quality_table.add_row("Índice de calidad", f"{result.quality_score:.1f}/100")
    if result.error:
        quality_table.add_row("Aviso", escape(result.error))
    console.print(quality_table)

    if ab_dir is not None:
        if not info.found:
            _fail(info.message)
        preview = result.ab
        if preview is None or preview.duration <= 0:
            _fail("No se pudo preparar el fragmento A/B.")
        outputs = extract_ab_preview(preview, ab_dir, ffmpeg=info.path)
        _ok(f"A/B preparado en {preview.start:.1f}s: {outputs[0].name} / {outputs[1].name}")

    _write_report([_comparison_row(result)], report)


@app.command("split")
def split_command(
    cue: Path = typer.Argument(
        ...,
        exists=True,
        dir_okay=False,
        readable=True,
        help="Archivo .cue del álbum.",
    ),
    output: Path | None = typer.Option(
        None,
        "--output",
        "-o",
        help="Carpeta de salida. Por defecto: <cue>/<álbum>.",
    ),
    image: Path | None = typer.Option(
        None,
        "--image",
        exists=True,
        dir_okay=False,
        help="Imagen única (FLAC/WAV/APE) si el CUE no la encuentra.",
    ),
    template: str = typer.Option(
        DEFAULT_SPLIT_TEMPLATE,
        "--template",
        help="Plantilla de pista. Campos: " + ", ".join(SPLIT_FIELDS),
    ),
    preset: str | None = typer.Option(
        None,
        "--preset",
        "-p",
        help="Calidad de salida: " + ", ".join(PRESET_CHOICES) + ".",
    ),
    kbps: int | None = typer.Option(
        None,
        "--kbps",
        help="Bitrate manual en kbps (con 'personalizado').",
    ),
    cover: bool = typer.Option(
        True,
        "--cover/--no-cover",
        help="Incrustar carátula incrustada o cover.jpg de la carpeta.",
    ),
    overwrite: bool = typer.Option(
        False,
        "--overwrite",
        help="Volver a cortar pistas que ya existan.",
    ),
    report: Path | None = typer.Option(
        None,
        "--report",
        help="Guarda el resultado en un informe .json o .csv.",
    ),
    dry_run: bool = typer.Option(
        False,
        "--dry-run",
        help="Muestra las pistas y destinos sin cortar nada.",
    ),
) -> None:
    """Divide .cue + imagen única directamente en pistas Opus."""
    settings = _load_settings()
    try:
        bitrate = resolve_bitrate(preset, kbps)
    except ValueError as exc:
        _fail(str(exc))
    if is_auto_preset(preset):
        bitrate = settings.bitrate

    info = check_ffmpeg()
    if not info.found:
        _fail(info.message)
    _print_tool(info)

    try:
        sheet = load_cue(cue)
    except (OSError, ValueError) as exc:
        _fail("No se pudo leer el CUE.", str(exc))

    started = time.monotonic()
    try:
        results = split_cue(
            cue,
            output,
            template=template,
            bitrate=bitrate,
            ffmpeg=info.path,
            image_path=image,
            overwrite=overwrite,
            cover=cover,
            dry_run=dry_run,
        )
    except (OSError, ValueError) as exc:
        _fail("No se pudo dividir el álbum.", str(exc))

    table = Table(title="División del álbum", box=box.SIMPLE, title_justify="left")
    table.add_column("#", justify="right")
    table.add_column("Título", overflow="fold")
    table.add_column("Destino", overflow="fold")
    table.add_column("Estado")
    for result in results:
        table.add_row(
            f"{result.track.number:02d}",
            escape(result.track.title or "-"),
            escape(str(result.destination or result.error or "-")),
            escape(result.status),
        )
    console.print(table)
    _write_report(
        [
            {
                "track": result.track.number,
                "title": result.track.title,
                "destination": result.destination,
                "status": result.status,
                "error": result.error,
                "warnings": ", ".join(result.warnings or []),
            }
            for result in results
        ],
        report,
    )

    failed = [result for result in results if result.status == "fallida"]
    if failed:
        for result in failed:
            _warn(f"{result.destination}: {result.error or 'error desconocido'}")
        raise typer.Exit(1)
    action = "Se cortarían" if dry_run else "Cortadas"
    _ok(
        f"{action} {len(results)} pista(s) de {sheet.album or cue.stem} "
        f"a {bitrate} kbps en {_format_elapsed(time.monotonic() - started)}"
    )


def _format_size(size: int | float | None) -> str:
    value = float(size or 0)
    for unit in ("B", "KB", "MB", "GB", "TB"):
        if abs(value) < 1024 or unit == "TB":
            return f"{value:.0f} {unit}" if unit == "B" else f"{value:.1f} {unit}"
        value /= 1024
    return f"{value:.1f} TB"


def _format_kbps(value: int | None) -> str:
    return f"{round(value / 1000)} kbps" if value else "-"


def _format_lufs(value: float | None) -> str:
    return f"{value:.1f} LUFS" if value is not None else "-"


def _comparison_row(result: object) -> dict[str, object]:
    return {
        "original": getattr(result, "original", None),
        "converted": getattr(result, "converted", None),
        "original_size": getattr(result, "original_size", 0),
        "converted_size": getattr(result, "converted_size", 0),
        "saved_bytes": getattr(result, "saved_bytes", 0),
        "reduction_percent": getattr(result, "reduction_percent", 0.0),
        "original_bitrate": getattr(result, "original_bitrate", None),
        "converted_bitrate": getattr(result, "converted_bitrate", None),
        "loudness_before": getattr(result, "loudness_before", None),
        "loudness_after": getattr(result, "loudness_after", None),
        "loudness_delta": getattr(result, "loudness_delta", None),
        "spectral_similarity": getattr(result, "spectral_similarity", None),
        "spectral_difference_db": getattr(result, "spectral_difference_db", None),
        "quality_score": getattr(result, "quality_score", None),
        "error": getattr(result, "error", None),
    }


@app.command("clean")
def clean_command(
    source: Path = typer.Argument(
        ...,
        exists=True,
        readable=True,
        help="Archivo de audio o carpeta a limpiar.",
    ),
    rules: Path | None = typer.Option(
        None,
        "--rules",
        exists=True,
        dir_okay=False,
        readable=True,
        help="TOML con reglas de limpieza de tags.",
    ),
    recursive: bool = typer.Option(
        True,
        "--recursive/--no-recursive",
        help="Buscar también dentro de subcarpetas.",
    ),
    dry_run: bool = typer.Option(
        False,
        "--dry-run",
        help="Muestra los cambios sin guardarlos.",
    ),
    backup: bool = typer.Option(
        False,
        "--backup",
        help="Guardar una copia antes de modificar.",
    ),
    report: Path | None = typer.Option(
        None,
        "--report",
        help="Guarda el resultado en un informe .json o .csv.",
    ),
) -> None:
    """Limpia las marcas de spotdown y otras webs de los tags."""
    cleanup_rules = _load_rules(rules)
    files = iter_audio_files(source, recursive=recursive, extensions=SUPPORTED_EXTENSIONS)
    if not files:
        _fail(f"No se encontraron archivos de audio en {source}")
    if backup and not dry_run:
        _backup_files(files, "clean")

    results: list[tuple[Path, TagCleanResult]] = []
    with _make_progress() as progress:
        task = progress.add_task("[cyan]Limpiando tags…", total=len(files))
        for path in files:
            results.append((path, clean_tags(path, cleanup_rules, dry_run=dry_run)))
            progress.advance(task)

    changed = [(path, result) for path, result in results if result.changed]
    errors = [(path, result) for path, result in results if result.error]

    table = Table(title="Resumen", box=box.ROUNDED, title_justify="left")
    table.add_column("Concepto", style="bold")
    table.add_column("Valor", justify="right")
    table.add_row("Archivos revisados", str(len(results)))
    table.add_row(
        "Se limpiarían" if dry_run else "Limpiados",
        str(len(changed)),
    )
    table.add_row("Sin cambios", str(len(results) - len(changed) - len(errors)))
    table.add_row("Con errores", str(len(errors)))
    console.print(table)

    if changed:
        detail = Table(
            title="Tags modificados" if not dry_run else "Tags que se modificarían",
            box=box.SIMPLE,
            title_justify="left",
        )
        detail.add_column("Archivo", overflow="fold")
        detail.add_column("Eliminados", overflow="fold")
        detail.add_column("Actualizados", overflow="fold")
        for path, result in changed[:50]:
            detail.add_row(
                escape(str(path)),
                escape(", ".join(result.removed) or "-"),
                escape(", ".join(result.updated) or "-"),
            )
        console.print(detail)
        if len(changed) > 50:
            console.print(f"[dim]... y {len(changed) - 50} más[/dim]")

    if errors:
        error_table = Table(title="Errores", box=box.SIMPLE, title_justify="left")
        error_table.add_column("Archivo", overflow="fold")
        error_table.add_column("Motivo", style="red", overflow="fold")
        for path, result in errors:
            error_table.add_row(escape(str(path)), escape(result.error or "error desconocido"))
        console.print(error_table)

    _write_report(
        [
            {
                "path": path,
                "removed": ", ".join(result.removed),
                "updated": ", ".join(result.updated),
                "changed": result.changed,
                "error": result.error,
            }
            for path, result in results
        ],
        report,
    )

    if errors:
        raise typer.Exit(1)


@app.command("normalize")
def normalize_command(
    source: Path = typer.Argument(
        ...,
        exists=True,
        readable=True,
        help="Archivo de audio o carpeta a normalizar.",
    ),
    rsgain: Path | None = typer.Option(
        None,
        "--rsgain",
        help="Ruta a rsgain si no está en el PATH.",
    ),
    recursive: bool = typer.Option(
        True,
        "--recursive/--no-recursive",
        help="Buscar también dentro de subcarpetas.",
    ),
    target_lufs: float | None = typer.Option(
        None,
        "--target-lufs",
        help="Objetivo de volumen en LUFS (por defecto -18).",
    ),
    report: Path | None = typer.Option(
        None,
        "--report",
        help="Guarda el resultado en un informe .json o .csv.",
    ),
    dry_run: bool = typer.Option(
        False,
        "--dry-run",
        help="Muestra lo que haría sin ejecutar rsgain.",
    ),
) -> None:
    """Normaliza Opus con R128 y el resto de formatos con ReplayGain (rsgain)."""
    settings = _load_settings()
    selected_lufs = settings.target_lufs if target_lufs is None else target_lufs
    try:
        validate_target_lufs(selected_lufs)
    except ValueError as exc:
        _fail(str(exc))

    files = iter_audio_files(source, recursive=recursive, extensions=SUPPORTED_EXTENSIONS)
    if not files:
        _fail(f"No se encontraron archivos de audio en {source}")

    started = time.monotonic()
    opus_files = [path for path in files if path.suffix.lower() == ".opus"]
    other_files = [path for path in files if path.suffix.lower() != ".opus"]
    r128_results = []
    rsgain_result = None
    rsgain_info = None

    if opus_files:
        ffmpeg_info = check_ffmpeg()
        if not ffmpeg_info.found:
            _fail(ffmpeg_info.message)
        _print_tool(ffmpeg_info)
        console.print("[cyan]Midiendo y aplicando R128 en Opus…[/cyan]")
        r128_results = normalize_opus_files(
            opus_files,
            ffmpeg_info.path,
            target_lufs=selected_lufs,
            dry_run=dry_run,
        )

    if other_files:
        rsgain_info = check_rsgain(rsgain)
        if rsgain_info.path is None:
            _fail(rsgain_info.message)
        _print_tool(rsgain_info)
        # Si solo hay archivos no Opus y la entrada es una carpeta, se usa el
        # modo easy de rsgain; en una carpeta mixta se procesan solo los demás.
        targets = [source] if source.is_dir() and not opus_files else other_files
        rsgain_result = normalize_files(
            targets,
            rsgain_info.path,
            dry_run=dry_run,
            target_lufs=selected_lufs,
        )
        if not rsgain_result.success:
            _fail(rsgain_result.error or "rsgain falló")

    r128_failures = [result for result in r128_results if not result.success]
    table = Table(title="Resumen", box=box.ROUNDED, title_justify="left")
    table.add_column("Concepto", style="bold")
    table.add_column("Valor", justify="right")
    table.add_row("Archivos", str(len(files)))
    table.add_row("Opus con R128", str(len(opus_files)))
    table.add_row("ReplayGain (rsgain)", str(len(other_files)))
    table.add_row("Modo", "simulación" if dry_run else "normalizado")
    table.add_row("Objetivo", f"{selected_lufs:g} LUFS")
    if rsgain_info is not None and rsgain_info.path is not None:
        table.add_row("rsgain", escape(str(rsgain_info.path)))
    table.add_row("Tiempo", _format_elapsed(time.monotonic() - started))
    console.print(table)

    if dry_run and rsgain_result is not None:
        console.print("[dim]Comando(s) de rsgain que se ejecutarían:[/dim]")
        for command in rsgain_result.commands:
            console.print(" ".join(command), markup=False)

    rows: list[dict[str, object]] = [
        {
            "path": result.path,
            "mode": "r128",
            "target_lufs": selected_lufs,
            "measured_lufs": result.measured_lufs,
            "gain_db": result.gain_db,
            "r128_track_gain": result.tag_value,
            "opus_head_output_gain_q7_8": result.output_gain_q7_8,
            "dry_run": dry_run,
            "error": result.error,
        }
        for result in r128_results
    ]
    rows.extend(
        {
            "path": path,
            "mode": "replaygain",
            "target_lufs": selected_lufs,
            "measured_lufs": None,
            "gain_db": None,
            "r128_track_gain": None,
            "opus_head_output_gain_q7_8": None,
            "dry_run": dry_run,
            "error": None,
        }
        for path in other_files
    )
    _write_report(rows, report)

    if r128_failures:
        for failure in r128_failures:
            _warn(f"{failure.path}: {failure.error or 'R128 falló'}")
        raise typer.Exit(1)


@app.command("scan")
def scan_command(
    source: Path = typer.Argument(
        ...,
        exists=True,
        readable=True,
        help="Archivo de audio o carpeta a analizar.",
    ),
    recursive: bool = typer.Option(
        True,
        "--recursive/--no-recursive",
        help="Buscar también dentro de subcarpetas.",
    ),
    deep: bool = typer.Option(
        True,
        "--deep/--quick",
        help="--deep decodifica el audio para detectar corrupción; --quick solo comprueba.",
    ),
    report: Path | None = typer.Option(
        None,
        "--report",
        help="Guarda el resultado en un informe .json o .csv.",
    ),
) -> None:
    """Analiza los archivos y detecta audio corrupto."""
    info = check_ffmpeg()
    if not info.found:
        _fail(info.message)
    _print_tool(info)
    if not deep and find_ffprobe() is None:
        _fail(
            "El análisis rápido necesita ffprobe y no está en el PATH.",
            "Instala ffmpeg completo o usa --deep para decodificar con ffmpeg.",
        )

    files = iter_audio_files(source, recursive=recursive, extensions=SUPPORTED_EXTENSIONS)
    if not files:
        _fail(f"No se encontraron archivos de audio en {source}")

    entries: list[ScanEntry] = []
    with _make_progress() as progress:
        task = progress.add_task("[cyan]Analizando…", total=len(files))
        for path in files:
            entries.extend(scan_audio([path], info.path, deep=deep))
            progress.advance(task)

    root = source if source.is_dir() else source.parent
    table = Table(title="Análisis", box=box.SIMPLE, title_justify="left")
    table.add_column("Archivo", overflow="fold")
    table.add_column("Artista - Título", overflow="fold")
    table.add_column("Duración", justify="right")
    table.add_column("Estado")
    table.add_column("Detalle", style="red", overflow="fold")

    corrupt = 0
    for entry in entries:
        if entry.status != "ok":
            corrupt += 1
        metadata = entry.metadata
        label = " - ".join(part for part in (metadata.artist, metadata.title) if part) or "-"
        try:
            shown_path = entry.path.relative_to(root)
        except ValueError:
            shown_path = entry.path
        table.add_row(
            escape(str(shown_path)),
            escape(label),
            _format_seconds(entry.duration),
            "[green]ok[/green]" if entry.status == "ok" else "[red]corrupto[/red]",
            escape(entry.error or ""),
        )

    console.print(table)
    _write_report(
        [
            {
                "path": entry.path,
                "artist": entry.metadata.artist,
                "title": entry.metadata.title,
                "album": entry.metadata.album,
                "duration": entry.duration,
                "status": entry.status,
                "error": entry.error,
            }
            for entry in entries
        ],
        report,
    )
    if corrupt:
        _warn(f"{corrupt} archivo(s) con problemas de lectura")
        raise typer.Exit(1)
    _ok(f"{len(entries)} archivo(s) correctos")


@app.command("watermarks")
def watermarks_command(
    source: Path = typer.Argument(
        ...,
        exists=True,
        readable=True,
        help="Archivo de audio o carpeta a analizar.",
    ),
    rules: Path | None = typer.Option(
        None,
        "--rules",
        exists=True,
        dir_okay=False,
        readable=True,
        help="TOML con patrones, lista blanca y umbral de repetición.",
    ),
    min_repeats: int | None = typer.Option(
        None,
        "--min-repeats",
        min=2,
        help="Número de archivos con el mismo texto para marcarlo como sospechoso.",
    ),
    apply: bool = typer.Option(
        False,
        "--apply",
        help="Aplica la limpieza (pide confirmación).",
    ),
    yes: bool = typer.Option(
        False,
        "--yes",
        "-y",
        help="No pedir confirmación al aplicar.",
    ),
    filenames: bool = typer.Option(
        True,
        "--filenames/--no-filenames",
        help="Limpiar también los nombres de archivo.",
    ),
    backup: bool = typer.Option(
        False,
        "--backup",
        help="Guardar una copia antes de modificar.",
    ),
    recursive: bool = typer.Option(
        True,
        "--recursive/--no-recursive",
        help="Buscar también dentro de subcarpetas.",
    ),
    report: Path | None = typer.Option(
        None,
        "--report",
        help="Guarda el análisis en un informe .json o .csv.",
    ),
    dry_run: bool = typer.Option(
        False,
        "--dry-run",
        help="Muestra los cambios sin guardarlos.",
    ),
) -> None:
    """Detecta URLs, webs de descarga y textos repetidos sospechosos."""
    try:
        watermark_rules = load_watermark_rules(rules)
        if min_repeats is not None:
            watermark_rules = replace(watermark_rules, min_repeats=min_repeats)
    except (OSError, ValueError) as exc:
        _fail("No se pudieron cargar las reglas de marcas de agua.", str(exc))

    files = iter_audio_files(source, recursive=recursive, extensions=SUPPORTED_EXTENSIONS)
    if not files:
        _fail(f"No se encontraron archivos de audio en {source}")

    hits = detect_watermarks(files, rules=watermark_rules)
    _write_report(
        [
            {
                "path": hit.path,
                "field": hit.field,
                "text": hit.text,
                "reason": hit.reason,
                "pattern": hit.pattern,
            }
            for hit in hits
        ],
        report,
    )

    if not hits:
        _ok("No se encontraron marcas de agua sospechosas.")
        return

    table = Table(title="Marcas encontradas", box=box.SIMPLE, title_justify="left")
    table.add_column("Archivo", overflow="fold")
    table.add_column("Campo")
    table.add_column("Texto", overflow="fold")
    table.add_column("Motivo", overflow="fold")
    limit = 100
    for hit in hits[:limit]:
        table.add_row(
            escape(str(hit.path)),
            escape(hit.field),
            escape(hit.text),
            escape(hit.reason),
        )
    console.print(table)
    if len(hits) > limit:
        console.print(f"[dim]... y {len(hits) - limit} más[/dim]")

    if not apply:
        console.print("[dim]Análisis sin cambios. Usa --apply para limpiar lo encontrado.[/dim]")
        return

    affected = sorted({hit.path for hit in hits})
    if not _confirm_apply(
        f"¿Limpiar marcas en {len(affected)} archivo(s){' (simulación)' if dry_run else ''}?",
        yes,
    ):
        console.print("[yellow]Cancelado.[/yellow]")
        return

    if backup and not dry_run:
        _backup_files(affected, "watermarks")

    results = apply_watermarks(
        files,
        rules=watermark_rules,
        clean_filenames=filenames,
        dry_run=dry_run,
    )
    changed = [result for result in results if result.changed]
    renamed = [result for result in results if result.renamed_to]
    errors = [result for result in results if result.error]

    summary = Table(title="Resumen", box=box.ROUNDED, title_justify="left")
    summary.add_column("Concepto", style="bold")
    summary.add_column("Valor", justify="right")
    summary.add_row("Revisados", str(len(results)))
    summary.add_row("Se limpiarían" if dry_run else "Limpiados", str(len(changed)))
    summary.add_row("Renombrados", str(len(renamed)))
    summary.add_row("Con errores", str(len(errors)))
    console.print(summary)

    if changed:
        detail = Table(
            title="Archivos modificados" if not dry_run else "Archivos que se modificarían",
            box=box.SIMPLE,
            title_justify="left",
        )
        detail.add_column("Archivo", overflow="fold")
        detail.add_column("Campos", overflow="fold")
        detail.add_column("Nuevo nombre", overflow="fold")
        for result in changed[:50]:
            detail.add_row(
                escape(str(result.path)),
                escape(", ".join(result.fields) or "-"),
                escape(str(result.renamed_to.name) if result.renamed_to else "-"),
            )
        console.print(detail)

    if errors:
        error_table = Table(title="Errores", box=box.SIMPLE, title_justify="left")
        error_table.add_column("Archivo", overflow="fold")
        error_table.add_column("Motivo", style="red", overflow="fold")
        for result in errors:
            error_table.add_row(escape(str(result.path)), escape(result.error or ""))
        console.print(error_table)
        raise typer.Exit(1)


@app.command("dupes")
def dupes_command(
    source: Path = typer.Argument(
        ...,
        exists=True,
        readable=True,
        help="Archivo de audio o carpeta a revisar.",
    ),
    by: str = typer.Option(
        "tags",
        "--by",
        case_sensitive=False,
        help="Comparar por: tags, name, duration, hash o fingerprint.",
    ),
    duration_tolerance: float = typer.Option(
        2.0,
        "--duration-tolerance",
        help="Diferencia máxima de duración en segundos (--by duration).",
    ),
    destination: Path | None = typer.Option(
        None,
        "--dest",
        help="Carpeta donde mover los duplicados. Por defecto: <entrada>/duplicados.",
    ),
    apply: bool = typer.Option(
        False,
        "--apply",
        help="Mueve los duplicados (pide confirmación).",
    ),
    trash: bool = typer.Option(
        False,
        "--trash",
        help="Enviar a la papelera en vez de a una carpeta (requiere send2trash).",
    ),
    yes: bool = typer.Option(
        False,
        "--yes",
        "-y",
        help="No pedir confirmación al aplicar.",
    ),
    recursive: bool = typer.Option(
        True,
        "--recursive/--no-recursive",
        help="Buscar también dentro de subcarpetas.",
    ),
    report: Path | None = typer.Option(
        None,
        "--report",
        help="Guarda el análisis en un informe .json o .csv.",
    ),
    dry_run: bool = typer.Option(
        False,
        "--dry-run",
        help="Muestra lo que se movería sin tocar archivos.",
    ),
) -> None:
    """Agrupa duplicados y propone cuál conservar por calidad."""
    files = iter_audio_files(source, recursive=recursive, extensions=SUPPORTED_EXTENSIONS)
    if not files:
        _fail(f"No se encontraron archivos de audio en {source}")

    infos = [inspect_audio(path) for path in files]
    try:
        groups = group_duplicates(infos, by=by, duration_tolerance=duration_tolerance)
    except (ValueError, RuntimeError) as exc:
        _fail(str(exc))

    _write_report(
        [
            {
                "group": group.key,
                "path": item.path,
                "keeper": item is group.keeper,
                "artist": item.artist,
                "title": item.title,
                "album": item.album,
                "duration": item.duration,
                "bitrate": item.bitrate,
                "size": item.size,
                "lossless": item.lossless,
                "format": item.format,
            }
            for group in groups
            for item in group.files
        ],
        report,
    )

    if not groups:
        _ok("No se encontraron duplicados.")
        return

    table = Table(title=f"Duplicados ({by})", box=box.SIMPLE, title_justify="left")
    table.add_column("Grupo", overflow="fold")
    table.add_column("Archivo", overflow="fold")
    table.add_column("Calidad")
    table.add_column("Decisión")
    for group in groups[:50]:
        keeper = group.keeper
        for item in group.files:
            table.add_row(
                escape(group.key),
                escape(str(item.path)),
                escape(_format_quality_label(item)),
                "[green]conservar[/green]" if item is keeper else "[yellow]duplicado[/yellow]",
            )
    console.print(table)
    if len(groups) > 50:
        console.print(f"[dim]... y {len(groups) - 50} grupos más[/dim]")

    duplicate_count = sum(len(group.duplicates) for group in groups)
    console.print(
        f"[bold]{len(groups)} grupo(s)[/bold] · {duplicate_count} archivo(s) duplicado(s)"
    )

    if not apply:
        console.print("[dim]Análisis sin cambios. Usa --apply para mover los duplicados.[/dim]")
        return

    if not _confirm_apply(
        f"¿Mover {duplicate_count} duplicado(s)"
        f"{' a la papelera' if trash else ''}{' (simulación)' if dry_run else ''}?",
        yes,
    ):
        console.print("[yellow]Cancelado.[/yellow]")
        return

    target = destination or (source if source.is_dir() else source.parent) / "duplicados"
    results = move_duplicates(groups, target, dry_run=dry_run, trash=trash)
    moved = [result for result in results if result.error is None]
    errors = [result for result in results if result.error is not None]
    _ok(
        f"{'Se moverían' if dry_run else 'Movidos'} {len(moved)} archivo(s)"
        + ("" if trash else f" a {target}")
    )
    if errors:
        error_table = Table(title="Errores", box=box.SIMPLE, title_justify="left")
        error_table.add_column("Archivo", overflow="fold")
        error_table.add_column("Motivo", style="red", overflow="fold")
        for result in errors:
            error_table.add_row(escape(str(result.path)), escape(result.error or ""))
        console.print(error_table)
        raise typer.Exit(1)


@app.command("organize")
def organize_command(
    source: Path = typer.Argument(
        ...,
        exists=True,
        readable=True,
        help="Archivo de audio o carpeta a organizar.",
    ),
    output: Path = typer.Option(
        ...,
        "--output",
        "-o",
        help="Carpeta raíz donde crear Artista/Álbum.",
    ),
    template: str = typer.Option(
        DEFAULT_ORGANIZE_TEMPLATE,
        "--template",
        help="Plantilla con / para carpetas. Campos: " + ", ".join(ORGANIZE_FIELDS),
    ),
    move: bool = typer.Option(
        False,
        "--move",
        help="Mover en vez de copiar.",
    ),
    recursive: bool = typer.Option(
        True,
        "--recursive/--no-recursive",
        help="Buscar también dentro de subcarpetas.",
    ),
    report: Path | None = typer.Option(
        None,
        "--report",
        help="Guarda el resultado en un informe .json o .csv.",
    ),
    dry_run: bool = typer.Option(
        False,
        "--dry-run",
        help="Muestra los destinos sin copiar ni mover.",
    ),
) -> None:
    """Copia o mueve archivos a una estructura Artista/Álbum."""
    files = iter_audio_files(source, recursive=recursive, extensions=SUPPORTED_EXTENSIONS)
    if not files:
        _fail(f"No se encontraron archivos de audio en {source}")

    results = organize_files(files, output, template=template, move=move, dry_run=dry_run)
    errors = [result for result in results if result.error]
    _write_report(
        [
            {
                "source": result.source,
                "destination": result.destination,
                "moved": result.moved,
                "error": result.error,
            }
            for result in results
        ],
        report,
    )

    table = Table(title="Organización", box=box.SIMPLE, title_justify="left")
    table.add_column("Origen", overflow="fold")
    table.add_column("Destino", overflow="fold")
    for result in results[:50]:
        table.add_row(
            escape(str(result.source)),
            escape(str(result.destination or result.error or "-")),
        )
    console.print(table)
    _ok(
        f"{'Se moverían' if dry_run and move else 'Se copiarían' if dry_run else 'Movidos' if move else 'Copiados'} "
        f"{len(results) - len(errors)} archivo(s)"
    )
    if errors:
        raise typer.Exit(1)


@app.command("playlist")
def playlist_command(
    source: Path = typer.Argument(
        ...,
        exists=True,
        readable=True,
        help="Archivo de audio o carpeta para la lista.",
    ),
    output: Path | None = typer.Option(
        None,
        "--output",
        "-o",
        help="Archivo .m3u de salida. Por defecto: <entrada>/playlist.m3u.",
    ),
    extended: bool = typer.Option(
        False,
        "--extended",
        help="Incluir #EXTINF con artista, título y duración.",
    ),
    recursive: bool = typer.Option(
        True,
        "--recursive/--no-recursive",
        help="Buscar también dentro de subcarpetas.",
    ),
    dry_run: bool = typer.Option(
        False,
        "--dry-run",
        help="Muestra la lista sin escribir el archivo.",
    ),
) -> None:
    """Genera una lista de reproducción M3U."""
    files = iter_audio_files(source, recursive=recursive, extensions=SUPPORTED_EXTENSIONS)
    if not files:
        _fail(f"No se encontraron archivos de audio en {source}")
    base = source if source.is_dir() else source.parent
    destination = output or base / "playlist.m3u"
    if dry_run:
        preview = build_m3u(files, base_dir=base, extended=extended)
        console.print("[cyan]Contenido que se escribiría:[/cyan]")
        console.print(preview, markup=False)
        return
    try:
        written = write_m3u(files, destination, base_dir=base, extended=extended)
    except OSError as exc:
        _fail("No se pudo escribir la lista.", str(exc))
    _ok(f"{len(files)} archivo(s) en {written}")


@app.command("backups")
def backups_command() -> None:
    """Lista las copias de seguridad disponibles."""
    directories = list_backups()
    if not directories:
        _ok("No hay copias de seguridad.")
        return
    table = Table(title="Copias de seguridad", box=box.SIMPLE, title_justify="left")
    table.add_column("Copia")
    for directory in directories:
        table.add_row(escape(str(directory)))
    console.print(table)


@app.command("restore")
def restore_command(
    backup: Path = typer.Argument(
        ...,
        exists=True,
        readable=True,
        help="Carpeta de copia o manifest.json.",
    ),
    yes: bool = typer.Option(False, "--yes", "-y", help="No pedir confirmación."),
    dry_run: bool = typer.Option(
        False,
        "--dry-run",
        help="Muestra qué se restauraría sin escribir.",
    ),
) -> None:
    """Restaura archivos desde una copia de seguridad."""
    try:
        restored = restore_backup(backup, dry_run=True)
    except (OSError, ValueError) as exc:
        _fail("No se pudo leer la copia de seguridad.", str(exc))
    if not restored:
        _fail("La copia no contiene archivos.")
    if not _confirm_apply(
        f"¿Restaurar {len(restored)} archivo(s){' (simulación)' if dry_run else ''}?",
        yes,
    ):
        console.print("[yellow]Cancelado.[/yellow]")
        return
    if not dry_run:
        restored = restore_backup(backup)
    _ok(f"{'Se restaurarían' if dry_run else 'Restaurados'} {len(restored)} archivo(s)")


covers_app = typer.Typer(
    help="Extrae, incrusta, elimina, redimensiona o busca carátulas.",
    no_args_is_help=True,
)
meta_app = typer.Typer(
    help="Edita, normaliza y audita metadatos en lote.",
    no_args_is_help=True,
)
config_app = typer.Typer(
    help="Consulta y cambia la configuración persistente.",
    no_args_is_help=True,
)
library_app = typer.Typer(
    help="Escanea y consulta la biblioteca SQLite.",
    no_args_is_help=True,
)


@covers_app.command("extract")
def covers_extract_command(
    source: Path = typer.Argument(..., exists=True, readable=True),
    output: Path | None = typer.Option(
        None,
        "--output",
        "-o",
        help="Carpeta de salida. Por defecto: <entrada>/covers.",
    ),
    recursive: bool = typer.Option(True, "--recursive/--no-recursive"),
    max_px: int | None = typer.Option(
        None,
        "--max-px",
        min=32,
        help="Redimensionar la imagen extraída a este tamaño máximo.",
    ),
    quality: int = typer.Option(85, "--quality", min=1, max=100),
    report: Path | None = typer.Option(None, "--report", help="Informe .json o .csv."),
    dry_run: bool = typer.Option(False, "--dry-run"),
) -> None:
    """Extrae las carátulas incrustadas a archivos de imagen."""
    files = iter_audio_files(source, recursive=recursive, extensions=SUPPORTED_EXTENSIONS)
    if not files:
        _fail(f"No se encontraron archivos de audio en {source}")
    root = source if source.is_dir() else source.parent
    destination = output or root / "covers"

    rows: list[dict[str, object]] = []
    extracted = 0
    missing = 0
    for path in files:
        cover = extract_cover(path)
        if cover is None:
            missing += 1
            rows.append({"path": path, "cover": None, "status": "sin carátula"})
            continue
        data, mime = cover
        if max_px is not None:
            try:
                data, mime = resize_cover(data, max_px=max_px, quality=quality)
            except RuntimeError as exc:
                _fail(str(exc))
        extension = ".png" if mime == "image/png" else ".jpg"
        target = destination / f"{path.stem}{extension}"
        if not dry_run:
            destination.mkdir(parents=True, exist_ok=True)
            target.write_bytes(data)
        extracted += 1
        rows.append({"path": path, "cover": target, "status": "extraída"})

    table = Table(title="Carátulas", box=box.ROUNDED, title_justify="left")
    table.add_column("Concepto", style="bold")
    table.add_column("Valor", justify="right")
    table.add_row("Archivos", str(len(files)))
    table.add_row("Extraídas", str(extracted))
    table.add_row("Sin carátula", str(missing))
    table.add_row("Carpeta", escape(str(destination)))
    console.print(table)
    _write_report(rows, report)


@covers_app.command("missing")
def covers_missing_command(
    source: Path = typer.Argument(..., exists=True, readable=True),
    recursive: bool = typer.Option(True, "--recursive/--no-recursive"),
    report: Path | None = typer.Option(None, "--report"),
) -> None:
    """Lista los archivos que no tienen carátula incrustada."""
    files = iter_audio_files(source, recursive=recursive, extensions=SUPPORTED_EXTENSIONS)
    if not files:
        _fail(f"No se encontraron archivos de audio en {source}")
    missing = find_missing_covers(files)
    missing_set = set(missing)
    _write_report(
        [
            {
                "path": path,
                "has_cover": path not in missing_set,
                "status": "sin carátula" if path in missing_set else "con carátula",
            }
            for path in files
        ],
        report,
    )
    if not missing:
        _ok("Todos los archivos tienen carátula.")
        return
    table = Table(title="Sin carátula", box=box.SIMPLE, title_justify="left")
    table.add_column("Archivo", overflow="fold")
    for path in missing[:100]:
        table.add_row(escape(str(path)))
    console.print(table)
    _warn(f"{len(missing)} de {len(files)} archivo(s) sin carátula")


@covers_app.command("embed")
def covers_embed_command(
    source: Path = typer.Argument(..., exists=True, readable=True),
    image: Path = typer.Option(
        ...,
        "--image",
        "-i",
        exists=True,
        dir_okay=False,
        readable=True,
        help="Imagen a incrustar (se aplica a todos los archivos).",
    ),
    recursive: bool = typer.Option(True, "--recursive/--no-recursive"),
    max_px: int | None = typer.Option(
        None, "--max-px", min=32, help="Redimensionar a este tamaño máximo."
    ),
    quality: int = typer.Option(85, "--quality", min=1, max=100),
    replace: bool = typer.Option(False, "--replace", help="Sustituir la carátula existente."),
    backup: bool = typer.Option(False, "--backup"),
    report: Path | None = typer.Option(None, "--report"),
    dry_run: bool = typer.Option(False, "--dry-run"),
) -> None:
    """Incrusta una imagen en uno o varios archivos."""
    files = iter_audio_files(source, recursive=recursive, extensions=SUPPORTED_EXTENSIONS)
    if not files:
        _fail(f"No se encontraron archivos de audio en {source}")
    if backup and not dry_run:
        _backup_files(files, "covers-embed")

    rows: list[dict[str, object]] = []
    embedded = 0
    for path in files:
        success = embed_cover_file(
            path,
            image,
            max_px=max_px,
            quality=quality,
            replace=replace,
            dry_run=dry_run,
        )
        embedded += int(success)
        rows.append(
            {
                "path": path,
                "status": "incrustada" if success else "omitida",
            }
        )
    _ok(f"{'Se incrustarían' if dry_run else 'Incrustadas'} {embedded} de {len(files)}")
    _write_report(rows, report)


@covers_app.command("remove")
def covers_remove_command(
    source: Path = typer.Argument(..., exists=True, readable=True),
    recursive: bool = typer.Option(True, "--recursive/--no-recursive"),
    backup: bool = typer.Option(False, "--backup"),
    report: Path | None = typer.Option(None, "--report"),
    dry_run: bool = typer.Option(False, "--dry-run"),
) -> None:
    """Elimina las carátulas incrustadas."""
    files = iter_audio_files(source, recursive=recursive, extensions=SUPPORTED_EXTENSIONS)
    if not files:
        _fail(f"No se encontraron archivos de audio en {source}")
    with_cover = [path for path in files if has_cover(path)]
    if backup and not dry_run:
        _backup_files(with_cover, "covers-remove")

    removed = [path for path in with_cover if remove_cover(path, dry_run=dry_run)]
    _write_report(
        [
            {
                "path": path,
                "status": "eliminada" if path in removed else "sin carátula",
            }
            for path in files
        ],
        report,
    )
    _ok(f"{'Se eliminarían' if dry_run else 'Eliminadas'} {len(removed)} carátula(s)")


@covers_app.command("resize")
def covers_resize_command(
    source: Path = typer.Argument(..., exists=True, readable=True),
    max_px: int = typer.Option(600, "--max-px", min=32),
    quality: int = typer.Option(85, "--quality", min=1, max=100),
    recursive: bool = typer.Option(True, "--recursive/--no-recursive"),
    backup: bool = typer.Option(False, "--backup"),
    report: Path | None = typer.Option(None, "--report"),
    dry_run: bool = typer.Option(False, "--dry-run"),
) -> None:
    """Redimensiona y recomprime las carátulas incrustadas (JPEG)."""
    files = iter_audio_files(source, recursive=recursive, extensions=SUPPORTED_EXTENSIONS)
    if not files:
        _fail(f"No se encontraron archivos de audio en {source}")
    with_cover = [path for path in files if has_cover(path)]
    if backup and not dry_run:
        _backup_files(with_cover, "covers-resize")

    rows: list[dict[str, object]] = []
    resized = 0
    errors: list[tuple[Path, str]] = []
    for path in with_cover:
        cover = extract_cover(path)
        if cover is None:
            continue
        try:
            data, mime = resize_cover(cover[0], max_px=max_px, quality=quality)
        except RuntimeError as exc:
            _fail(str(exc))
        if not dry_run:
            remove_cover(path)
            if not embed_cover(path, data, mime):
                errors.append((path, "no se pudo volver a incrustar"))
                continue
        resized += 1
        rows.append({"path": path, "status": "redimensionada"})
    _write_report(rows, report)
    _ok(f"{'Se redimensionarían' if dry_run else 'Redimensionadas'} {resized} carátula(s)")
    for path, error in errors:
        _warn(f"{path}: {error}")
    if errors:
        raise typer.Exit(1)


@covers_app.command("fetch")
def covers_fetch_command(
    source: Path = typer.Argument(..., exists=True, readable=True),
    only_missing: bool = typer.Option(
        True,
        "--only-missing/--all",
        help="Buscar solo en archivos sin carátula.",
    ),
    max_px: int | None = typer.Option(
        600, "--max-px", min=32, help="Tamaño máximo de la imagen descargada."
    ),
    quality: int = typer.Option(85, "--quality", min=1, max=100),
    recursive: bool = typer.Option(True, "--recursive/--no-recursive"),
    backup: bool = typer.Option(False, "--backup"),
    report: Path | None = typer.Option(None, "--report"),
    dry_run: bool = typer.Option(False, "--dry-run"),
) -> None:
    """Busca carátulas en MusicBrainz + Cover Art Archive (sin API key)."""
    files = iter_audio_files(source, recursive=recursive, extensions=SUPPORTED_EXTENSIONS)
    if not files:
        _fail(f"No se encontraron archivos de audio en {source}")
    candidates = find_missing_covers(files) if only_missing else files
    if not candidates:
        _ok("Todos los archivos tienen carátula.")
        return
    if dry_run:
        _ok(f"Se buscaría carátula para {len(candidates)} archivo(s)")
        return
    if backup:
        _backup_files(candidates, "covers-fetch")

    rows: list[dict[str, object]] = []
    found = 0
    errors: list[tuple[Path, str]] = []
    with _make_progress() as progress:
        task = progress.add_task("[cyan]Buscando carátulas…", total=len(candidates))
        for path in candidates:
            try:
                success = fetch_cover(path, max_px=max_px, quality=quality)
            except (CoverLookupError, OSError) as exc:
                errors.append((path, str(exc)))
                rows.append({"path": path, "status": f"error: {exc}"})
            else:
                found += int(success)
                rows.append(
                    {
                        "path": path,
                        "status": "encontrada" if success else "sin resultados",
                    }
                )
            progress.advance(task)
    _write_report(rows, report)
    _ok(f"Carátulas encontradas: {found} de {len(candidates)}")
    for path, error in errors:
        _warn(f"{path}: {error}")
    if errors:
        raise typer.Exit(1)


@meta_app.command("edit")
def meta_edit_command(
    source: Path = typer.Argument(..., exists=True, readable=True),
    artist: str | None = typer.Option(None, "--artist"),
    album: str | None = typer.Option(None, "--album"),
    albumartist: str | None = typer.Option(None, "--albumartist"),
    title: str | None = typer.Option(None, "--title"),
    genre: str | None = typer.Option(None, "--genre"),
    year: str | None = typer.Option(None, "--year"),
    track: str | None = typer.Option(None, "--track"),
    comment: str | None = typer.Option(None, "--comment"),
    clear: list[str] | None = typer.Option(
        None, "--clear", help="Campo a eliminar (se puede repetir)."
    ),
    recursive: bool = typer.Option(True, "--recursive/--no-recursive"),
    backup: bool = typer.Option(False, "--backup"),
    report: Path | None = typer.Option(None, "--report"),
    dry_run: bool = typer.Option(False, "--dry-run"),
) -> None:
    """Cambia los mismos campos en lote."""
    updates: dict[str, str | None] = dict(
        _assign_fields(
            artist=artist,
            album=album,
            albumartist=albumartist,
            title=title,
            genre=genre,
            year=year,
            track=track,
            comment=comment,
        )
    )
    for name in clear or []:
        updates[name.strip().lower()] = None
    if not updates:
        _fail("Indica al menos un campo para editar o usa --clear.")

    files = iter_audio_files(source, recursive=recursive, extensions=SUPPORTED_EXTENSIONS)
    if not files:
        _fail(f"No se encontraron archivos de audio en {source}")
    if backup and not dry_run:
        _backup_files(files, "meta-edit")

    results = batch_update(files, updates, dry_run=dry_run)
    changed = [(path, result) for path, result in results if result.changed]
    errors = [(path, result) for path, result in results if result.error]
    _write_report(
        [
            {
                "path": path,
                "updated": ", ".join(result.updated),
                "removed": ", ".join(result.removed),
                "error": result.error,
            }
            for path, result in results
        ],
        report,
    )
    _ok(
        f"{'Se modificarían' if dry_run else 'Modificados'} "
        f"{len(changed)} de {len(files)} archivo(s)"
    )
    if errors:
        for path, result in errors:
            _warn(f"{path}: {result.error}")
        raise typer.Exit(1)


@meta_app.command("autofill")
def meta_autofill_command(
    source: Path = typer.Argument(..., exists=True, readable=True),
    pattern: str = typer.Option(
        "{artist} - {title}",
        "--pattern",
        help="Patrón del nombre de archivo para extraer los tags.",
    ),
    overwrite: bool = typer.Option(False, "--overwrite", help="Sobrescribir tags que ya existan."),
    recursive: bool = typer.Option(True, "--recursive/--no-recursive"),
    backup: bool = typer.Option(False, "--backup"),
    report: Path | None = typer.Option(None, "--report"),
    dry_run: bool = typer.Option(False, "--dry-run"),
) -> None:
    """Rellena los tags que falten a partir del nombre de archivo."""
    files = iter_audio_files(source, recursive=recursive, extensions=SUPPORTED_EXTENSIONS)
    if not files:
        _fail(f"No se encontraron archivos de audio en {source}")
    if backup and not dry_run:
        _backup_files(files, "meta-autofill")
    try:
        results = tags_from_filename(files, pattern=pattern, overwrite=overwrite, dry_run=dry_run)
    except ValueError as exc:
        _fail(str(exc))

    _write_report(
        [
            {
                "path": result.path,
                "parsed": ", ".join(f"{k}={v}" for k, v in result.parsed.items()),
                "updated": ", ".join(result.updated),
                "error": result.error,
            }
            for result in results
        ],
        report,
    )
    updated = [result for result in results if result.updated]
    errors = [result for result in results if result.error]
    table = Table(title="Autorrelleno", box=box.SIMPLE, title_justify="left")
    table.add_column("Archivo", overflow="fold")
    table.add_column("Tags detectados", overflow="fold")
    table.add_column("Actualizados", overflow="fold")
    for result in results[:50]:
        table.add_row(
            escape(str(result.path)),
            escape(", ".join(f"{k}={v}" for k, v in result.parsed.items()) or "-"),
            escape(", ".join(result.updated) or "-"),
        )
    console.print(table)
    _ok(f"Actualizados {len(updated)} archivo(s)")
    if errors:
        raise typer.Exit(1)


@meta_app.command("rename")
def meta_rename_command(
    source: Path = typer.Argument(..., exists=True, readable=True),
    template: str = typer.Option(
        DEFAULT_TEMPLATE,
        "--template",
        help="Plantilla de nombre. Campos: " + ", ".join(TEMPLATE_FIELDS),
    ),
    recursive: bool = typer.Option(True, "--recursive/--no-recursive"),
    report: Path | None = typer.Option(None, "--report"),
    dry_run: bool = typer.Option(False, "--dry-run"),
) -> None:
    """Renombra archivos usando sus tags."""
    files = iter_audio_files(source, recursive=recursive, extensions=SUPPORTED_EXTENSIONS)
    if not files:
        _fail(f"No se encontraron archivos de audio en {source}")
    results = tags_to_filename(files, template=template, dry_run=dry_run)
    _write_report(
        [
            {
                "source": result.source,
                "destination": result.destination,
                "changed": result.changed,
                "error": result.error,
            }
            for result in results
        ],
        report,
    )
    renamed = [result for result in results if result.changed]
    errors = [result for result in results if result.error]
    table = Table(title="Renombrado", box=box.SIMPLE, title_justify="left")
    table.add_column("Origen", overflow="fold")
    table.add_column("Destino", overflow="fold")
    for result in results[:50]:
        table.add_row(escape(str(result.source)), escape(str(result.destination)))
    console.print(table)
    _ok(f"{'Se renombrarían' if dry_run else 'Renombrados'} {len(renamed)} archivo(s)")
    if errors:
        for result in errors:
            _warn(f"{result.source}: {result.error}")
        raise typer.Exit(1)


@meta_app.command("normalize")
def meta_normalize_command(
    source: Path = typer.Argument(..., exists=True, readable=True),
    rules: Path | None = typer.Option(None, "--rules", exists=True, dir_okay=False, readable=True),
    fields: str | None = typer.Option(
        None,
        "--fields",
        help="Campos separados por comas (por defecto artist,title,album).",
    ),
    recursive: bool = typer.Option(True, "--recursive/--no-recursive"),
    backup: bool = typer.Option(False, "--backup"),
    report: Path | None = typer.Option(None, "--report"),
    dry_run: bool = typer.Option(False, "--dry-run"),
) -> None:
    """Normaliza mayúsculas, espacios y ruido como (Official Video)."""
    try:
        text_rules = load_text_rules(rules)
    except (OSError, ValueError) as exc:
        _fail("No se pudieron cargar las reglas de texto.", str(exc))

    files = iter_audio_files(source, recursive=recursive, extensions=SUPPORTED_EXTENSIONS)
    if not files:
        _fail(f"No se encontraron archivos de audio en {source}")
    selected = _split_fields(fields, ("artist", "title", "album"))
    if backup and not dry_run:
        _backup_files(files, "meta-normalize")
    changes = normalize_tags(files, rules=text_rules, fields=selected, dry_run=dry_run)
    _write_report(
        [
            {
                "path": change.path,
                "field": change.field,
                "before": change.before,
                "after": change.after,
                "error": change.error,
            }
            for change in changes
        ],
        report,
    )

    table = Table(title="Normalización", box=box.SIMPLE, title_justify="left")
    table.add_column("Archivo", overflow="fold")
    table.add_column("Campo")
    table.add_column("Antes", overflow="fold")
    table.add_column("Después", overflow="fold")
    for change in changes[:100]:
        table.add_row(
            escape(str(change.path)),
            escape(change.field),
            escape(change.before),
            escape(change.after),
        )
    console.print(table)
    _ok(f"{'Se normalizarían' if dry_run else 'Normalizados'} {len(changes)} campo(s)")


@meta_app.command("incomplete")
def meta_incomplete_command(
    source: Path = typer.Argument(..., exists=True, readable=True),
    require: str | None = typer.Option(
        None,
        "--require",
        help="Campos obligatorios separados por comas (artist,title,album).",
    ),
    recursive: bool = typer.Option(True, "--recursive/--no-recursive"),
    report: Path | None = typer.Option(None, "--report"),
) -> None:
    """Lista archivos con tags vacíos o incompletos."""
    files = iter_audio_files(source, recursive=recursive, extensions=SUPPORTED_EXTENSIONS)
    if not files:
        _fail(f"No se encontraron archivos de audio en {source}")
    required = _split_fields(require, ("artist", "title", "album"))
    entries = find_incomplete(files, required=required)
    _write_report(
        [
            {
                "path": entry.path,
                "missing": ", ".join(entry.missing),
                "artist": (entry.tags.get("artist") or [""])[0],
                "title": (entry.tags.get("title") or [""])[0],
                "album": (entry.tags.get("album") or [""])[0],
            }
            for entry in entries
        ],
        report,
    )
    if not entries:
        _ok("Todos los archivos tienen los tags obligatorios.")
        return
    table = Table(title="Tags incompletos", box=box.SIMPLE, title_justify="left")
    table.add_column("Archivo", overflow="fold")
    table.add_column("Faltan", overflow="fold")
    for entry in entries[:100]:
        table.add_row(escape(str(entry.path)), escape(", ".join(entry.missing)))
    console.print(table)
    _warn(f"{len(entries)} archivo(s) incompleto(s)")
    raise typer.Exit(1)


@meta_app.command("prune")
def meta_prune_command(
    source: Path = typer.Argument(..., exists=True, readable=True),
    remove: str | None = typer.Option(
        None,
        "--remove",
        help="Campos a eliminar separados por comas. Por defecto: comentarios y encoder.",
    ),
    recursive: bool = typer.Option(True, "--recursive/--no-recursive"),
    backup: bool = typer.Option(False, "--backup"),
    report: Path | None = typer.Option(None, "--report"),
    dry_run: bool = typer.Option(False, "--dry-run"),
) -> None:
    """Elimina tags innecesarios (comentarios, encoder, URLs...)."""
    files = iter_audio_files(source, recursive=recursive, extensions=SUPPORTED_EXTENSIONS)
    if not files:
        _fail(f"No se encontraron archivos de audio en {source}")
    unwanted = _split_fields(remove, DEFAULT_UNWANTED) if remove else list(DEFAULT_UNWANTED)
    if backup and not dry_run:
        _backup_files(files, "meta-prune")
    results = prune_tags(files, remove=unwanted, dry_run=dry_run)
    _write_report(
        [
            {
                "path": path,
                "removed": ", ".join(result.removed),
                "error": result.error,
            }
            for path, result in results
        ],
        report,
    )
    changed = [(path, result) for path, result in results if result.changed]
    errors = [(path, result) for path, result in results if result.error]
    _ok(f"{'Se limpiarían' if dry_run else 'Limpiados'} {len(changed)} de {len(files)} archivo(s)")
    if errors:
        for path, result in errors:
            _warn(f"{path}: {result.error}")
        raise typer.Exit(1)


@config_app.command("show")
def config_show_command() -> None:
    """Muestra la configuración actual y su archivo."""
    settings = _load_settings()
    table = Table(title="Configuración", box=box.ROUNDED, title_justify="left")
    table.add_column("Clave", style="bold")
    table.add_column("Valor", justify="right")
    for key, value in settings.to_dict().items():
        table.add_row(key, "-" if value is None else str(value))
    table.add_row("archivo", escape(str(config_path())))
    console.print(table)


@config_app.command("path")
def config_path_command() -> None:
    """Muestra la ruta del archivo de configuración."""
    console.print(str(config_path()), markup=False)


@config_app.command("set")
def config_set_command(
    key: str = typer.Argument(..., help="Clave a cambiar."),
    value: str = typer.Argument(..., help="Nuevo valor."),
) -> None:
    """Cambia un ajuste y lo guarda."""
    settings = _load_settings()
    try:
        updated = set_config_value(settings, key, value)
    except ValueError as exc:
        _fail(str(exc))
    target = save_config(updated)
    _ok(f"{key} = {value} en {target}")


@config_app.command("reset")
def config_reset_command(
    yes: bool = typer.Option(False, "--yes", "-y", help="No pedir confirmación."),
) -> None:
    """Restaura la configuración por defecto."""
    if not _confirm_apply("¿Restaurar la configuración por defecto?", yes):
        console.print("[yellow]Cancelado.[/yellow]")
        return
    target = save_config(Config())
    _ok(f"Configuración restaurada en {target}")


@library_app.command("scan")
def library_scan_command(
    source: Path = typer.Argument(
        ...,
        exists=True,
        readable=True,
        help="Archivo de audio o carpeta a escanear.",
    ),
    db: Path | None = typer.Option(
        None,
        "--db",
        help="Ruta de la base SQLite. Por defecto: la biblioteca del usuario.",
    ),
    recursive: bool = typer.Option(True, "--recursive/--no-recursive"),
    compute_hash: bool = typer.Option(
        True,
        "--hash/--no-hash",
        help="Calcular SHA-256 de los archivos nuevos o modificados.",
    ),
    report: Path | None = typer.Option(None, "--report"),
) -> None:
    """Escanea solo archivos nuevos o modificados."""
    started = time.monotonic()
    try:
        result = scan_library(
            source,
            db,
            recursive=recursive,
            compute_hash=compute_hash,
        )
    except (OSError, ValueError) as exc:
        _fail("No se pudo escanear la biblioteca.", str(exc))

    table = Table(title="Biblioteca", box=box.ROUNDED, title_justify="left")
    table.add_column("Concepto", style="bold")
    table.add_column("Valor", justify="right")
    table.add_row("Base de datos", escape(str(result.db_path)))
    table.add_row("Archivos", str(result.total))
    table.add_row("Nuevos", str(result.added))
    table.add_row("Modificados", str(result.updated))
    table.add_row("Sin cambios", str(result.unchanged))
    table.add_row("Tiempo", _format_elapsed(time.monotonic() - started))
    console.print(table)
    _write_report(
        [
            {
                "db": result.db_path,
                "root": result.root,
                "total": result.total,
                "added": result.added,
                "updated": result.updated,
                "unchanged": result.unchanged,
            }
        ],
        report,
    )


@library_app.command("list")
def library_list_command(
    db: Path | None = typer.Option(None, "--db"),
    status: str | None = typer.Option(
        None,
        "--status",
        help="Filtrar por estado: pending, converted o failed.",
    ),
    search: str | None = typer.Option(None, "--search", help="Buscar en tags o ruta."),
    limit: int | None = typer.Option(None, "--limit", min=1),
    report: Path | None = typer.Option(None, "--report"),
) -> None:
    """Lista los archivos registrados en la biblioteca."""
    entries = library_list(db, status=status, search=search, limit=limit)
    if not entries:
        _ok("La biblioteca está vacía o no hay coincidencias.")
        return
    table = Table(title="Archivos", box=box.SIMPLE, title_justify="left")
    table.add_column("Estado")
    table.add_column("Artista - Título", overflow="fold")
    table.add_column("Formato")
    table.add_column("Bitrate", justify="right")
    table.add_column("Ruta", overflow="fold")
    for entry in entries:
        label = " - ".join(part for part in (entry.artist, entry.title) if part) or "-"
        table.add_row(
            escape(entry.status),
            escape(label),
            escape(entry.format or "-"),
            _format_kbps(entry.bitrate),
            escape(str(entry.path)),
        )
    console.print(table)
    _write_report(
        [
            {
                "path": entry.path,
                "status": entry.status,
                "artist": entry.artist,
                "title": entry.title,
                "album": entry.album,
                "track": entry.track,
                "format": entry.format,
                "bitrate": entry.bitrate,
                "duration": entry.duration,
                "lossless": entry.lossless,
                "hash": entry.hash,
                "converted_path": entry.converted_path,
                "error": entry.error,
            }
            for entry in entries
        ],
        report,
    )


@library_app.command("stats")
def library_stats_command(
    db: Path | None = typer.Option(None, "--db"),
    report: Path | None = typer.Option(None, "--report"),
) -> None:
    """Muestra totales y ahorro de la biblioteca."""
    stats = library_stats(db)
    table = Table(title="Estadísticas", box=box.ROUNDED, title_justify="left")
    table.add_column("Concepto", style="bold")
    table.add_column("Valor", justify="right")
    table.add_row("Archivos", str(stats.total_files))
    table.add_row("Tamaño", _format_size(stats.total_size))
    table.add_row("Duración", _format_seconds(stats.total_duration))
    table.add_row("Convertidos", str(stats.converted))
    table.add_row("Pendientes", str(stats.pending))
    table.add_row("Fallidos", str(stats.failed))
    table.add_row("Ahorro", _format_size(stats.saved_bytes))
    table.add_row("Reducción", f"{stats.savings_percent:.1f} %")
    if stats.by_format:
        formats = ", ".join(f"{name}: {count}" for name, count in sorted(stats.by_format.items()))
        table.add_row("Formatos", escape(formats))
    console.print(table)
    _write_report(
        [
            {
                "total_files": stats.total_files,
                "total_size": stats.total_size,
                "total_duration": stats.total_duration,
                "converted": stats.converted,
                "pending": stats.pending,
                "failed": stats.failed,
                "converted_source_size": stats.converted_source_size,
                "converted_output_size": stats.converted_output_size,
                "saved_bytes": stats.saved_bytes,
                "savings_percent": stats.savings_percent,
                "missing_outputs": stats.missing_outputs,
                "by_format": stats.by_format,
            }
        ],
        report,
    )


app.add_typer(covers_app, name="covers")
app.add_typer(meta_app, name="meta")
app.add_typer(config_app, name="config")
app.add_typer(library_app, name="library")


@app.command("gui")
def gui_command() -> None:
    """Abre la interfaz gráfica (arrastrar y soltar)."""
    try:
        from opusmate.gui import main as gui_main
    except ImportError as exc:
        _fail(
            "No se pudo abrir la interfaz gráfica.",
            f'{exc}\n\nInstala las dependencias con: pip install "opusmate[gui]"',
        )
    gui_main()


def main() -> None:
    """Punto de entrada del script ``opusmate``."""
    app()


# Permite reutilizar el callback de progreso desde una futura GUI.
ProgressHook = Callable[[ConversionJob], None]

if __name__ == "__main__":  # pragma: no cover
    main()
