use std::path::{Path, PathBuf};

use clap::{Parser, Subcommand, ValueEnum};
use opusmate_core::audio_analysis::{analyze_audio, compare_audio_files, probe_audio_info};
use opusmate_core::backup::{create_backup, list_backups, read_backup, restore_backup};
use opusmate_core::bitrate::{BitrateChoice, DEFAULT_BITRATE_KBPS, plan_bitrate};
use opusmate_core::config::{Config as AppConfig, load_config, save_config};
use opusmate_core::convert::{ConversionOptions, convert_file};
use opusmate_core::covers::{
    cover_extension, default_cover_cache_path, embed_cover, extract_cover, fetch_cover,
    find_missing_covers, remove_covers, resize_cover,
};
use opusmate_core::cue::{CueSplitOptions, split_cue};
use opusmate_core::duplicates::{DuplicateMode, find_duplicates_with_options, move_duplicate};
use opusmate_core::formats::OutputFormat;
use opusmate_core::library::{
    discover_audio_files, is_converted, library_conversion_savings, library_stats, list_library,
    mark_conversion, scan_library,
};
use opusmate_core::metadata::{
    TextRules, autofill_from_filename, find_incomplete, normalize_tags, prune_tags,
    rename_from_tags,
};
use opusmate_core::metatags::{TagUpdates, first_value, read_tags, write_tags};
use opusmate_core::organize::{DEFAULT_ORGANIZE_TEMPLATE, OrganizeOptions, organize_files};
use opusmate_core::pipeline::{BatchConversionOptions, convert_many};
use opusmate_core::playlist::write_m3u;
use opusmate_core::r128::{apply_opus_gain, gain_for_target_lufs};
use opusmate_core::reports::{ReportFormat, write_report};
use opusmate_core::watermarks::{WatermarkRules, apply_watermarks, detect_watermarks};
use opusmate_core::{CoreError, Result as CoreResult};

#[derive(Debug, Parser)]
#[command(
    name = "opusmate-cli",
    version,
    about = "Convierte y organiza tu biblioteca musical."
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Convierte una pista sin sobrescribir el original ni una salida existente.
    Convert {
        source: PathBuf,
        destination: Option<PathBuf>,
        #[arg(value_enum)]
        format: Option<Format>,
        #[arg(long, value_enum)]
        quality: Option<Quality>,
        #[arg(long)]
        kbps: Option<u16>,
        #[arg(long)]
        source_kbps: Option<u16>,
        #[arg(long, default_value_t = false)]
        source_lossless: bool,
        #[arg(long, default_value = "ffmpeg")]
        ffmpeg: PathBuf,
        #[arg(long, default_value_t = false)]
        dry_run: bool,
        #[arg(long)]
        database: Option<PathBuf>,
    },
    /// Convierte una carpeta en paralelo y conserva su estructura.
    ConvertFolder {
        folder: PathBuf,
        destination: Option<PathBuf>,
        #[arg(value_enum)]
        format: Option<Format>,
        #[arg(long, value_enum)]
        quality: Option<Quality>,
        #[arg(long)]
        kbps: Option<u16>,
        #[arg(long, default_value = "ffmpeg")]
        ffmpeg: PathBuf,
        #[arg(long)]
        threads: Option<usize>,
        #[arg(long, default_value_t = false)]
        dry_run: bool,
        #[arg(long)]
        database: Option<PathBuf>,
    },
    /// Organiza audio en carpetas Artista/Álbum según sus etiquetas.
    Organize {
        folder: PathBuf,
        destination: PathBuf,
        #[arg(long, default_value = DEFAULT_ORGANIZE_TEMPLATE)]
        template: String,
        #[arg(long = "move", default_value_t = false)]
        move_files: bool,
        #[arg(long, default_value_t = false)]
        dry_run: bool,
    },
    /// Genera una lista M3U desde una pista o carpeta.
    Playlist {
        source: PathBuf,
        #[arg(short, long)]
        output: Option<PathBuf>,
        #[arg(long, default_value_t = true)]
        recursive: bool,
        #[arg(long, default_value_t = false)]
        dry_run: bool,
    },
    /// Crea una copia de seguridad de una pista o carpeta.
    Backup {
        source: PathBuf,
        #[arg(long)]
        destination: Option<PathBuf>,
        #[arg(long, default_value = "manual")]
        label: String,
    },
    /// Lista las copias de seguridad disponibles.
    Backups {
        #[arg(long)]
        destination: Option<PathBuf>,
    },
    /// Restaura una copia de seguridad (requiere --yes fuera de una simulación).
    Restore {
        backup: PathBuf,
        #[arg(long, default_value_t = false)]
        yes: bool,
        #[arg(long, default_value_t = false)]
        dry_run: bool,
    },
    /// Calcula un bitrate de salida sin abrir ni modificar audio.
    Bitrate {
        #[arg(value_enum)]
        quality: Quality,
        #[arg(long)]
        kbps: Option<u16>,
        #[arg(long)]
        source_kbps: Option<u16>,
        #[arg(long, default_value_t = false)]
        source_lossless: bool,
        #[arg(long, default_value_t = false)]
        lossless_output: bool,
    },
    /// Analiza archivos de audio y avisa sobre corrupción o falsos lossless.
    Scan {
        source: PathBuf,
        #[arg(long, default_value_t = false)]
        quick: bool,
        #[arg(long, default_value = "ffmpeg")]
        ffmpeg: PathBuf,
        #[arg(long)]
        report: Option<PathBuf>,
    },
    /// Registra archivos de audio nuevos o modificados en SQLite.
    LibraryScan {
        folder: PathBuf,
        #[arg(long, default_value = "opusmate-library.sqlite3")]
        database: PathBuf,
    },
    /// Administra la biblioteca local (compatible con el antiguo `library-scan`).
    Library {
        #[command(subcommand)]
        command: LibraryCommand,
    },
    /// Muestra y modifica los ajustes persistentes.
    Config {
        #[arg(long)]
        path: Option<PathBuf>,
        #[command(subcommand)]
        command: ConfigCommand,
    },
    /// Compara tamaños de un original y su conversión.
    Compare {
        original: Option<PathBuf>,
        converted: Option<PathBuf>,
        #[arg(long, conflicts_with_all = ["original", "converted"])]
        database: Option<PathBuf>,
        #[arg(long)]
        bitrate_original: Option<u32>,
        #[arg(long)]
        bitrate_convertido: Option<u32>,
        #[arg(long, default_value = "ffmpeg")]
        ffmpeg: PathBuf,
        #[arg(long)]
        report: Option<PathBuf>,
    },
    /// Busca duplicados o mueve uno de forma recuperable.
    Duplicates {
        #[command(subcommand)]
        command: DuplicatesCommand,
    },
    /// Divide álbumes CUE en pistas Opus sin generar WAV intermedios.
    Cue {
        #[command(subcommand)]
        command: CueCommand,
    },
    /// Gestiona carátulas embebidas y archivos de imagen.
    Covers {
        #[command(subcommand)]
        command: CoversCommand,
    },
    /// Detecta y limpia marcas de agua en tags y nombres.
    Watermarks {
        #[command(subcommand)]
        command: WatermarksCommand,
    },
    /// Aplica ganancia R128 a partir de LUFS medidos.
    Normalize {
        opus: PathBuf,
        #[arg(long)]
        target_lufs: Option<f64>,
        #[arg(long, default_value = "ffmpeg")]
        ffmpeg: PathBuf,
        #[arg(long, default_value_t = false)]
        dry_run: bool,
    },
    /// Edita metadatos de forma masiva.
    Metadata {
        #[command(subcommand)]
        command: MetadataCommand,
    },
}

#[derive(Debug, Subcommand)]
enum LibraryCommand {
    /// Escanea archivos nuevos o modificados.
    Scan {
        folder: PathBuf,
        #[arg(long, default_value = "opusmate-library.sqlite3")]
        database: PathBuf,
    },
    /// Muestra pistas registradas.
    List {
        #[arg(long, default_value = "opusmate-library.sqlite3")]
        database: PathBuf,
        #[arg(long)]
        search: Option<String>,
        #[arg(long, default_value_t = 100)]
        limit: usize,
    },
    /// Resume cantidad y tamaño de la biblioteca.
    Stats {
        #[arg(long, default_value = "opusmate-library.sqlite3")]
        database: PathBuf,
    },
}

