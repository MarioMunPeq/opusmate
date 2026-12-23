use std::ffi::OsString;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Output, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::bitrate::{BitrateChoice, BitratePlan, plan_bitrate, plan_bitrate_for_channels};
use crate::error::io_error;
use crate::formats::{AudioFormat, OutputFormat};
use crate::message::Message;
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
    /// Avisos listos para traducir, por si hay más de uno.
    #[serde(default)]
    pub warnings: Vec<Message>,
    /// Texto en español para la CLI y consumidores antiguos.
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
        return Err(CoreError::Ui(
            Message::new("error.sourceMissing")
                .with("path", options.source.display())
                .es(format!(
                    "El archivo de origen no existe: {}",
                    options.source.display()
                )),
        ));
    }
    if same_path(&options.source, &options.destination) {
        return Err(CoreError::Ui(
            Message::new("error.sameSourceDestination")
                .es("El archivo de salida no puede ser el mismo que el original."),
        ));
    }
    if options.destination.exists() {
        let text = "Ya existe el archivo de salida; no se sobrescribió.";
        return Ok(ConversionResult {
            source: options.source.clone(),
            destination: options.destination.clone(),
            status: ConversionStatus::Skipped,
            bitrate_kbps: None,
            warnings: vec![Message::new("warning.destinationExists").es(text)],
            warning_es: Some(text.to_owned()),
        });
    }

    let extension_is_lossless = options.source_is_lossless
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
    let (source_kbps, source_warning, source_channels, source_audio_streams, source_codec) =
        source_bitrate(
            options,
            known_source_kbps,
            extension_is_lossless || options.format.is_lossless(),
        );
    let source_is_lossless =
        extension_is_lossless || source_codec.as_deref().is_some_and(is_lossless_codec);
    let plan = if options.format == OutputFormat::Opus {
        plan_bitrate_for_channels(
            options.quality,
            source_kbps,
            source_is_lossless,
            false,
            source_channels,
        )?
    } else {
        plan_bitrate(
            options.quality,
            source_kbps,
            source_is_lossless,
            options.format.is_lossless(),
        )?
    };
    let mut preflight_warnings = source_warning.into_iter().collect::<Vec<_>>();
    if source_audio_streams > 1 {
        preflight_warnings.push(
            Message::new("warning.multipleAudioStreams")
                .with("count", source_audio_streams)
                .es(format!(
                    "Se detectaron {source_audio_streams} pistas de audio; solo se convirtió la primera."
                )),
        );
    }
    if options.dry_run {
        return Ok(planned_result(options, plan, preflight_warnings));
    }
    // Evita recodificar un Opus cuando la salida no mejora su bitrate.
    if let Some(source_kbps) = source_kbps
        && options.format == OutputFormat::Opus
        && AudioFormat::from_path(&options.source) == Some(AudioFormat::Opus)
        && plan.bitrate_kbps >= source_kbps
    {
        let text = format!(
            "Ya está en Opus a {source_kbps} kbps; se omite para no recodificar y perder calidad."
        );
        return Ok(ConversionResult {
            source: options.source.clone(),
            destination: options.destination.clone(),
            status: ConversionStatus::Skipped,
            bitrate_kbps: Some(source_kbps),
            warnings: vec![
                Message::new("warning.alreadyOpus")
                    .with("bitrate", source_kbps)
                    .es(&text),
            ],
            warning_es: Some(text),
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
            Err(error) => {
                tracing::warn!(error = %error, "cover copy failed");
                Some(
                    Message::new("warning.coverCopyFailed")
                        .es("No se pudo copiar la carátula; el audio se convirtió sin ella."),
                )
            }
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
            Ok(results) => results.into_iter().find_map(|result| result.error).map(|error| {
                tracing::warn!(error = %error, "tag cleanup failed");
                Message::new("warning.cleanupFailed")
                    .es("No se pudieron limpiar algunas etiquetas; el audio se convirtió igualmente.")
            }),
            Err(error) => {
                tracing::warn!(error = %error, "tag cleanup failed");
                Some(
                    Message::new("warning.cleanupFailed")
                        .es("No se pudieron limpiar las etiquetas; el audio se convirtió igualmente."),
                )
            }
        }
    } else {
        None
    };
    let normalization_warning = if options.normalize && options.format == OutputFormat::Opus {
        normalize_opus(&temp_path, &options.ffmpeg, options.target_lufs)
            .map(|peak_limited| {
                peak_limited.then(|| {
                    Message::new("warning.normalizationPeakLimited")
                        .es("La ganancia se limitó para respetar el techo de pico verdadero; el audio puede quedar por debajo del objetivo LUFS.")
                })
            })
            .unwrap_or_else(|error| {
                tracing::warn!(error = %error, "normalization failed");
                Some(
                    Message::new("warning.normalizationFailed")
                        .es("No se pudo normalizar el volumen; el audio se convirtió igualmente."),
                )
            })
    } else {
        None
    };
    std::fs::rename(&temp_path, &options.destination)
        .map_err(|error| io_error(&options.destination, error))?;

    let mut warnings = plan.warning.clone().into_iter().collect::<Vec<_>>();
    warnings.extend(preflight_warnings);
    warnings.extend(cover_warning);
    warnings.extend(cleanup_warning);
    warnings.extend(normalization_warning);

    Ok(ConversionResult {
        source: options.source.clone(),
        destination: options.destination.clone(),
        status: ConversionStatus::Converted,
        bitrate_kbps: (!options.format.is_lossless()).then_some(plan.bitrate_kbps),
        warning_es: warnings_to_text(&warnings),
        warnings,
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

fn normalize_opus(path: &Path, ffmpeg: &Path, target_lufs: f32) -> Result<bool> {
    let analysis = crate::audio_analysis::analyze_audio(path, Some(ffmpeg))?;
    let measured_lufs = analysis.integrated_lufs.ok_or_else(|| {
        CoreError::InvalidInput("No se pudo medir el loudness integrado de la salida.".to_owned())
    })?;
    let loudness_gain = crate::r128::gain_for_target_lufs(measured_lufs, f64::from(target_lufs))?;
    let gain = crate::r128::gain_for_target_lufs_with_peak(
        measured_lufs,
        analysis.true_peak_dbfs,
        f64::from(target_lufs),
        -1.0,
    )?;
    crate::r128::apply_opus_gain(path, gain, false)?;
    Ok(gain < loudness_gain - 0.001)
}

fn planned_result(
    options: &ConversionOptions,
    plan: BitratePlan,
    mut warnings: Vec<Message>,
) -> ConversionResult {
    let mut all = plan.warning.clone().into_iter().collect::<Vec<_>>();
    all.append(&mut warnings);
    ConversionResult {
        source: options.source.clone(),
        destination: options.destination.clone(),
        status: ConversionStatus::Planned,
        bitrate_kbps: (!options.format.is_lossless()).then_some(plan.bitrate_kbps),
        warning_es: warnings_to_text(&all),
        warnings: all,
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

#[derive(Debug, Clone, Default)]
struct SourceMedia {
    bitrate_kbps: Option<u16>,
    bitrate_is_estimated: bool,
    duration_seconds: Option<f64>,
    codec: Option<String>,
    channels: Option<u32>,
    audio_streams: usize,
}

fn source_bitrate(
    options: &ConversionOptions,
    known_source_kbps: Option<u16>,
    skip_probe: bool,
) -> (
    Option<u16>,
    Option<Message>,
    Option<u32>,
    usize,
    Option<String>,
) {
    if skip_probe {
        let media = lofty_source_media(&options.source).unwrap_or_default();
        return (None, None, media.channels, media.audio_streams, media.codec);
    }
    if let Some(bitrate) = known_source_kbps.filter(|bitrate| *bitrate > 0) {
        let media = lofty_source_media(&options.source).unwrap_or_default();
        return (
            Some(bitrate),
            None,
            media.channels,
            media.audio_streams,
            media.codec,
        );
    }

    let SourceMedia {
        bitrate_kbps,
        bitrate_is_estimated,
        duration_seconds,
        codec,
        channels,
        audio_streams,
    } = probe_source_media(&options.source, &options.ffmpeg);
    if !bitrate_is_estimated && let Some(bitrate) = bitrate_kbps.filter(|bitrate| *bitrate > 0) {
        return (Some(bitrate), None, channels, audio_streams, codec);
    }
    let mut details = Vec::new();
    if let Some(codec) = codec.as_ref().filter(|codec| !codec.is_empty()) {
        details.push(codec.clone());
    }
    if let Some(channels) = channels.filter(|channels| *channels > 0) {
        details.push(format!(
            "{channels} {}",
            if channels == 1 { "canal" } else { "canales" }
        ));
    }
    let detail_hint = if details.is_empty() {
        String::new()
    } else {
        format!(" ({}).", details.join(", "))
    };
    let duration_hint = duration_seconds
        .map(|duration| format!(" Se detectó una duración de {duration:.1} s."))
        .unwrap_or_default();
    let text = format!(
        "No se pudo leer con fiabilidad el bitrate de audio del original{detail_hint} Se usará la calidad elegida sin limitarla por el tamaño total del archivo.{duration_hint}"
    );
    let message = duration_seconds
        .map(|duration| {
            Message::new("warning.bitrateUnknownWithDuration")
                .with("seconds", format!("{duration:.1}"))
                .es(&text)
        })
        .unwrap_or_else(|| Message::new("warning.bitrateUnknown").es(&text));
    (None, Some(message), channels, audio_streams, codec)
}

fn is_lossless_codec(codec: &str) -> bool {
    matches!(codec, "alac" | "flac" | "ape") || codec.starts_with("pcm_")
}

/// Lee bitrate y duración con lofty y completa lo que falte con la salida
/// informativa de `ffmpeg -i`. No depende de ffprobe.
fn probe_source_media(source: &Path, ffmpeg: &Path) -> SourceMedia {
    let lofty = lofty_source_media(source).unwrap_or_default();
    let may_contain_multiple_audio_streams = matches!(
        AudioFormat::from_path(source),
        Some(AudioFormat::M4a | AudioFormat::Ogg)
    );
    if lofty.bitrate_kbps.is_some()
        && !lofty.bitrate_is_estimated
        && lofty.duration_seconds.is_some()
        && lofty.channels.is_some()
        && !may_contain_multiple_audio_streams
    {
        return lofty;
    }
    let fallback = ffmpeg_source_media(source, ffmpeg);
    let duration_seconds = lofty.duration_seconds.or(fallback.duration_seconds);
    let reliable_bitrate = (!lofty.bitrate_is_estimated)
        .then_some(lofty.bitrate_kbps)
        .flatten()
        .or(fallback.bitrate_kbps.filter(|bitrate| *bitrate > 0));
    let estimated_bitrate = reliable_bitrate
        .is_none()
        .then(|| estimated_bitrate_kbps(source, duration_seconds))
        .flatten();
    SourceMedia {
        bitrate_kbps: reliable_bitrate.or(estimated_bitrate),
        bitrate_is_estimated: reliable_bitrate.is_none() && estimated_bitrate.is_some(),
        duration_seconds,
        codec: fallback.codec.or(lofty.codec),
        channels: lofty.channels.or(fallback.channels),
        audio_streams: fallback.audio_streams.max(lofty.audio_streams),
    }
}

fn lofty_source_media(path: &Path) -> Option<SourceMedia> {
    use lofty::file::{AudioFile, TaggedFileExt};
    let file = lofty::read_from_path(path).ok()?;
    let codec = Some(file_type_codec(file.file_type()).to_owned());
    let properties = file.properties();
    let duration_seconds = {
        let duration = properties.duration().as_secs_f64();
        (duration.is_finite() && duration > 0.0).then_some(duration)
    };
    let bitrate_kbps = properties
        .audio_bitrate()
        .filter(|bitrate| *bitrate > 0)
        .map(|bitrate| bitrate.min(u32::from(u16::MAX)) as u16);
    let channels = properties.channels().map(u32::from);
    (bitrate_kbps.is_some() || duration_seconds.is_some()).then_some(SourceMedia {
        bitrate_kbps,
        bitrate_is_estimated: false,
        duration_seconds,
        codec,
        channels,
        audio_streams: 0,
    })
}

fn file_type_codec(file_type: lofty::file::FileType) -> &'static str {
    match file_type {
        lofty::file::FileType::Aac => "aac",
        lofty::file::FileType::Aiff => "aiff",
        lofty::file::FileType::Flac => "flac",
        lofty::file::FileType::Mpeg => "mp3",
        lofty::file::FileType::Mp4 => "m4a",
        lofty::file::FileType::Opus => "opus",
        lofty::file::FileType::Vorbis => "vorbis",
        lofty::file::FileType::Wav => "pcm",
        _ => "audio",
    }
}

fn estimated_bitrate_kbps(path: &Path, duration_seconds: Option<f64>) -> Option<u16> {
    let duration = duration_seconds.filter(|duration| *duration > 0.0)?;
    let size = std::fs::metadata(path).ok()?.len();
    let bitrate = (size as f64 * 8.0 / duration / 1000.0).round() as u32;
    u16::try_from(bitrate).ok().filter(|bitrate| *bitrate > 0)
}

fn ffmpeg_source_media(source: &Path, ffmpeg: &Path) -> SourceMedia {
    let Ok(output) = crate::process::new_command(ffmpeg)
        .args(["-hide_banner", "-nostdin", "-i"])
        .arg(source)
        .output()
    else {
        return SourceMedia::default();
    };
    parse_ffmpeg_media_info(&String::from_utf8_lossy(&output.stderr))
}

fn parse_ffmpeg_media_info(text: &str) -> SourceMedia {
    let duration_regex =
        Regex::new(r"(?i)Duration:\s*(\d+):(\d+):(\d+(?:[.,]\d+)?)").expect("static regex");
    let duration_seconds = duration_regex.captures(text).and_then(|captures| {
        let hours = captures.get(1)?.as_str().parse::<f64>().ok()?;
        let minutes = captures.get(2)?.as_str().parse::<f64>().ok()?;
        let seconds = captures
            .get(3)?
            .as_str()
            .replace(',', ".")
            .parse::<f64>()
            .ok()?;
        Some(hours * 3600.0 + minutes * 60.0 + seconds)
    });
    let bitrate_regex = Regex::new(r"(?i)(\d+)\s*kb/s").expect("static regex");
    let audio_lines = text
        .lines()
        .filter(|line| line.contains("Audio:"))
        .collect::<Vec<_>>();
    let audio_line = audio_lines.first().copied().unwrap_or(text);
    let bitrate_kbps = bitrate_regex
        .captures_iter(audio_line)
        .filter_map(|captures| captures.get(1)?.as_str().parse::<u32>().ok())
        .next()
        .map(|bitrate| bitrate.min(u32::from(u16::MAX)) as u16)
        .filter(|bitrate| *bitrate > 0);
    let codec = audio_line
        .split_once("Audio:")
        .map(|(_, rest)| rest)
        .and_then(|rest| rest.trim().split([' ', ',']).next())
        .filter(|codec| !codec.is_empty())
        .map(str::to_owned);
    let channel_word = Regex::new(r"(?i)\b(mono|stereo|quad|5\.1|7\.1)\b").expect("static regex");
    let channels = channel_word
        .captures(audio_line)
        .and_then(
            |captures| match captures.get(1)?.as_str().to_ascii_lowercase().as_str() {
                "mono" => Some(1),
                "stereo" => Some(2),
                "quad" => Some(4),
                "5.1" => Some(6),
                "7.1" => Some(8),
                _ => None,
            },
        )
        .or_else(|| {
            Regex::new(r"(?i)(\d+)\s+channels")
                .expect("static regex")
                .captures(audio_line)
                .and_then(|captures| captures.get(1)?.as_str().parse::<u32>().ok())
        })
        .or_else(|| {
            Regex::new(r"\b(\d+)\.(\d+)\b")
                .expect("static regex")
                .captures(audio_line)
                .and_then(|captures| {
                    let main = captures.get(1)?.as_str().parse::<u32>().ok()?;
                    let low_frequency = captures.get(2)?.as_str().parse::<u32>().ok()?;
                    Some(main + low_frequency)
                })
        });
    SourceMedia {
        bitrate_kbps,
        bitrate_is_estimated: false,
        duration_seconds,
        codec,
        channels,
        audio_streams: audio_lines.len(),
    }
}

fn warnings_to_text(warnings: &[Message]) -> Option<String> {
    (!warnings.is_empty()).then(|| {
        warnings
            .iter()
            .map(Message::text)
            .collect::<Vec<_>>()
            .join(" ")
    })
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
    fn plans_with_the_requested_bitrate_when_source_cannot_be_probed() {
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
        let warning = result.warning_es.unwrap();
        assert!(warning.contains("No se pudo leer con fiabilidad el bitrate"));
        assert!(!warning.contains("--source-kbps"));
        assert!(!warning.contains("ffprobe"));
    }

    #[test]
    fn recognizes_lossless_audio_codecs_inside_containers() {
        assert!(is_lossless_codec("alac"));
        assert!(is_lossless_codec("pcm_s24le"));
        assert!(!is_lossless_codec("aac"));
    }

    #[test]
    fn parses_bitrate_and_duration_from_ffmpeg_stderr() {
        let info = r#"
            Duration: 00:03:21.45, start: 0.000000, bitrate: 321 kb/s
            Stream #0:0: Audio: mp3, 44100 Hz, stereo, fltp, 320 kb/s
        "#;
        let media = parse_ffmpeg_media_info(info);
        assert_eq!(media.bitrate_kbps, Some(320));
        assert!((media.duration_seconds.unwrap() - 201.45).abs() < 0.01);
        assert_eq!(media.codec.as_deref(), Some("mp3"));
        assert_eq!(media.channels, Some(2));
    }

    #[test]
    fn parses_multiple_audio_streams_from_ffmpeg_stderr() {
        let info = r#"
            Duration: 00:01:00.00, start: 0.000000, bitrate: 192 kb/s
            Stream #0:0: Audio: aac, 48000 Hz, stereo, fltp, 128 kb/s
            Stream #0:1: Audio: aac, 48000 Hz, mono, fltp, 64 kb/s
        "#;
        let media = parse_ffmpeg_media_info(info);
        assert_eq!(media.audio_streams, 2);
        assert_eq!(media.channels, Some(2));
        assert_eq!(media.bitrate_kbps, Some(128));
    }

    #[test]
    fn parses_three_point_zero_channel_layout() {
        let info = "Stream #0:0: Audio: flac, 48000 Hz, 3.0, s32";
        let media = parse_ffmpeg_media_info(info);
        assert_eq!(media.channels, Some(3));
    }

    #[test]
    fn ignores_container_bitrate_when_audio_stream_bitrate_is_unknown() {
        let info = r#"
            Duration: 00:01:00.00, start: 0.000000, bitrate: 192 kb/s
            Stream #0:0: Audio: aac, 48000 Hz, stereo, fltp
        "#;
        let media = parse_ffmpeg_media_info(info);
        assert_eq!(media.bitrate_kbps, None);
        assert_eq!(media.channels, Some(2));
        assert_eq!(media.audio_streams, 1);
    }

    fn available_ffmpeg() -> Option<PathBuf> {
        let status = crate::process::new_command("ffmpeg")
            .args(["-hide_banner", "-version"])
            .output()
            .ok()?;
        if !status.status.success() {
            return None;
        }
        let locator = if cfg!(windows) { "where" } else { "which" };
        let located = crate::process::new_command(locator)
            .arg("ffmpeg")
            .output()
            .ok()
            .filter(|output| output.status.success())
            .and_then(|output| {
                String::from_utf8_lossy(&output.stdout)
                    .lines()
                    .map(str::trim)
                    .find(|line| !line.is_empty())
                    .map(PathBuf::from)
            })
            .filter(|path| path.is_file());
        Some(located.unwrap_or_else(|| PathBuf::from("ffmpeg")))
    }

    #[test]
    fn converts_thirteen_mp3_without_ffprobe() {
        let Some(ffmpeg) = available_ffmpeg() else {
            eprintln!("FFmpeg no está disponible; se omite la prueba de conversión real.");
            return;
        };
        let temp = tempfile::tempdir().unwrap();
        let exe_name = if cfg!(windows) {
            "ffmpeg-without-ffprobe.exe"
        } else {
            "ffmpeg-without-ffprobe"
        };
        let ffmpeg_without_probe = temp.path().join(exe_name);
        if std::fs::hard_link(&ffmpeg, &ffmpeg_without_probe).is_err() {
            std::fs::copy(&ffmpeg, &ffmpeg_without_probe).unwrap();
        }
        assert!(
            !temp
                .path()
                .join(if cfg!(windows) {
                    "ffprobe.exe"
                } else {
                    "ffprobe"
                })
                .exists(),
            "la prueba debe ejecutarse sin ffprobe junto a FFmpeg"
        );

        let source_root = temp.path().join("origen");
        let output_root = temp.path().join("salida");
        std::fs::create_dir_all(&source_root).unwrap();
        for index in 0..13 {
            let source = source_root.join(format!("Tema {index:02}_spotdown.org.mp3"));
            let output = crate::process::new_command(&ffmpeg)
                .args([
                    "-hide_banner",
                    "-loglevel",
                    "error",
                    "-f",
                    "lavfi",
                    "-i",
                    "anullsrc=r=44100:cl=stereo",
                    "-t",
                    "0.15",
                    "-c:a",
                    "libmp3lame",
                    "-b:a",
                    "128k",
                    "-y",
                ])
                .arg(&source)
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
            let destination = output_root.join(format!("Tema {index:02}.opus"));
            let result = convert_file(&ConversionOptions {
                source,
                destination,
                format: OutputFormat::Opus,
                quality: BitrateChoice::Preset(64),
                source_kbps: None,
                source_is_lossless: false,
                copy_covers: false,
                clean_tags: false,
                normalize: false,
                target_lufs: -18.0,
                ffmpeg: ffmpeg_without_probe.clone(),
                dry_run: false,
            })
            .unwrap();
            assert_eq!(result.status, ConversionStatus::Converted);
            assert!(
                !result
                    .warning_es
                    .as_deref()
                    .unwrap_or_default()
                    .contains("ffprobe")
            );
            assert!(
                !result
                    .warning_es
                    .as_deref()
                    .unwrap_or_default()
                    .contains("No se pudo leer el bitrate"),
                "el bitrate debe leerse sin ffprobe: {:?}",
                result.warning_es
            );
        }
        assert_eq!(
            std::fs::read_dir(&output_root).unwrap().count(),
            13,
            "deben generarse los 13 Opus"
        );
    }
}
