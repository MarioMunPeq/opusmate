use std::ffi::OsString;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Output, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::bitrate::{BitrateChoice, BitratePlan, plan_bitrate};
use crate::error::io_error;
use crate::formats::{AudioFormat, OutputFormat};
use crate::{CoreError, Result};

#[derive(Debug, Clone)]
pub struct ConversionOptions {
    pub source: PathBuf,
    pub destination: PathBuf,
    pub format: OutputFormat,
    pub quality: BitrateChoice,
    pub source_kbps: Option<u16>,
    pub source_is_lossless: bool,
    pub copy_covers: bool,
    pub clean_tags: bool,
    pub normalize: bool,
    pub target_lufs: f32,
    pub ffmpeg: PathBuf,
    pub dry_run: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConversionStatus {
    Converted,
    Skipped,
    Planned,
}

impl std::fmt::Display for ConversionStatus {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let label = match self {
            Self::Converted => "Convertido",
            Self::Skipped => "Omitido",
            Self::Planned => "Simulado",
        };
        formatter.write_str(label)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConversionResult {
    pub source: PathBuf,
    pub destination: PathBuf,
    pub status: ConversionStatus,
    pub bitrate_kbps: Option<u16>,
    pub warning_es: Option<String>,
}

pub fn build_ffmpeg_args(
    source: &Path,
    destination: &Path,
    format: OutputFormat,
    bitrate_kbps: u16,
) -> Vec<OsString> {
    let mut args = vec![
        OsString::from("-hide_banner"),
        OsString::from("-loglevel"),
        OsString::from("error"),
        OsString::from("-nostdin"),
        OsString::from("-n"),
        OsString::from("-i"),
        source.as_os_str().to_owned(),
        OsString::from("-map"),
        OsString::from("0:a:0"),
        OsString::from("-vn"),
        OsString::from("-map_metadata"),
        OsString::from("0"),
        OsString::from("-c:a"),
        OsString::from(format.ffmpeg_codec()),
    ];
    if !format.is_lossless() {
        args.push(OsString::from("-b:a"));
        args.push(OsString::from(format!("{bitrate_kbps}k")));
    }
    if format == OutputFormat::Opus {
        args.push(OsString::from("-application"));
        args.push(OsString::from("audio"));
    }
    args.push(destination.as_os_str().to_owned());
    args
}

pub fn convert_file(options: &ConversionOptions) -> Result<ConversionResult> {
    convert_file_with_cancel(options, None)
}

pub fn convert_file_with_cancel(
    options: &ConversionOptions,
    cancel: Option<&AtomicBool>,
) -> Result<ConversionResult> {
    if !options.source.is_file() {
        return Err(CoreError::InvalidInput(format!(
            "El archivo de origen no existe: {}",
            options.source.display()
        )));
    }
    if same_path(&options.source, &options.destination) {
        return Err(CoreError::InvalidInput(
            "El archivo de salida no puede ser el mismo que el original.".to_owned(),
        ));
    }
    if options.destination.exists() {
        return Ok(ConversionResult {
            source: options.source.clone(),
            destination: options.destination.clone(),
            status: ConversionStatus::Skipped,
            bitrate_kbps: None,
            warning_es: Some("Ya existe el archivo de salida; no se sobrescribió.".to_owned()),
        });
    }

    let source_is_lossless = options.source_is_lossless
        || AudioFormat::from_path(&options.source).is_some_and(AudioFormat::is_lossless);
    let known_source_kbps = if options.format == OutputFormat::Opus
        && AudioFormat::from_path(&options.source) == Some(AudioFormat::Opus)
    {
        options
            .source_kbps
            .or_else(|| opus_bitrate_kbps(&options.source))
    } else {
        options.source_kbps
    };
    let (source_kbps, source_warning) = source_bitrate(
        options,
        known_source_kbps,
        source_is_lossless || options.format.is_lossless(),
    )?;
    let plan = plan_bitrate(
        options.quality,
        source_kbps,
        source_is_lossless,
        options.format.is_lossless(),
    )?;
    if options.dry_run {
        return Ok(planned_result(
            options,
            plan,
            combine_warnings(source_warning, None),
        ));
    }
    // Evita recodificar un Opus cuando la salida no mejora su bitrate.
    if let Some(source_kbps) = source_kbps
        && options.format == OutputFormat::Opus
        && AudioFormat::from_path(&options.source) == Some(AudioFormat::Opus)
        && plan.bitrate_kbps >= source_kbps
    {
        return Ok(ConversionResult {
            source: options.source.clone(),
            destination: options.destination.clone(),
            status: ConversionStatus::Skipped,
            bitrate_kbps: Some(source_kbps),
            warning_es: Some(format!(
                "Ya está en Opus a {source_kbps} kbps; se omite para no recodificar y perder calidad."
            )),
        });
    }
    if let Some(parent) = options.destination.parent() {
        std::fs::create_dir_all(parent).map_err(|error| io_error(parent, error))?;
    }

    let output_parent = options
        .destination
        .parent()
        .unwrap_or_else(|| Path::new("."));
    let extension = options.format.extension();
    let temp_path = tempfile::Builder::new()
        .prefix(".opusmate-")
        .suffix(&format!(".{extension}"))
        .tempfile_in(output_parent)
        .map_err(|error| io_error(output_parent, error))?
        .into_temp_path();
    std::fs::remove_file(&temp_path).map_err(|error| io_error(&temp_path, error))?;
    let args = build_ffmpeg_args(
        &options.source,
        &temp_path,
        options.format,
        plan.bitrate_kbps,
    );
    let output = run_ffmpeg(&options.ffmpeg, args, cancel)?;
    if !output.status.success() {
        let details = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        return Err(CoreError::ExternalTool {
            tool: options.ffmpeg.clone(),
            message: if details.is_empty() {
                format!("FFmpeg terminó con código {}.", output.status)
            } else {
                details
            },
        });
    }
    if !temp_path.is_file() {
        return Err(CoreError::ExternalTool {
            tool: options.ffmpeg.clone(),
            message: "FFmpeg informó éxito, pero no creó el archivo de salida.".to_owned(),
        });
    }
    if cancel.is_some_and(|token| token.load(Ordering::Relaxed)) {
        return Err(CoreError::Cancelled);
    }
    let cover_warning = if options.copy_covers {
        match crate::covers::copy_cover(&options.source, &temp_path) {
            Ok(_) => None,
            Err(error) => Some(format!("No se pudo copiar la carátula: {error}")),
        }
    } else {
        None
    };
    let cleanup_warning = if options.clean_tags {
        match crate::watermarks::apply_watermarks(
            std::slice::from_ref(&temp_path.to_path_buf()),
            &crate::watermarks::WatermarkRules::default(),
            false,
            false,
        ) {
            Ok(results) => results
                .into_iter()
                .find_map(|result| result.error)
                .map(|error| format!("No se pudieron limpiar algunas etiquetas: {error}")),
            Err(error) => Some(format!("No se pudieron limpiar las etiquetas: {error}")),
        }
    } else {
        None
    };
    let normalization_warning = if options.normalize && options.format == OutputFormat::Opus {
        normalize_opus(&temp_path, &options.ffmpeg, options.target_lufs)
            .err()
            .map(|error| format!("No se pudo normalizar el volumen: {error}"))
    } else {
        None
    };
    std::fs::rename(&temp_path, &options.destination)
        .map_err(|error| io_error(&options.destination, error))?;

    Ok(ConversionResult {
        source: options.source.clone(),
        destination: options.destination.clone(),
        status: ConversionStatus::Converted,
        bitrate_kbps: (!options.format.is_lossless()).then_some(plan.bitrate_kbps),
        warning_es: combine_warnings(
            combine_warnings(plan.warning_es, source_warning),
            combine_warnings(
                combine_warnings(cover_warning, cleanup_warning),
                normalization_warning,
            ),
        ),
    })
}

fn run_ffmpeg(
    executable: &Path,
    args: Vec<OsString>,
    cancel: Option<&AtomicBool>,
) -> Result<Output> {
    if cancel.is_none() {
        return crate::process::new_command(executable)
            .args(args)
            .output()
            .map_err(|error| io_error(executable, error));
    }

    let mut child = crate::process::new_command(executable)
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| io_error(executable, error))?;
    let mut stderr = child.stderr.take().ok_or_else(|| {
        CoreError::InvalidInput("No se pudo capturar la salida de FFmpeg.".to_owned())
    })?;
    let stderr_reader = thread::spawn(move || {
        let mut contents = Vec::new();
        stderr.read_to_end(&mut contents).map(|_| contents)
    });