#[derive(Debug, Subcommand)]
enum ConfigCommand {
    /// Muestra los ajustes actuales.
    Show,
    /// Imprime la ruta de configuración.
    Path,
    /// Cambia un ajuste (por ejemplo: theme light).
    Set { key: String, value: String },
    /// Restaura los valores predeterminados (requiere --yes).
    Reset {
        #[arg(long, default_value_t = false)]
        yes: bool,
    },
}

#[derive(Debug, Subcommand)]
enum DuplicatesCommand {
    /// Encuentra duplicados por contenido, nombre, tags, duración o huella.
    Scan {
        folder: PathBuf,
        #[arg(long, value_enum, default_value_t = DuplicateModeArg::Hash)]
        mode: DuplicateModeArg,
        #[arg(long, default_value_t = 2.0)]
        tolerancia: f64,
        #[arg(long)]
        fpcalc: Option<PathBuf>,
    },
    /// Mueve un duplicado a una carpeta o a la papelera.
    Move {
        source: PathBuf,
        #[arg(long, conflicts_with = "papelera")]
        destination: Option<PathBuf>,
        #[arg(long, default_value_t = false)]
        papelera: bool,
        #[arg(long, default_value_t = false)]
        dry_run: bool,
    },
}

#[derive(Debug, Subcommand)]
enum CueCommand {
    /// Corta cada pista del CUE directamente a Opus.
    Split {
        cue: PathBuf,
        #[arg(long)]
        output_dir: Option<PathBuf>,
        #[arg(long)]
        image: Option<PathBuf>,
        #[arg(long)]
        cover: Option<PathBuf>,
        #[arg(long, default_value = "{track:02} - {title}")]
        template: String,
        #[arg(long, default_value_t = 128)]
        kbps: u16,
        #[arg(long, default_value = "ffmpeg")]
        ffmpeg: PathBuf,
        #[arg(long, default_value_t = false)]
        dry_run: bool,
    },
}

#[derive(Debug, Subcommand)]
enum CoversCommand {
    /// Extrae la carátula de una pista.
    Extract {
        audio: PathBuf,
        destination: PathBuf,
        #[arg(long, default_value_t = false)]
        dry_run: bool,
    },
    /// Inserta una imagen como carátula frontal.
    Embed {
        source: PathBuf,
        image: PathBuf,
        #[arg(long, default_value_t = false)]
        replace: bool,
        #[arg(long, default_value_t = false)]
        backup: bool,
        #[arg(long)]
        report: Option<PathBuf>,
        #[arg(long, default_value_t = false)]
        dry_run: bool,
    },
    /// Quita todas las imágenes embebidas.
    Remove {
        source: PathBuf,
        #[arg(long, default_value_t = false)]
        backup: bool,
        #[arg(long)]
        report: Option<PathBuf>,
        #[arg(long, default_value_t = false)]
        dry_run: bool,
    },
    /// Lista pistas sin carátula.
    Missing { folder: PathBuf },
    /// Redimensiona una imagen sin alterar el original.
    Resize {
        source: PathBuf,
        destination: PathBuf,
        #[arg(long, default_value_t = 1200)]
        width: u32,
        #[arg(long, default_value_t = 1200)]
        height: u32,
        #[arg(long, default_value_t = 90)]
        quality: u8,
        #[arg(long, default_value_t = false)]
        dry_run: bool,
    },
    /// Busca una carátula en MusicBrainz y Cover Art Archive.
    Fetch {
        source: PathBuf,
        #[arg(long)]
        cache: Option<PathBuf>,
        #[arg(long, default_value_t = 15)]
        timeout: u64,
        #[arg(long, default_value_t = false)]
        all: bool,
        #[arg(long, default_value_t = false)]
        backup: bool,
        #[arg(long)]
        report: Option<PathBuf>,
        #[arg(long, default_value_t = false)]
        dry_run: bool,
    },
}

#[derive(Debug, Subcommand)]
enum WatermarksCommand {
    /// Busca patrones o valores repetidos en tags.
    Scan {
        folder: PathBuf,
        #[arg(long)]
        rules: Option<PathBuf>,
        #[arg(long, default_value_t = false)]
        filenames: bool,
    },
    /// Limpia las marcas detectadas en metadatos y nombres.
    Clean {
        folder: PathBuf,
        #[arg(long)]
        rules: Option<PathBuf>,
        #[arg(long, default_value_t = true)]
        filenames: bool,
        #[arg(long, default_value_t = false)]
        dry_run: bool,
    },
}

