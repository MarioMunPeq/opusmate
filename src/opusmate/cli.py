"""Interfaz de línea de comandos de opusmate (typer + rich)."""

from __future__ import annotations

import shutil
import time
from collections.abc import Callable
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
from opusmate.core.convert import check_ffmpeg
from opusmate.core.files import SUPPORTED_EXTENSIONS, default_output_dir, iter_audio_files
from opusmate.core.naming import DEFAULT_TEMPLATE, TEMPLATE_FIELDS
from opusmate.core.pipeline import (
    ConversionJob,
    ConversionOptions,
    JobStatus,
    build_jobs,
    default_workers,
    run_jobs,
)
from opusmate.core.presets import resolve_bitrate
from opusmate.core.replaygain import check_rsgain, normalize_files
from opusmate.core.scan import ScanEntry, scan_audio
from opusmate.core.tags import CleanupRules, TagCleanResult, clean_tags, load_rules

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
        help="Preset de calidad: movil, calidad o ahorro.",
    ),
    kbps: int | None = typer.Option(
        None,
        "--kbps",
        help="Bitrate manual en kbps. No se puede combinar con --preset.",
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
    template: str = typer.Option(
        DEFAULT_TEMPLATE,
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
    clean: bool = typer.Option(
        True,
        "--clean/--no-clean",
        help="Limpiar tags de spotdown tras convertir.",
    ),
    covers: bool = typer.Option(
        True,
        "--covers/--no-covers",
        help="Copiar la carátula incrustada del original.",
    ),
    normalize: bool = typer.Option(
        True,
        "--normalize/--no-normalize",
        help="Normalizar volumen con rsgain al terminar.",
    ),
    rsgain: Path | None = typer.Option(
        None,
        "--rsgain",
        help="Ruta a rsgain si no está en el PATH.",
    ),
    dry_run: bool = typer.Option(
        False,
        "--dry-run",
        help="Muestra lo que haría sin convertir ni escribir nada.",
    ),
    overwrite: bool = typer.Option(
        False,
        "--overwrite",
        help="Vuelve a convertir aunque el .opus de destino ya exista.",
    ),
) -> None:
    """Convierte archivos de audio a Opus y deja los tags limpios."""
    try:
        bitrate = resolve_bitrate(preset, kbps)
    except ValueError as exc:
        _fail(str(exc))

    cleanup_rules = _load_rules(rules)
    output_dir = output or default_output_dir([source])

    info = check_ffmpeg()
    if not info.found:
        _fail(info.message)
    _print_tool(info)

    rsgain_path = None
    normalize_note = "omitida (--no-normalize)"
    normalize_failed = False
    if normalize:
        rsgain_info = check_rsgain(rsgain)
        if rsgain_info.path is None:
            _warn(rsgain_info.message)
            normalize_note = "omitida (rsgain no encontrado)"
        else:
            _print_tool(rsgain_info)
            rsgain_path = rsgain_info.path
            normalize_note = "pendiente"

    options = ConversionOptions(
        input_path=source,
        output_dir=output_dir,
        bitrate=bitrate,
        template=template,
        rules=cleanup_rules,
        recursive=recursive,
        overwrite=overwrite,
        clean_tags=clean,
        copy_covers=covers,
        dry_run=dry_run,
        workers=jobs or default_workers(),
        ffmpeg=info.path,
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

    console.print(
        f"[bold]opusmate[/bold] · {len(job_list)} archivo(s) · "
        f"{bitrate} kbps · {options.workers} en paralelo"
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
        if normalize and rsgain_path is not None:
            normalize_note = "simulada (dry-run)"
    elif normalize and rsgain_path is not None:
        converted = [job.destination for job in job_list if job.status is JobStatus.CONVERTED]
        if converted:
            console.print("[cyan]Normalizando volumen con rsgain…[/cyan]")
            result = normalize_files(converted, rsgain_path)
            if result.success:
                _ok(f"ReplayGain aplicado a {len(converted)} archivo(s)")
                normalize_note = f"ok ({len(converted)} archivo(s))"
            else:
                _warn(result.error or "rsgain falló")
                normalize_note = "con errores"
                normalize_failed = True
        else:
            normalize_note = "sin archivos nuevos"

    elapsed = time.monotonic() - started
    _print_summary(job_list, output_dir, elapsed, normalize_note)
    _print_job_errors(job_list)
    _print_warnings(job_list)

    if any(job.status is JobStatus.FAILED for job in job_list) or normalize_failed:
        raise typer.Exit(1)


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
) -> None:
    """Limpia las marcas de spotdown y otras webs de los tags."""
    cleanup_rules = _load_rules(rules)
    files = iter_audio_files(source, recursive=recursive, extensions=SUPPORTED_EXTENSIONS)
    if not files:
        _fail(f"No se encontraron archivos de audio en {source}")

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
    dry_run: bool = typer.Option(
        False,
        "--dry-run",
        help="Muestra lo que haría sin ejecutar rsgain.",
    ),
) -> None:
    """Normaliza el volumen con ReplayGain (rsgain)."""
    info = check_rsgain(rsgain)
    if info.path is None:
        _fail(info.message)
    _print_tool(info)

    files = iter_audio_files(source, recursive=recursive, extensions=SUPPORTED_EXTENSIONS)
    if not files:
        _fail(f"No se encontraron archivos de audio en {source}")

    started = time.monotonic()
    # Una carpeta se procesa en modo easy (recursivo y multihilo); una lista de
    # archivos concretos se procesa en modo custom.
    targets = [source] if source.is_dir() else files
    result = normalize_files(targets, info.path, dry_run=dry_run)
    if not result.success:
        _fail(result.error or "rsgain falló")

    table = Table(title="Resumen", box=box.ROUNDED, title_justify="left")
    table.add_column("Concepto", style="bold")
    table.add_column("Valor", justify="right")
    table.add_row("Archivos", str(len(files)))
    table.add_row("Modo", "simulación" if dry_run else "normalizado")
    table.add_row("rsgain", escape(str(info.path)))
    table.add_row("Tiempo", _format_elapsed(time.monotonic() - started))
    console.print(table)
    if dry_run:
        console.print("[dim]Comando(s) que se ejecutarían:[/dim]")
        for command in result.commands:
            console.print(" ".join(command), markup=False)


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
) -> None:
    """Analiza los archivos y detecta audio corrupto."""
    info = check_ffmpeg()
    if not info.found:
        _fail(info.message)
    _print_tool(info)
    if not deep and shutil.which("ffprobe") is None:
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
    if corrupt:
        _warn(f"{corrupt} archivo(s) con problemas de lectura")
        raise typer.Exit(1)
    _ok(f"{len(entries)} archivo(s) correctos")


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
