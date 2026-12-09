use std::path::PathBuf;

use clap::{Parser, Subcommand, ValueEnum};
use opusmate_core::bitrate::{BitrateChoice, plan_bitrate};
use opusmate_core::library::scan_library;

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
    /// Calcula un bitrate de salida sin abrir ni modificar audio.
    Bitrate {
        #[arg(value_enum)]
        quality: Quality,
        #[arg(long)]
        source_kbps: Option<u16>,
        #[arg(long, default_value_t = false)]
        source_lossless: bool,
        #[arg(long, default_value_t = false)]
        lossless_output: bool,
    },
    /// Registra archivos de audio nuevos o modificados en SQLite.
    LibraryScan {
        folder: PathBuf,
        #[arg(long, default_value = "opusmate-library.sqlite3")]
        database: PathBuf,
    },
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
    Auto,
}

impl From<Quality> for BitrateChoice {
    fn from(value: Quality) -> Self {
        match value {
            Quality::Kbps64 => Self::Preset(64),
            Quality::Kbps96 => Self::Preset(96),
            Quality::Kbps128 => Self::Preset(128),
            Quality::Kbps160 => Self::Preset(160),
            Quality::Kbps192 => Self::Preset(192),
            Quality::Kbps256 => Self::Preset(256),
            Quality::Auto => Self::Auto,
        }
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    match Cli::parse().command {
        Command::Bitrate {
            quality,
            source_kbps,
            source_lossless,
            lossless_output,
        } => {
            let plan = plan_bitrate(
                quality.into(),
                source_kbps,
                source_lossless,
                lossless_output,
            )?;
            println!("Bitrate de salida: {} kbps", plan.bitrate_kbps);
            if let Some(warning) = plan.warning_es {
                eprintln!("Aviso: {warning}");
            }
        }
        Command::LibraryScan { folder, database } => {
            let result = scan_library(&folder, &database)?;
            println!(
                "Escaneo completado: {} archivo(s), {} nuevo(s), {} modificado(s), {} sin cambios.",
                result.total, result.added, result.updated, result.unchanged
            );
        }
    }
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("Error: {error}");
        std::process::exit(1);
    }
}