#[derive(Debug, Subcommand)]
enum MetadataCommand {
    /// Cambia campos de metadatos en una pista o carpeta.
    Edit {
        source: PathBuf,
        #[arg(long)]
        artist: Option<String>,
        #[arg(long)]
        album: Option<String>,
        #[arg(long)]
        albumartist: Option<String>,
        #[arg(long)]
        title: Option<String>,
        #[arg(long)]
        genre: Option<String>,
        #[arg(long)]
        year: Option<String>,
        #[arg(long)]
        track: Option<String>,
        #[arg(long)]
        comment: Option<String>,
        #[arg(long = "clear")]
        clear_fields: Vec<String>,
        #[arg(long, default_value_t = false)]
        backup: bool,
        #[arg(long)]
        report: Option<PathBuf>,
        #[arg(long, default_value_t = false)]
        dry_run: bool,
    },
    /// Normaliza campos de texto.
    Normalize {
        folder: PathBuf,
        #[arg(long, value_delimiter = ',', required = true)]
        fields: Vec<String>,
        #[arg(long)]
        rules: Option<PathBuf>,
        #[arg(long, default_value_t = false)]
        dry_run: bool,
    },
    /// Completa tags vacíos desde el nombre del archivo.
    Autofill {
        folder: PathBuf,
        #[arg(long, default_value = "{artist} - {title}")]
        pattern: String,
        #[arg(long, default_value_t = false)]
        overwrite: bool,
        #[arg(long, default_value_t = false)]
        dry_run: bool,
    },
    /// Informa los tags requeridos que faltan.
    Incomplete {
        folder: PathBuf,
        #[arg(long, value_delimiter = ',', default_value = "artist,title,album")]
        fields: Vec<String>,
    },
    /// Elimina campos de metadatos no deseados.
    Prune {
        folder: PathBuf,
        #[arg(long, value_delimiter = ',')]
        fields: Vec<String>,
        #[arg(long, default_value_t = false)]
        dry_run: bool,
    },
    /// Renombra archivos desde sus tags y una plantilla.
    Rename {
        folder: PathBuf,
        #[arg(long)]
        template: Option<String>,
        #[arg(long, default_value_t = false)]
        dry_run: bool,
    },
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum DuplicateModeArg {
    Hash,
    Name,
    Tags,
    Duration,
    Fingerprint,
}

impl From<DuplicateModeArg> for DuplicateMode {
    fn from(value: DuplicateModeArg) -> Self {
        match value {
            DuplicateModeArg::Hash => Self::Hash,
            DuplicateModeArg::Name => Self::Name,
            DuplicateModeArg::Tags => Self::Tags,
            DuplicateModeArg::Duration => Self::Duration,
            DuplicateModeArg::Fingerprint => Self::Fingerprint,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum Quality {
    #[value(name = "64")]
    Kbps64,
    #[value(name = "96")]
    Kbps96,
    #[value(name = "128")]
    Kbps128,
    #[value(name = "160")]
    Kbps160,
    #[value(name = "192")]
    Kbps192,
    #[value(name = "256")]
    Kbps256,
    #[value(name = "custom")]
    Custom,
    Auto,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum Format {
    Opus,
    Mp3,
    Aac,
    Flac,
}

impl From<Format> for OutputFormat {
    fn from(value: Format) -> Self {
        match value {
            Format::Opus => Self::Opus,
            Format::Mp3 => Self::Mp3,
            Format::Aac => Self::Aac,
            Format::Flac => Self::Flac,
        }
    }
}

impl Quality {
    fn resolve(self, kbps: Option<u16>) -> CoreResult<BitrateChoice> {
        match self {
            Self::Kbps64 => preset(64, kbps),
            Self::Kbps96 => preset(96, kbps),
            Self::Kbps128 => preset(128, kbps),
            Self::Kbps160 => preset(160, kbps),
            Self::Kbps192 => preset(192, kbps),
            Self::Kbps256 => preset(256, kbps),
            Self::Custom => kbps.map(BitrateChoice::Custom).ok_or_else(|| {
                CoreError::InvalidInput("La calidad custom necesita --kbps.".to_owned())
            }),
            Self::Auto if kbps.is_some() => Err(CoreError::InvalidInput(
                "La calidad auto no se combina con --kbps.".to_owned(),
            )),
            Self::Auto => Ok(BitrateChoice::Auto),
        }
    }
}

fn preset(value: u16, kbps: Option<u16>) -> CoreResult<BitrateChoice> {
    if kbps.is_some() {
        return Err(CoreError::InvalidInput(
            "Usa un preset o --kbps, pero no ambos.".to_owned(),
        ));
    }
    Ok(BitrateChoice::Preset(value))
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    match Cli::parse().command {
        Command::Convert {
            source,
            destination,
            format,
            quality,
            kbps,
            source_kbps,
            source_lossless,
            ffmpeg,
            dry_run,
            database,
        } => {
            let already_converted = if dry_run {
                false
            } else if let Some(database) = database.as_deref() {
                is_converted(database, &source)?
            } else {
                false
            };
            if already_converted {
                println!(
                    "Omitido: {} ya figura como convertida en la biblioteca.",
                    source.display()
                );
            } else {
                let format = resolve_cli_format(format)?;
                let destination = resolve_cli_destination(&source, destination, format)?;
                let result = convert_file(&ConversionOptions {
                    source,
                    destination,
                    format,
                    quality: resolve_cli_quality(quality, kbps)?,
                    source_kbps,
                    source_is_lossless: source_lossless,
                    copy_covers: resolve_cli_copy_covers()?,
                    clean_tags: resolve_cli_clean_tags()?,
                    normalize: resolve_cli_normalize()?,
                    target_lufs: resolve_cli_target_lufs()?,
                    ffmpeg,
                    dry_run,
                })?;
                println!(
                    "{}: {} -> {}",
                    result.status,
                    result.source.display(),
                    result.destination.display()
                );
                if result.status == opusmate_core::convert::ConversionStatus::Converted
                    && let Some(database) = database.as_deref()
                {
                    mark_conversion(database, &result.source, &result.destination)?;
                }
                if let Some(bitrate) = result.bitrate_kbps {
                    println!("Velocidad de bits: {bitrate} kbps");
                }
                if let Some(warning) = result.warning_es {
                    eprintln!("Aviso: {warning}");
                }
            }
        }
        Command::ConvertFolder {
            folder,
            destination,
            format,
            quality,
            kbps,
            ffmpeg,
            threads,
            dry_run,
            database,
        } => {
            let paths = discover_audio_files(&folder)?;
            if paths.is_empty() {
                return Err(CoreError::InvalidInput(format!(
                    "No se encontraron archivos de audio en {}.",
                    folder.display()
                ))
                .into());
            }
            let destination = resolve_cli_output_root(destination)?;
            let entries = convert_many(
                &paths,
                &BatchConversionOptions {
                    input_root: folder,
                    output_root: destination,
                    format: resolve_cli_format(format)?,
                    quality: resolve_cli_quality(quality, kbps)?,
                    copy_covers: resolve_cli_copy_covers()?,
                    clean_tags: resolve_cli_clean_tags()?,
                    normalize: resolve_cli_normalize()?,
                    target_lufs: resolve_cli_target_lufs()?,
                    ffmpeg,
                    dry_run,
                    threads,
                    database,
                },
            )?;
            let mut converted = 0;
            let mut planned = 0;
            let mut skipped = 0;
            let mut failed = 0;
            for entry in entries {
                if let Some(error) = entry.error {
                    failed += 1;
                    eprintln!("Error en {}: {error}", entry.source.display());
                    continue;
                }
                if let Some(result) = entry.result {
                    match result.status {
                        opusmate_core::convert::ConversionStatus::Converted => converted += 1,
                        opusmate_core::convert::ConversionStatus::Skipped => skipped += 1,
                        opusmate_core::convert::ConversionStatus::Planned => planned += 1,
                    }
                    println!(
                        "{}: {} -> {}",
                        result.status,
                        result.source.display(),
                        result.destination.display()
                    );
                    if let Some(warning) = result.warning_es {
                        eprintln!("Aviso: {warning}");
                    }
                }
            }
            println!(
                "Resumen: {converted} convertidos, {planned} planificados, {skipped} omitidos, {failed} con error."
            );
        }
        Command::Organize {
            folder,
            destination,
            template,
            move_files,
            dry_run,
        } => {
            let paths = discover_audio_files(&folder)?;
            let results = organize_files(&OrganizeOptions {
                paths,
                destination,
                template,
                move_files,
                dry_run,
            });
            for result in results {
                if let Some(error) = result.error {
                    eprintln!("Error al organizar {}: {error}", result.source.display());
                } else if let Some(destination) = result.destination {
                    println!(
                        "{}: {} -> {}",
                        if dry_run {
                            "Planificado"
                        } else if result.moved {
                            "Movido"
                        } else {
                            "Copiado"
                        },
                        result.source.display(),
                        destination.display()
                    );
                }
            }
        }
        Command::Playlist {
            source,
            output,
            recursive,
            dry_run,
        } => {
            let paths = if source.is_file()
                && opusmate_core::formats::AudioFormat::from_path(&source).is_some()
            {
                vec![source.clone()]
            } else if source.is_file() {
                Vec::new()
            } else if recursive {
                discover_audio_files(&source)?
            } else {
                std::fs::read_dir(&source)?
                    .collect::<std::io::Result<Vec<_>>>()?
                    .into_iter()
                    .map(|entry| entry.path())
                    .filter(|path| {
                        path.is_file()
                            && opusmate_core::formats::AudioFormat::from_path(path).is_some()
                    })
                    .collect()
            };
            if paths.is_empty() {
                return Err(CoreError::InvalidInput(format!(
                    "No se encontraron archivos de audio en {}.",
                    source.display()
                ))
                .into());
            }
            let base = if source.is_dir() {
                source.as_path()
            } else {
                source.parent().unwrap_or_else(|| std::path::Path::new("."))
            };
            let destination = output.unwrap_or_else(|| base.join("playlist.m3u"));
            write_m3u(&paths, &destination, Some(base), dry_run)?;
            println!(
                "{}: {} pista(s) -> {}",
                if dry_run { "Planificado" } else { "Escrito" },
                paths.len(),
                destination.display()
            );
        }
        Command::Backup {
            source,
            destination,
            label,
        } => {
            let paths = if source.is_file() {
                vec![source]
            } else {
                discover_audio_files(&source)?
            };
            let backup = create_backup(&paths, destination.as_deref(), &label)?;
            println!(
                "Copia creada: {} ({} archivo(s))",
                backup.directory.display(),
                backup.entries.len()
            );
        }
        Command::Backups { destination } => {
            let backups = list_backups(destination.as_deref())?;
            if backups.is_empty() {
                println!("No hay copias de seguridad.");
            }
            for backup in backups {
                println!("{}", backup.display());
            }
        }
        Command::Restore {
            backup,
            yes,
            dry_run,
        } => {
            if !yes && !dry_run {
                return Err(CoreError::InvalidInput(
                    "La restauración sobrescribe archivos; confirma con --yes o usa --dry-run."
                        .to_owned(),
                )
                .into());
            }
            let backup = read_backup(&backup)?;
            let restored = restore_backup(&backup, dry_run)?;
            if restored.is_empty() {
                println!("La copia no contiene archivos restaurables.");
            }
            for entry in restored {
                println!(
                    "{}: {}",
                    if dry_run {
                        "Se restauraría"
                    } else {
                        "Restaurado"
                    },
                    entry.original.display()
                );
            }
        }
        Command::Bitrate {
            quality,
            kbps,
            source_kbps,
            source_lossless,
            lossless_output,
        } => {
            let plan = plan_bitrate(
                quality.resolve(kbps)?,
                source_kbps,
                source_lossless,
                lossless_output,
            )?;
            println!("Bitrate de salida: {} kbps", plan.bitrate_kbps);
            if let Some(warning) = plan.warning_es {
                eprintln!("Aviso: {warning}");
            }
        }
        Command::Scan {
            source,
            quick,
            ffmpeg,
            report,
        } => {
            let paths = if source.is_file() {
                if opusmate_core::formats::AudioFormat::from_path(&source).is_some() {
                    vec![source.clone()]
                } else {
                    return Err(CoreError::InvalidInput(format!(
                        "El archivo no tiene un formato de audio compatible: {}",
                        source.display()
                    ))
                    .into());
                }
            } else if source.is_dir() {
                discover_audio_files(&source)?
            } else {
                return Err(CoreError::InvalidInput(format!(
                    "La ruta no existe: {}",
                    source.display()
                ))
                .into());
            };
            if paths.is_empty() {
                return Err(CoreError::InvalidInput(
                    "No se encontraron archivos de audio.".to_owned(),
                )
                .into());
            }

            let mut rows = Vec::with_capacity(paths.len());
            let mut failures = 0;
            for path in &paths {
                let analysis = if quick {
                    probe_audio_info(path).map(|probe| (probe.duration_seconds, None))
                } else {
                    analyze_audio(path, Some(&ffmpeg)).map(|analysis| {
                        (
                            Some(analysis.duration_seconds),
                            Some(analysis.highest_significant_frequency_hz),
                        )
                    })
                };
                let (duration, cutoff) = match analysis {
                    Ok(analysis) => analysis,
                    Err(error) => {
                        failures += 1;
                        eprintln!("Archivo no legible {}: {error}", path.display());
                        rows.push(serde_json::json!({
                            "path": path.display().to_string(),
                            "artist": "",
                            "title": "",
                            "album": "",
                            "duration_seconds": null,
                            "status": "corrupto",
                            "warning": null,
                            "error": error.to_string(),
                        }));
                        continue;
                    }
                };
                let tags = match read_tags(path) {
                    Ok(tags) => tags,
                    Err(error) => {
                        failures += 1;
                        eprintln!(
                            "No se pudieron leer los metadatos de {}: {error}",
                            path.display()
                        );
                        rows.push(serde_json::json!({
                            "path": path.display().to_string(),
                            "artist": "",
                            "title": "",
                            "album": "",
                            "duration_seconds": duration,
                            "status": "error",
                            "warning": null,
                            "error": error.to_string(),
                        }));
                        continue;
                    }
                };
                let fake_lossless = opusmate_core::formats::AudioFormat::from_path(path)
                    .is_some_and(opusmate_core::formats::AudioFormat::is_lossless)
                    && cutoff.is_some_and(|frequency| frequency < 18_000.0);
                let warning = fake_lossless.then(|| {
                    format!(
                        "Posible falso lossless: corte espectral en {:.0} Hz (umbral: 18000 Hz).",
                        cutoff.unwrap_or_default()
                    )
                });
                if let Some(warning) = &warning {
                    eprintln!("Aviso en {}: {warning}", path.display());
                }
                rows.push(serde_json::json!({
                    "path": path.display().to_string(),
                    "artist": first_value(&tags, "artist"),
                    "title": first_value(&tags, "title"),
                    "album": first_value(&tags, "album"),
                    "duration_seconds": duration,
                    "status": "ok",
                    "warning": warning,
                    "error": null,
                }));
            }
            if let Some(report) = report {
                write_report(&report, &rows, report_format(&report), false)?;
                println!("Informe guardado: {}", report.display());
            }
            println!(
                "Análisis terminado: {} archivo(s), {} con errores.",
                paths.len(),
                failures
            );
            if failures > 0 {
                return Err(CoreError::InvalidInput(format!(
                    "Se encontraron {failures} archivo(s) no legibles."
                ))
                .into());
            }
        }
        Command::LibraryScan { folder, database } => {
            print_scan_summary(scan_library(&folder, &database)?);
        }
        Command::Library { command } => match command {
            LibraryCommand::Scan { folder, database } => {
                print_scan_summary(scan_library(&folder, &database)?);
            }
            LibraryCommand::List {
                database,
                search,
                limit,
            } => {
                let entries = list_library(&database, search.as_deref(), limit)?;
                if entries.is_empty() {
                    println!("No hay pistas que coincidan con la búsqueda.");
                }
                for entry in entries {
                    println!(
                        "{} | {} | {} | {} | {} bytes | {} kbps | carátula: {} | {}{}",
                        entry.artist,
                        entry.title,
                        entry.album,
                        entry.path.display(),
                        entry.size_bytes,
                        entry.bitrate_kbps.unwrap_or_default(),
                        if entry.has_cover { "sí" } else { "no" },
                        entry.status,
                        entry
                            .warning
                            .map(|warning| format!(" | aviso: {warning}"))
                            .unwrap_or_default()
                    );
                }
            }
            LibraryCommand::Stats { database } => {
                let stats = library_stats(&database)?;
                println!("Pistas: {}", stats.total);
                println!("Tamaño total: {} bytes", stats.total_bytes);
                println!("Pendientes: {}", stats.pending);
                println!("Convertidas: {}", stats.converted);
            }
        },
        Command::Config { path, command } => {
            let path = match path {
                Some(path) => path,
                None => default_config_path()?,
            };
            match command {
                ConfigCommand::Show => {
                    let config = load_config(&path)?;
                    println!("Configuración: {}", path.display());
                    println!("bitrate_kbps = {}", config.bitrate_kbps);
                    println!("format = {}", config.format);
                    println!(
                        "output_directory = {}",
                        config.output_directory.as_deref().map_or_else(
                            || "ninguna".to_owned(),
                            |value| value.display().to_string()
                        )
                    );
                    println!("filename_template = {}", config.filename_template);
                    println!("target_lufs = {}", config.target_lufs);
                    println!("normalize = {}", config.normalize);
                    println!("clean_tags = {}", config.clean_tags);
                    println!("copy_covers = {}", config.copy_covers);
                    println!("theme = {}", config.theme);
                }
                ConfigCommand::Path => println!("{}", path.display()),
                ConfigCommand::Set { key, value } => {
                    let current = load_config(&path)?;
                    let updated = set_config_value(current, &key, &value)?;
                    save_config(&updated, &path)?;
                    println!("Ajuste guardado: {key} = {value} ({})", path.display());
                }
                ConfigCommand::Reset { yes } => {
                    if !yes {
                        return Err(CoreError::InvalidInput(
                            "Confirma la restauración de ajustes con --yes.".to_owned(),
                        )
                        .into());
                    }
                    save_config(&AppConfig::default(), &path)?;
                    println!("Configuración restaurada: {}", path.display());
                }
            }
        }
        Command::Compare {
            original,
            converted,
            database,
            bitrate_original,
            bitrate_convertido,
            ffmpeg,
            report,
        } => {
            if let Some(database) = database {
                let savings = library_conversion_savings(&database)?;
                println!("Pistas comparadas: {}", savings.tracks);
                println!("Originales: {} bytes", savings.original_bytes);
                println!("Convertidas: {} bytes", savings.converted_bytes);
                println!("Ahorro total: {} bytes", savings.saved_bytes);
                if let Some(percent) = savings.reduction_percent {
                    println!("Reducción total: {percent:.2}%");
                } else {
                    println!("Reducción total: no disponible (los originales están vacíos).");
                }
                if let Some(report) = report {
                    write_report(&report, &[savings], report_format(&report), false)?;
                    println!("Informe guardado: {}", report.display());
                }
            } else {
                let original = original.ok_or_else(|| {
                    CoreError::InvalidInput(
                        "Indica ORIGINAL CONVERTIDO o usa --database para el ahorro de biblioteca."
                            .to_owned(),
                    )
                })?;
                let converted = converted.ok_or_else(|| {
                    CoreError::InvalidInput("Indica la ruta del archivo convertido.".to_owned())
                })?;
                let mut result = compare_audio_files(&original, &converted, Some(&ffmpeg))?;
                result.original_bitrate_kbps = bitrate_original;
                result.converted_bitrate_kbps = bitrate_convertido;
                println!("Original: {} bytes", result.original_bytes);
                println!("Convertido: {} bytes", result.converted_bytes);
                println!("Ahorro: {} bytes", result.saved_bytes);
                if let Some(percent) = result.reduction_percent {
                    println!("Reducción: {percent:.2}%");
                } else {
                    println!("Reducción: no disponible (el original está vacío).");
                }
                if let (Some(original), Some(converted)) =
                    (result.original_bitrate_kbps, result.converted_bitrate_kbps)
                {
                    println!("Bitrate: {original} -> {converted} kbps");
                }
                if let Some(distance) = result.spectral_difference {
                    println!("Diferencia espectral: {distance:.6}");
                }
                if let Some(delta) = result.loudness_delta_lufs {
                    println!("Diferencia de loudness: {delta:+.2} LUFS");
                }
                if let Some(report) = report {
                    write_report(&report, &[result], report_format(&report), false)?;
                    println!("Informe guardado: {}", report.display());
                }
            }
        }
        Command::Duplicates { command } => match command {
            DuplicatesCommand::Scan {
                folder,
                mode,
                tolerancia,
                fpcalc,
            } => {
                let paths = discover_audio_files(&folder)?;
                let groups = find_duplicates_with_options(
                    &paths,
                    mode.into(),
                    tolerancia,
                    fpcalc.as_deref(),
                )?;
                if groups.is_empty() {
                    println!("No se encontraron duplicados.");
                }
                for (index, group) in groups.iter().enumerate() {
                    println!("Grupo {} ({} archivos):", index + 1, group.paths.len());
                    for path in &group.paths {
                        println!("  {}", path.display());
                    }
                }
            }
            DuplicatesCommand::Move {
                source,
                destination,
                papelera,
                dry_run,
            } => {
                let destination = destination.unwrap_or_else(|| {
                    source
                        .parent()
                        .unwrap_or_else(|| std::path::Path::new("."))
                        .join("duplicados")
                });
                let result = move_duplicate(&source, &destination, papelera, dry_run)?;
                let status = if dry_run { "Planificado" } else { "Movido" };
                if result.sent_to_trash {
                    println!("{status}: {} -> papelera", result.source.display());
                } else if let Some(destination) = result.destination {
                    println!(
                        "{status}: {} -> {}",
                        result.source.display(),
                        destination.display()
                    );
                }
            }
        },
        Command::Cue { command } => match command {
            CueCommand::Split {
                cue,
                output_dir,
                image,
                cover,
                template,
                kbps,
                ffmpeg,
                dry_run,
            } => {
                let results = split_cue(&CueSplitOptions {
                    cue_path: cue,
                    output_dir,
                    image_path: image,
                    cover_path: cover,
                    template,
                    bitrate_kbps: kbps,
                    ffmpeg,
                    dry_run,
                })?;
                for result in results {
                    println!(
                        "{:?}: pista {} «{}» -> {}{}",
                        result.status,
                        result.track_number,
                        result.title,
                        result.destination.display(),
                        result
                            .error
                            .map(|error| format!(" ({error})"))
                            .unwrap_or_default()
                    );
                }
            }
        },
        Command::Covers { command } => match command {
            CoversCommand::Extract {
                audio,
                destination,
                dry_run,
            } => {
                if audio.is_dir() {
                    extract_covers_from_folder(&audio, &destination, dry_run)?;
                } else {
                    match extract_cover(&audio, &destination, dry_run)? {
                        Some(result) => println!(
                            "{}: carátula {} {}",
                            if dry_run { "Simulado" } else { "Extraída" },
                            result.image.unwrap_or_default().display(),
                            audio.display()
                        ),
                        None => println!("La pista no contiene carátula."),
                    }
                }
            }
            CoversCommand::Embed {
                source,
                image,
                replace,
                backup,
                report,
                dry_run,
            } => {
                let paths = collect_audio_paths(&source)?;
                if backup && !dry_run {
                    let backup = create_backup(&paths, None, "covers-embed")?;
                    println!("Copia de seguridad: {}", backup.directory.display());
                }
                let mut rows = Vec::with_capacity(paths.len());
                let mut changed = 0;
                let mut failures = 0;
                for audio in &paths {
                    let has_cover = match find_missing_covers(std::slice::from_ref(audio)) {
                        Ok(missing) => missing.is_empty(),
                        Err(error) => {
                            failures += 1;
                            eprintln!(
                                "Error al comprobar la carátula de {}: {error}",
                                audio.display()
                            );
                            rows.push(serde_json::json!({
                                "path": audio.display().to_string(),
                                "status": "error",
                                "error": error.to_string(),
                            }));
                            continue;
                        }
                    };
                    if has_cover && !replace {
                        println!("Sin cambios: {} ya tiene carátula.", audio.display());
                        rows.push(serde_json::json!({
                            "path": audio.display().to_string(),
                            "status": "ya tenía carátula",
                        }));
                        continue;
                    }
                    match embed_cover(audio, &image, dry_run) {
                        Ok(result) => {
                            changed += usize::from(result.changed);
                            let status = if result.changed {
                                if dry_run { "planificada" } else { "insertada" }
                            } else {
                                "sin cambios"
                            };
                            println!("Carátula {status}: {}", audio.display());
                            rows.push(serde_json::json!({
                                "path": audio.display().to_string(),
                                "status": status,
                            }));
                        }
                        Err(error) => {
                            failures += 1;
                            eprintln!("Error al insertar carátula en {}: {error}", audio.display());
                            rows.push(serde_json::json!({
                                "path": audio.display().to_string(),
                                "status": "error",
                                "error": error.to_string(),
                            }));
                        }
                    }
                }
                if let Some(report) = report {
                    write_report(&report, &rows, report_format(&report), dry_run)?;
                    println!(
                        "Informe {}: {}",
                        if dry_run { "previsto" } else { "guardado" },
                        report.display()
                    );
                }
                println!(
                    "{}: {changed} de {} archivo(s); errores: {failures}.",
                    if dry_run {
                        "Carátulas que se insertarían"
                    } else {
                        "Carátulas insertadas"
                    },
                    paths.len()
                );
                if failures > 0 {
                    return Err(CoreError::InvalidInput(format!(
                        "Falló la inserción de carátulas en {failures} archivo(s)."
                    ))
                    .into());
                }
            }
            CoversCommand::Remove {
                source,
                backup,
                report,
                dry_run,
            } => {
                let paths = collect_audio_paths(&source)?;
                if backup && !dry_run {
                    let backup = create_backup(&paths, None, "covers-remove")?;
                    println!("Copia de seguridad: {}", backup.directory.display());
                }
                let mut rows = Vec::with_capacity(paths.len());
                let mut changed = 0;
                let mut failures = 0;
                for audio in &paths {
                    match remove_covers(audio, dry_run) {
                        Ok(result) => {
                            changed += usize::from(result.changed);
                            let status = if result.changed {
                                if dry_run {
                                    "se eliminaría"
                                } else {
                                    "eliminada"
                                }
                            } else {
                                "sin carátula"
                            };
                            println!("Carátula {status}: {}", audio.display());
                            rows.push(serde_json::json!({
                                "path": audio.display().to_string(),
                                "status": status,
                            }));
                        }
                        Err(error) => {
                            failures += 1;
                            eprintln!("Error al quitar carátula de {}: {error}", audio.display());
                            rows.push(serde_json::json!({
                                "path": audio.display().to_string(),
                                "status": "error",
                                "error": error.to_string(),
                            }));
                        }
                    }
                }
                if let Some(report) = report {
                    write_report(&report, &rows, report_format(&report), dry_run)?;
                    println!(
                        "Informe {}: {}",
                        if dry_run { "previsto" } else { "guardado" },
                        report.display()
                    );
                }
                println!(
                    "{}: {changed} de {} archivo(s); errores: {failures}.",
                    if dry_run {
                        "Carátulas que se eliminarían"
                    } else {
                        "Carátulas eliminadas"
                    },
                    paths.len()
                );
                if failures > 0 {
                    return Err(CoreError::InvalidInput(format!(
                        "Falló la eliminación de carátulas en {failures} archivo(s)."
                    ))
                    .into());
                }
            }
            CoversCommand::Missing { folder } => {
                let files = discover_audio_files(&folder)?;
                let missing = find_missing_covers(&files)?;
                if missing.is_empty() {
                    println!("Todas las pistas tienen carátula.");
                }
                for entry in missing {
                    println!("{}", entry.audio.display());
                }
            }
            CoversCommand::Resize {
                source,
                destination,
                width,
                height,
                quality,
                dry_run,
            } => {
                if source.is_dir() {
                    resize_covers_from_folder(
                        &source,
                        &destination,
                        width,
                        height,
                        quality,
                        dry_run,
                    )?;
                } else {
                    let result =
                        resize_cover(&source, &destination, width, height, quality, dry_run)?;
                    println!(
                        "{}: {}x{} -> {}x{} ({})",
                        if dry_run {
                            "Planificado"
                        } else {
                            "Redimensionado"
                        },
                        result.original_dimensions.0,
                        result.original_dimensions.1,
                        result.output_dimensions.0,
                        result.output_dimensions.1,
                        result.destination.display()
                    );
                }
            }
            CoversCommand::Fetch {
                source,
                cache,
                timeout,
                all,
                backup,
                report,
                dry_run,
            } => {
                let paths = if source.is_file() {
                    if opusmate_core::formats::AudioFormat::from_path(&source).is_some() {
                        vec![source.clone()]
                    } else {
                        return Err(CoreError::InvalidInput(format!(
                            "El archivo no tiene un formato de audio compatible: {}",
                            source.display()
                        ))
                        .into());
                    }
                } else if source.is_dir() {
                    discover_audio_files(&source)?
                } else {
                    return Err(CoreError::InvalidInput(format!(
                        "La ruta no existe: {}",
                        source.display()
                    ))
                    .into());
                };
                if paths.is_empty() {
                    return Err(CoreError::InvalidInput(
                        "No se encontraron archivos de audio.".to_owned(),
                    )
                    .into());
                }
                let candidates = if all {
                    paths
                } else {
                    find_missing_covers(&paths)?
                        .into_iter()
                        .map(|entry| entry.audio)
                        .collect()
                };
                if candidates.is_empty() {
                    println!("Todas las pistas ya tienen carátula.");
                    if let Some(report) = report {
                        write_report(
                            &report,
                            &Vec::<serde_json::Value>::new(),
                            report_format(&report),
                            false,
                        )?;
                        println!("Informe guardado: {}", report.display());
                    }
                    return Ok(());
                }
                if dry_run {
                    println!(
                        "Se buscaría carátula para {} archivo(s); no se consultó la red.",
                        candidates.len()
                    );
                    if let Some(report) = report {
                        let rows: Vec<_> = candidates
                            .iter()
                            .map(|path| {
                                serde_json::json!({
                                    "path": path.display().to_string(),
                                    "status": "planificado",
                                })
                            })
                            .collect();
                        let plan = write_report(&report, &rows, report_format(&report), true)?;
                        println!(
                            "Informe planificado: {} ({} registro(s), no se escribió por --dry-run).",
                            plan.path.display(),
                            plan.records
                        );
                    }
                    return Ok(());
                }
                if backup {
                    let backup = create_backup(&candidates, None, "covers-fetch")?;
                    println!("Copia de seguridad: {}", backup.directory.display());
                }
                let cache = cache.unwrap_or_else(default_cover_cache_path);
                let mut rows = Vec::with_capacity(candidates.len());
                let mut found = 0;
                let mut failures = 0;
                for audio in &candidates {
                    match fetch_cover(
                        audio,
                        &cache,
                        std::time::Duration::from_secs(timeout),
                        false,
                    ) {
                        Ok(result) => {
                            found += usize::from(result.changed);
                            let status = if result.already_present {
                                "ya tenía carátula"
                            } else if result.changed {
                                "descargada e insertada"
                            } else {
                                "sin resultados"
                            };
                            println!("{}: {}", audio.display(), status);
                            rows.push(serde_json::json!({
                                "path": audio.display().to_string(),
                                "status": status,
                            }));
                        }
                        Err(error) => {
                            failures += 1;
                            eprintln!("Error al buscar carátula para {}: {error}", audio.display());
                            rows.push(serde_json::json!({
                                "path": audio.display().to_string(),
                                "status": "error",
                                "error": error.to_string(),
                            }));
                        }
                    }
                }
                if let Some(report) = report {
                    write_report(&report, &rows, report_format(&report), false)?;
                    println!("Informe guardado: {}", report.display());
                }
                println!(
                    "Carátulas insertadas: {found} de {} archivo(s); errores: {failures}.",
                    candidates.len()
                );
                if failures > 0 {
                    return Err(CoreError::InvalidInput(format!(
                        "Falló la búsqueda de carátulas en {failures} archivo(s)."
                    ))
                    .into());
                }
            }
        },
        Command::Watermarks { command } => match command {
            WatermarksCommand::Scan {
                folder,
                rules,
                filenames,
            } => {
                let rules = load_watermark_rules(rules.as_deref())?;
                let paths = discover_audio_files(&folder)?;
                let hits = detect_watermarks(&paths, &rules, filenames)?;
                if hits.is_empty() {
                    println!("No se detectaron marcas de agua.");
                }
                for hit in hits {
                    println!(
                        "{} | {} | {} | {}",
                        hit.path.display(),
                        hit.field,
                        hit.reason,
                        hit.text
                    );
                }
            }
            WatermarksCommand::Clean {
                folder,
                rules,
                filenames,
                dry_run,
            } => {
                let rules = load_watermark_rules(rules.as_deref())?;
                let paths = discover_audio_files(&folder)?;
                for result in apply_watermarks(&paths, &rules, filenames, dry_run)? {
                    println!(
                        "{}: {} campo(s) limpiado(s){}",
                        result.path.display(),
                        result.fields.len(),
                        result
                            .renamed_to
                            .map(|path| format!("; nombre -> {}", path.display()))
                            .unwrap_or_default()
                    );
                }
            }
        },
        Command::Normalize {
            opus,
            target_lufs,
            ffmpeg,
            dry_run,
        } => {
            let target_lufs = match target_lufs {
                Some(target) => target,
                None => f64::from(load_config(&default_config_path()?)?.target_lufs),
            };
            let measured_lufs = analyze_audio(&opus, Some(&ffmpeg))?
                .integrated_lufs
                .ok_or_else(|| {
                    CoreError::InvalidInput(
                        "No se pudo medir el loudness integrado de la pista.".to_owned(),
                    )
                })?;
            let gain = gain_for_target_lufs(measured_lufs, target_lufs)?;
            let result = apply_opus_gain(&opus, gain, dry_run)?;
            println!(
                "{}: LUFS {:.1} -> {:.1}; ganancia R128 {:.2} dB",
                if dry_run {
                    "Planificado"
                } else {
                    "Normalizado"
                },
                measured_lufs,
                target_lufs,
                result.gain_db
            );
        }
        Command::Metadata { command } => match command {
            MetadataCommand::Edit {
                source,
                artist,
                album,
                albumartist,
                title,
                genre,
                year,
                track,
                comment,
                clear_fields,
                backup,
                report,
                dry_run,
            } => {
                let mut updates = TagUpdates::new();
                for (field, value) in [
                    ("artist", artist),
                    ("album", album),
                    ("albumartist", albumartist),
                    ("title", title),
                    ("genre", genre),
                    ("year", year),
                    ("track", track),
                    ("comment", comment),
                ] {
                    if let Some(value) = value {
                        updates.insert(field.to_owned(), Some(value));
                    }
                }
                for field in clear_fields {
                    updates.insert(field, None);
                }
                if updates.is_empty() {
                    return Err(CoreError::InvalidInput(
                        "Indica campos con --artist, --title, etc. o usa --clear.".to_owned(),
                    )
                    .into());
                }
                let paths = if source.is_file()
                    && opusmate_core::formats::AudioFormat::from_path(&source).is_some()
                {
                    vec![source]
                } else if source.is_dir() {
                    discover_audio_files(&source)?
                } else {
                    return Err(CoreError::InvalidInput(format!(
                        "La ruta no es una pista de audio ni una carpeta: {}",
                        source.display()
                    ))
                    .into());
                };
                if paths.is_empty() {
                    return Err(CoreError::InvalidInput(
                        "No se encontraron archivos de audio.".to_owned(),
                    )
                    .into());
                }
                if backup && !dry_run {
                    let backup = create_backup(&paths, None, "metadata-edit")?;
                    println!("Copia de seguridad: {}", backup.directory.display());
                }
                let mut rows = Vec::with_capacity(paths.len());
                let mut changed = 0;
                let mut errors = 0;
                for path in &paths {
                    match write_tags(path, &updates, dry_run) {
                        Ok(result) => {
                            changed += usize::from(result.changed);
                            println!(
                                "{}: {}",
                                if result.changed {
                                    if dry_run {
                                        "Se modificaría"
                                    } else {
                                        "Modificado"
                                    }
                                } else {
                                    "Sin cambios"
                                },
                                path.display()
                            );
                            rows.push(serde_json::json!({
                                        "path": path.display().to_string(),
                                "updated": result.updated,
                                "removed": result.removed,
                                "error": null,
                            }));
                        }
                        Err(error) => {
                            errors += 1;
                            eprintln!("Error en {}: {error}", path.display());
                            rows.push(serde_json::json!({
                                "path": path.display().to_string(),
                                "updated": [],
                                "removed": [],
                                "error": error.to_string(),
                            }));
                        }
                    }
                }
                if let Some(report) = report {
                    write_report(&report, &rows, report_format(&report), dry_run)?;
                    println!(
                        "Informe {}: {}",
                        if dry_run { "previsto" } else { "guardado" },
                        report.display()
                    );
                }
                println!(
                    "{} de {} pista(s) con cambios; {} error(es).",
                    changed,
                    paths.len(),
                    errors
                );
                if errors > 0 {
                    return Err(CoreError::InvalidInput(format!(
                        "No se pudieron editar {errors} pista(s)."
                    ))
                    .into());
                }
            }
            MetadataCommand::Normalize {
                folder,
                fields,
                rules,
                dry_run,
            } => {
                let rules = match rules {
                    Some(path) => TextRules::from_file(&path)?,
                    None => TextRules::default(),
                };
                let paths = discover_audio_files(&folder)?;
                let changes = normalize_tags(&paths, &fields, &rules, dry_run)?;
                println!("{} cambio(s) de metadatos.", changes.len());
                for change in changes {
                    println!(
                        "{} | {}: {} -> {}",
                        change.path.display(),
                        change.field,
                        change.before,
                        change.after
                    );
                }
            }
            MetadataCommand::Autofill {
                folder,
                pattern,
                overwrite,
                dry_run,
            } => {
                let paths = discover_audio_files(&folder)?;
                for result in autofill_from_filename(&paths, &pattern, overwrite, dry_run)? {
                    println!(
                        "{}: {}{}",
                        result.path.display(),
                        result.fields.join(", "),
                        result
                            .error
                            .map(|error| format!(" ({error})"))
                            .unwrap_or_default()
                    );
                }
            }
            MetadataCommand::Incomplete { folder, fields } => {
                let paths = discover_audio_files(&folder)?;
                for result in find_incomplete(&paths, &fields)? {
                    println!(
                        "{}: {}",
                        result.path.display(),
                        result.missing_fields.join(", ")
                    );
                }
            }
            MetadataCommand::Prune {
                folder,
                fields,
                dry_run,
            } => {
                let paths = discover_audio_files(&folder)?;
                let fields = (!fields.is_empty()).then_some(fields.as_slice());
                for (path, removed) in prune_tags(&paths, fields, dry_run)? {
                    println!("{}: {}", path.display(), removed.join(", "));
                }
            }
            MetadataCommand::Rename {
                folder,
                template,
                dry_run,
            } => {
                let paths = discover_audio_files(&folder)?;
                let template = match template {
                    Some(template) => template,
                    None => load_config(&default_config_path()?)?.filename_template,
                };
                for result in rename_from_tags(&paths, &template, dry_run)? {
                    println!(
                        "{} -> {}{}",
                        result.source.display(),
                        result.destination.display(),
                        result
                            .error
                            .map(|error| format!(" ({error})"))
                            .unwrap_or_default()
                    );
                }
            }
        },
    }
    Ok(())
}

fn print_scan_summary(result: opusmate_core::library::LibraryScanSummary) {
    println!(
        "Escaneo completado: {} archivo(s), {} nuevo(s), {} modificado(s), {} sin cambios, {} con avisos.",
        result.total, result.added, result.updated, result.unchanged, result.warnings
    );
}

fn load_watermark_rules(path: Option<&std::path::Path>) -> CoreResult<WatermarkRules> {
    match path {
        Some(path) => WatermarkRules::from_file(path),
        None => Ok(WatermarkRules::default()),
    }
}

fn resolve_cli_quality(quality: Option<Quality>, kbps: Option<u16>) -> CoreResult<BitrateChoice> {
    if quality.is_some() || kbps.is_some() {
        return resolve_quality_choice(quality, kbps, DEFAULT_BITRATE_KBPS);
    }
    let config = load_config(&default_config_path()?)?;
    resolve_quality_choice(None, None, config.bitrate_kbps)
}

fn resolve_cli_copy_covers() -> CoreResult<bool> {
    Ok(load_config(&default_config_path()?)?.copy_covers)
}

fn resolve_cli_clean_tags() -> CoreResult<bool> {
    Ok(load_config(&default_config_path()?)?.clean_tags)
}

fn resolve_cli_normalize() -> CoreResult<bool> {
    Ok(load_config(&default_config_path()?)?.normalize)
}

fn resolve_cli_target_lufs() -> CoreResult<f32> {
    Ok(load_config(&default_config_path()?)?.target_lufs)
}

fn resolve_cli_format(format: Option<Format>) -> CoreResult<OutputFormat> {
    if let Some(format) = format {
        return Ok(format.into());
    }
    let config = load_config(&default_config_path()?)?;
    match config.format.as_str() {
        "opus" => Ok(OutputFormat::Opus),
        "mp3" => Ok(OutputFormat::Mp3),
        "aac" => Ok(OutputFormat::Aac),
        "flac" => Ok(OutputFormat::Flac),
        _ => Err(CoreError::InvalidInput(format!(
            "Formato de salida no válido en la configuración: {}.",
            config.format
        ))),
    }
}

fn resolve_cli_destination(
    source: &Path,
    destination: Option<PathBuf>,
    format: OutputFormat,
) -> CoreResult<PathBuf> {
    if let Some(destination) = destination {
        return Ok(destination);
    }
    let config = load_config(&default_config_path()?)?;
    let output_root = config.output_directory.ok_or_else(|| {
        CoreError::InvalidInput(
            "Indica una ruta de salida o configura output_directory.".to_owned(),
        )
    })?;
    output_destination(source, &output_root, format)
}

fn output_destination(
    source: &Path,
    output_root: &Path,
    format: OutputFormat,
) -> CoreResult<PathBuf> {
    let filename = source.file_name().ok_or_else(|| {
        CoreError::InvalidInput("No se pudo obtener el nombre del archivo de entrada.".to_owned())
    })?;
    let mut destination = output_root.join(filename);
    destination.set_extension(format.extension());
    Ok(destination)
}

fn resolve_cli_output_root(destination: Option<PathBuf>) -> CoreResult<PathBuf> {
    if let Some(destination) = destination {
        return Ok(destination);
    }
    load_config(&default_config_path()?)?
        .output_directory
        .ok_or_else(|| {
            CoreError::InvalidInput(
                "Indica una carpeta de salida o configura output_directory.".to_owned(),
            )
        })
}

fn resolve_quality_choice(
    quality: Option<Quality>,
    kbps: Option<u16>,
    configured_kbps: u16,
) -> CoreResult<BitrateChoice> {
    match quality {
        Some(quality) => quality.resolve(kbps),
        None if kbps.is_some() => Err(CoreError::InvalidInput(
            "Usa --quality custom junto con --kbps.".to_owned(),
        )),
        None => Ok(BitrateChoice::Preset(configured_kbps)),
    }
}

fn collect_audio_paths(source: &Path) -> CoreResult<Vec<PathBuf>> {
    let paths = if source.is_file() {
        if opusmate_core::formats::AudioFormat::from_path(source).is_some() {
            vec![source.to_path_buf()]
        } else {
            return Err(CoreError::InvalidInput(format!(
                "El archivo no tiene un formato de audio compatible: {}",
                source.display()
            )));
        }
    } else if source.is_dir() {
        discover_audio_files(source)?
    } else {
        return Err(CoreError::InvalidInput(format!(
            "La ruta no existe: {}",
            source.display()
        )));
    };
    if paths.is_empty() {
        return Err(CoreError::InvalidInput(
            "No se encontraron archivos de audio.".to_owned(),
        ));
    }
    Ok(paths)
}

fn extract_covers_from_folder(
    source_root: &Path,
    destination_root: &Path,
    dry_run: bool,
) -> CoreResult<()> {
    let paths = collect_audio_paths(source_root)?;
    if paths.is_empty() {
        return Err(CoreError::InvalidInput(format!(
            "No se encontraron archivos de audio en {}.",
            source_root.display()
        )));
    }

    let mut failures = 0;
    for audio in paths {
        let extension = match cover_extension(&audio) {
            Ok(Some(extension)) => extension,
            Ok(None) => {
                println!("Sin carátula: {}", audio.display());
                continue;
            }
            Err(error) => {
                failures += 1;
                eprintln!(
                    "No se pudo leer la carátula de {}: {error}",
                    audio.display()
                );
                continue;
            }
        };
        let relative = audio.strip_prefix(source_root).map_err(|error| {
            CoreError::InvalidInput(format!(
                "No se pudo establecer la ruta relativa de {}: {error}",
                audio.display()
            ))
        })?;
        let mut destination = destination_root.join(relative);
        destination.set_extension(extension);
        if destination.exists() {
            failures += 1;
            eprintln!(
                "No se sobrescribió la carátula existente: {}",
                destination.display()
            );
            continue;
        }
        match extract_cover(&audio, &destination, dry_run) {
            Ok(Some(_)) => println!(
                "{}: carátula {} {}",
                if dry_run { "Planificada" } else { "Extraída" },
                destination.display(),
                audio.display()
            ),
            Ok(None) => println!("Sin carátula: {}", audio.display()),
            Err(error) => {
                failures += 1;
                eprintln!(
                    "No se pudo extraer la carátula de {}: {error}",
                    audio.display()
                );
            }
        }
    }
    if failures > 0 {
        return Err(CoreError::InvalidInput(format!(
            "No se pudieron extraer {failures} carátula(s)."
        )));
    }
    Ok(())
}

fn collect_image_paths(source: &Path) -> CoreResult<Vec<PathBuf>> {
    let is_image = |path: &Path| {
        path.extension().is_some_and(|extension| {
            matches!(
                extension.to_string_lossy().to_ascii_lowercase().as_str(),
                "jpg" | "jpeg" | "png" | "webp"
            )
        })
    };
    if source.is_file() {
        return if is_image(source) {
            Ok(vec![source.to_path_buf()])
        } else {
            Err(CoreError::InvalidInput(format!(
                "La imagen debe ser JPEG, PNG o WebP: {}",
                source.display()
            )))
        };
    }

    let mut paths = Vec::new();
    for entry in walkdir::WalkDir::new(source).follow_links(false) {
        let entry = entry.map_err(|error| {
            CoreError::InvalidInput(format!("No se pudo recorrer {}: {error}", source.display()))
        })?;
        if entry.file_type().is_file() && is_image(entry.path()) {
            paths.push(entry.into_path());
        }
    }
    paths.sort();
    Ok(paths)
}

fn resize_covers_from_folder(
    source_root: &Path,
    destination_root: &Path,
    width: u32,
    height: u32,
    quality: u8,
    dry_run: bool,
) -> CoreResult<()> {
    let paths = collect_image_paths(source_root)?;
    if paths.is_empty() {
        return Err(CoreError::InvalidInput(format!(
            "No se encontraron imágenes JPEG, PNG o WebP en {}.",
            source_root.display()
        )));
    }

    let mut failures = 0;
    for source in paths {
        let relative = source.strip_prefix(source_root).map_err(|error| {
            CoreError::InvalidInput(format!(
                "No se pudo establecer la ruta relativa de {}: {error}",
                source.display()
            ))
        })?;
        let destination = destination_root.join(relative);
        if destination.exists() {
            failures += 1;
            eprintln!(
                "No se sobrescribió la carátula existente: {}",
                destination.display()
            );
            continue;
        }
        match resize_cover(&source, &destination, width, height, quality, dry_run) {
            Ok(result) => println!(
                "{}: {}x{} -> {}x{} ({})",
                if dry_run {
                    "Planificado"
                } else {
                    "Redimensionado"
                },
                result.original_dimensions.0,
                result.original_dimensions.1,
                result.output_dimensions.0,
                result.output_dimensions.1,
                result.destination.display()
            ),
            Err(error) => {
                failures += 1;
                eprintln!("No se pudo redimensionar {}: {error}", source.display());
            }
        }
    }
    if failures > 0 {
        return Err(CoreError::InvalidInput(format!(
            "No se pudieron redimensionar {failures} carátula(s)."
        )));
    }
    Ok(())
}

fn report_format(path: &Path) -> ReportFormat {
    let extension = path
        .extension()
        .map(|extension| extension.to_string_lossy());
    if extension.as_deref().is_some_and(|extension| {
        extension.eq_ignore_ascii_case("html") || extension.eq_ignore_ascii_case("htm")
    }) {
        ReportFormat::Html
    } else if extension
        .as_deref()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("csv"))
    {
        ReportFormat::Csv
    } else {
        ReportFormat::Json
    }
}

fn default_config_path() -> CoreResult<PathBuf> {
    if let Some(path) = std::env::var_os("OPUSMATE_CONFIG") {
        return Ok(PathBuf::from(path));
    }
    if let Some(appdata) = std::env::var_os("APPDATA") {
        return Ok(PathBuf::from(appdata).join("opusmate").join("config.toml"));
    }
    let config_root = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .or_else(|| std::env::var_os("USERPROFILE"))
                .map(|home| PathBuf::from(home).join(".config"))
        })
        .ok_or_else(|| {
            CoreError::InvalidInput(
                "No se pudo determinar la carpeta de configuración; usa --path.".to_owned(),
            )
        })?;
    Ok(config_root.join("opusmate").join("config.toml"))
}

fn set_config_value(mut config: AppConfig, key: &str, value: &str) -> CoreResult<AppConfig> {
    let key = key.trim().to_ascii_lowercase();
    match key.as_str() {
        "bitrate" | "bitrate_kbps" => {
            config.bitrate_kbps = value.parse().map_err(|_| {
                CoreError::InvalidInput("bitrate_kbps debe ser un entero.".to_owned())
            })?;
        }
        "format" => config.format = value.trim().to_ascii_lowercase(),
        "output" | "output_directory" => {
            config.output_directory = if value.trim().is_empty()
                || matches!(
                    value.trim().to_ascii_lowercase().as_str(),
                    "none" | "ninguno"
                ) {
                None
            } else {
                Some(PathBuf::from(value))
            };
        }
        "template" | "filename_template" => config.filename_template = value.to_owned(),
        "target_lufs" => {
            config.target_lufs = value.parse().map_err(|_| {
                CoreError::InvalidInput("target_lufs debe ser un número.".to_owned())
            })?;
        }
        "normalize" => config.normalize = parse_bool_setting(key.as_str(), value)?,
        "clean_tags" => config.clean_tags = parse_bool_setting(key.as_str(), value)?,
        "copy_covers" => config.copy_covers = parse_bool_setting(key.as_str(), value)?,
        "theme" => config.theme = value.trim().to_ascii_lowercase(),
        _ => {
            return Err(CoreError::InvalidInput(format!(
                "Ajuste desconocido «{key}». Opciones: bitrate_kbps, format, output_directory, filename_template, target_lufs, normalize, clean_tags, copy_covers, theme."
            )));
        }
    }
    config.validate()?;
    Ok(config)
}

fn parse_bool_setting(name: &str, value: &str) -> CoreResult<bool> {
    match value.trim().to_ascii_lowercase().as_str() {
        "true" | "yes" | "si" | "sí" | "1" | "on" => Ok(true),
        "false" | "no" | "0" | "off" => Ok(false),
        _ => Err(CoreError::InvalidInput(format!(
            "{name} debe ser true o false."
        ))),
    }
}

fn main() {
    if let Err(error) = run() {
        eprintln!("Error: {error}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_values_are_parsed_and_validated() {
        let config = set_config_value(AppConfig::default(), "theme", "light").unwrap();
        assert_eq!(config.theme, "light");

        let config = set_config_value(config, "normalize", "no").unwrap();
        assert!(!config.normalize);
        assert!(set_config_value(config, "target_lufs", "0").is_err());
    }

    #[test]
    fn config_rejects_unknown_keys_and_invalid_boolean_values() {
        let config = AppConfig::default();
        assert!(set_config_value(config.clone(), "unrecognized", "value").is_err());
        assert!(set_config_value(config, "clean_tags", "sometimes").is_err());
    }

    #[test]
    fn configured_bitrate_is_used_when_no_quality_option_is_given() {
        assert!(matches!(
            resolve_quality_choice(None, None, 192).unwrap(),
            BitrateChoice::Preset(192)
        ));
        assert!(resolve_quality_choice(None, Some(192), 192).is_err());
        assert!(matches!(
            resolve_quality_choice(Some(Quality::Kbps96), None, 192).unwrap(),
            BitrateChoice::Preset(96)
        ));
    }

    #[test]
    fn explicit_format_overrides_configured_format() {
        assert_eq!(
            resolve_cli_format(Some(Format::Flac)).unwrap(),
            OutputFormat::Flac
        );
    }

    #[test]
    fn configured_output_destination_uses_format_extension() {
        assert_eq!(
            output_destination(
                Path::new("source.wav"),
                Path::new("output"),
                OutputFormat::Aac
            )
            .unwrap(),
            PathBuf::from("output").join("source.m4a")
        );
    }
}