    loop {
        if cancel.is_some_and(|token| token.load(Ordering::Relaxed)) {
            child.kill().map_err(|error| io_error(executable, error))?;
            let _ = child.wait().map_err(|error| io_error(executable, error))?;
            let _ = stderr_reader.join();
            return Err(CoreError::Cancelled);
        }
        if let Some(status) = child
            .try_wait()
            .map_err(|error| io_error(executable, error))?
        {
            let stderr = stderr_reader
                .join()
                .map_err(|_| CoreError::InvalidInput("Falló la lectura de FFmpeg.".to_owned()))?
                .map_err(|error| io_error(executable, error))?;
            return Ok(Output {
                status,
                stdout: Vec::new(),
                stderr,
            });
        }
        thread::sleep(Duration::from_millis(25));
    }
}

fn normalize_opus(path: &Path, ffmpeg: &Path, target_lufs: f32) -> Result<()> {
    let analysis = crate::audio_analysis::analyze_audio(path, Some(ffmpeg))?;
    let measured_lufs = analysis.integrated_lufs.ok_or_else(|| {
        CoreError::InvalidInput("No se pudo medir el loudness integrado de la salida.".to_owned())
    })?;
    let gain = crate::r128::gain_for_target_lufs(measured_lufs, f64::from(target_lufs))?;
    crate::r128::apply_opus_gain(path, gain, false)?;
    Ok(())
}

fn planned_result(
    options: &ConversionOptions,
    plan: BitratePlan,
    warning_es: Option<String>,
) -> ConversionResult {
    ConversionResult {
        source: options.source.clone(),
        destination: options.destination.clone(),
        status: ConversionStatus::Planned,
        bitrate_kbps: (!options.format.is_lossless()).then_some(plan.bitrate_kbps),
        warning_es: combine_warnings(plan.warning_es, warning_es),
    }
}

/// Lee el bitrate de un Opus sin depender de ffprobe, que no viaja en el
/// paquete portátil.
fn opus_bitrate_kbps(path: &Path) -> Option<u16> {
    use lofty::file::AudioFile;
    let file = lofty::read_from_path(path).ok()?;
    file.properties()
        .audio_bitrate()
        .map(|bitrate| bitrate.min(u32::from(u16::MAX)) as u16)
        .filter(|bitrate| *bitrate > 0)
}

fn source_bitrate(
    options: &ConversionOptions,
    known_source_kbps: Option<u16>,
    skip_probe: bool,
) -> Result<(Option<u16>, Option<String>)> {
    if skip_probe {
        return Ok((None, None));
    }
    if let Some(bitrate) = known_source_kbps {
        return Ok((Some(bitrate), None));
    }

    let ffprobe = sibling_ffprobe(&options.ffmpeg);
    let probe_warning = match crate::process::new_command(&ffprobe)
        .args([
            "-v",
            "error",
            "-select_streams",
            "a:0",
            "-show_entries",
            "stream=bit_rate",
            "-of",
            "default=noprint_wrappers=1:nokey=1",
        ])
        .arg(&options.source)
        .output()
    {
        Ok(output) if output.status.success() => {
            if let Some(bitrate) = String::from_utf8_lossy(&output.stdout)
                .lines()
                .find_map(|line| line.trim().parse::<u32>().ok())
                .map(|bits_per_second| (bits_per_second / 1000).min(u32::from(u16::MAX)) as u16)
                .filter(|bitrate| *bitrate > 0)
            {
                return Ok((Some(bitrate), None));
            }
            Some("ffprobe no informó un bitrate de audio.".to_owned())
        }
        Ok(output) => Some(format!(
            "ffprobe no pudo medir el bitrate: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )),
        Err(error) => Some(format!("No se pudo iniciar ffprobe: {error}")),
    };
    if options.dry_run {
        Ok((
            None,
            Some(format!(
                "{} La vista previa usa el bitrate predeterminado; indica --source-kbps para verificar el límite.",
                probe_warning.unwrap_or_else(|| {
                    "No se pudo verificar el bitrate del original.".to_owned()
                })
            )),
        ))
    } else {
        Err(CoreError::InvalidInput(format!(
            "{} Usa --source-kbps o instala ffprobe para garantizar que la salida no supere el original.",
            probe_warning
                .unwrap_or_else(|| { "No se pudo verificar el bitrate del original.".to_owned() })
        )))
    }
}

fn sibling_ffprobe(ffmpeg: &Path) -> PathBuf {
    let extension = ffmpeg
        .extension()
        .map(|extension| format!(".{}", extension.to_string_lossy()))
        .unwrap_or_default();
    ffmpeg.with_file_name(format!("ffprobe{extension}"))
}

fn combine_warnings(first: Option<String>, second: Option<String>) -> Option<String> {
    match (first, second) {
        (Some(first), Some(second)) => Some(format!("{first} {second}")),
        (Some(warning), None) | (None, Some(warning)) => Some(warning),
        (None, None) => None,
    }
}

fn same_path(left: &Path, right: &Path) -> bool {
    let left = crate::paths::canonical_or_original(left);
    let right = crate::paths::canonical_or_original(right);
    left == right
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opus_command_does_not_overwrite_and_uses_audio_codec() {
        let args = build_ffmpeg_args(
            Path::new("source.flac"),
            Path::new("output.opus"),
            OutputFormat::Opus,
            128,
        );
        let args: Vec<_> = args.iter().map(|arg| arg.to_string_lossy()).collect();
        assert!(args.iter().any(|arg| arg == "-n"));
        assert!(args.iter().any(|arg| arg == "libopus"));
        assert!(args.iter().any(|arg| arg == "128k"));
        assert_eq!(args.last().unwrap(), "output.opus");
    }

    #[test]
    fn dry_run_plans_conversion_without_creating_output() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("input.mp3");
        let destination = temp.path().join("out").join("input.opus");
        std::fs::write(&source, b"fixture").unwrap();
        let options = ConversionOptions {
            source,
            destination: destination.clone(),
            format: OutputFormat::Opus,
            quality: BitrateChoice::Preset(256),
            source_kbps: Some(128),
            source_is_lossless: false,
            copy_covers: false,
            clean_tags: false,
            normalize: false,
            target_lufs: -18.0,
            ffmpeg: PathBuf::from("ffmpeg-not-installed"),
            dry_run: true,
        };

        let result = convert_file(&options).unwrap();
        assert_eq!(result.status, ConversionStatus::Planned);
        assert_eq!(result.bitrate_kbps, Some(128));
        assert!(result.warning_es.is_some());
        assert!(!destination.exists());
    }

    #[test]
    fn detects_lossless_source_by_extension_without_user_flag() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("input.flac");
        let destination = temp.path().join("out.opus");
        std::fs::write(&source, b"fixture").unwrap();
        let result = convert_file(&ConversionOptions {
            source,
            destination,
            format: OutputFormat::Opus,
            quality: BitrateChoice::Preset(192),
            source_kbps: Some(900),
            source_is_lossless: false,
            copy_covers: false,
            clean_tags: false,
            normalize: false,
            target_lufs: -18.0,
            ffmpeg: PathBuf::from("ffmpeg-not-installed"),
            dry_run: true,
        })
        .unwrap();
        assert_eq!(result.bitrate_kbps, Some(192));
        assert_eq!(result.warning_es, None);
    }

    #[test]
    fn skips_opus_source_when_target_bitrate_does_not_improve_it() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("input.opus");
        let destination = temp.path().join("out").join("input.opus");
        std::fs::write(&source, b"fixture").unwrap();
        let result = convert_file(&ConversionOptions {
            source,
            destination: destination.clone(),
            format: OutputFormat::Opus,
            quality: BitrateChoice::Preset(128),
            source_kbps: Some(96),
            source_is_lossless: false,
            copy_covers: false,
            clean_tags: false,
            normalize: false,
            target_lufs: -18.0,
            ffmpeg: temp.path().join("ffmpeg-not-installed.exe"),
            dry_run: false,
        })
        .unwrap();
        assert_eq!(result.status, ConversionStatus::Skipped);
        assert_eq!(result.bitrate_kbps, Some(96));
        assert!(result.warning_es.unwrap().contains("Ya está en Opus"));
        assert!(!destination.exists());
    }

    #[test]
    fn refuses_real_lossy_conversion_when_source_bitrate_cannot_be_verified() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("input.mp3");
        std::fs::write(&source, b"fixture").unwrap();
        let error = convert_file(&ConversionOptions {
            source,
            destination: temp.path().join("out.opus"),
            format: OutputFormat::Opus,
            quality: BitrateChoice::Preset(192),
            source_kbps: None,
            source_is_lossless: false,
            copy_covers: false,
            clean_tags: false,
            normalize: false,
            target_lufs: -18.0,
            ffmpeg: temp.path().join("ffmpeg-not-installed.exe"),
            dry_run: false,
        })
        .unwrap_err();
        assert!(error.to_string().contains("--source-kbps"));
    }

    #[test]
    fn warns_when_dry_run_cannot_verify_source_bitrate() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("input.mp3");
        std::fs::write(&source, b"fixture").unwrap();
        let result = convert_file(&ConversionOptions {
            source,
            destination: temp.path().join("out.opus"),
            format: OutputFormat::Opus,
            quality: BitrateChoice::Preset(192),
            source_kbps: None,
            source_is_lossless: false,
            copy_covers: false,
            clean_tags: false,
            normalize: false,
            target_lufs: -18.0,
            ffmpeg: temp.path().join("ffmpeg-not-installed.exe"),
            dry_run: true,
        })
        .unwrap();
        assert_eq!(result.bitrate_kbps, Some(192));
        assert!(result.warning_es.unwrap().contains("--source-kbps"));
    }
}
