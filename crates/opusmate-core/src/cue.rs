use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Serialize;
use tempfile::NamedTempFile;

use crate::covers::{embed_cover, extract_cover};
use crate::naming::{TrackMetadata, render_filename, sanitize_filename};
use crate::{CoreError, Result};

pub const DEFAULT_CUE_TEMPLATE: &str = "{track:02} - {title}";
const CUE_IMAGE_EXTENSIONS: &[&str] = &["flac", "wav", "ape", "aiff", "aif"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CueTrack {
    pub number: u32,
    pub title: String,
    pub performer: String,
    pub file: Option<String>,
    pub index00_frame: Option<u64>,
    pub index01_frame: Option<u64>,
}

impl CueTrack {
    pub fn start_frame(&self) -> u64 {
        self.index01_frame
            .or(self.index00_frame)
            .unwrap_or_default()
    }

    pub fn start_seconds(&self) -> f64 {
        self.start_frame() as f64 / 75.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CueSheet {
    pub path: PathBuf,
    pub album: String,
    pub performer: String,
    pub genre: String,
    pub date: String,
    pub comment: String,
    pub tracks: Vec<CueTrack>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CueSplitStatus {
    Planned,
    Split,
    Skipped,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CueSplitResult {
    pub track_number: u32,
    pub title: String,
    pub source: PathBuf,
    pub destination: PathBuf,
    pub status: CueSplitStatus,
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub struct CueSplitOptions {
    pub cue_path: PathBuf,
    pub output_dir: Option<PathBuf>,
    pub image_path: Option<PathBuf>,
    pub cover_path: Option<PathBuf>,
    pub template: String,
    pub bitrate_kbps: u16,
    pub ffmpeg: PathBuf,
    pub dry_run: bool,
}

impl Default for CueSplitOptions {
    fn default() -> Self {
        Self {
            cue_path: PathBuf::new(),
            output_dir: None,
            image_path: None,
            cover_path: None,
            template: DEFAULT_CUE_TEMPLATE.to_owned(),
            bitrate_kbps: 128,
            ffmpeg: PathBuf::from("ffmpeg"),
            dry_run: false,
        }
    }
}

pub fn parse_cue_time(value: &str) -> Result<u64> {
    let parts: Vec<_> = value.split(':').collect();
    let (hours, minutes, seconds, frames) = match parts.as_slice() {
        [minutes, seconds, frames] => (0, *minutes, *seconds, *frames),
        [hours, minutes, seconds, frames] => {
            (parse_cue_number(hours, value)?, *minutes, *seconds, *frames)
        }
        _ => return Err(cue_error(value)),
    };
    let minutes = parse_cue_number(minutes, value)?
        .checked_add(hours.checked_mul(60).ok_or_else(|| cue_error(value))?)
        .ok_or_else(|| cue_error(value))?;
    let seconds = parse_cue_number(seconds, value)?;
    let frames = parse_cue_number(frames, value)?;
    if seconds >= 60 || frames >= 75 {
        return Err(cue_error(value));
    }
    minutes
        .checked_mul(60 * 75)
        .and_then(|total| total.checked_add(seconds * 75))
        .and_then(|total| total.checked_add(frames))
        .ok_or_else(|| cue_error(value))
}

fn parse_cue_number(value: &str, original: &str) -> Result<u64> {
    value.parse().map_err(|_| cue_error(original))
}

fn cue_error(value: &str) -> CoreError {
    CoreError::InvalidInput(format!("Tiempo CUE no válido: {value}"))
}

pub fn parse_cue_text(text: &str, path: &Path) -> Result<CueSheet> {
    let mut sheet = CueSheet {
        path: path.to_path_buf(),
        album: String::new(),
        performer: String::new(),
        genre: String::new(),
        date: String::new(),
        comment: String::new(),
        tracks: Vec::new(),
    };
    let mut current_file = None;
    let mut current_track: Option<CueTrack> = None;
    let mut skip_track = false;
    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with(';') {
            continue;
        }
        let (command, value) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        match command.to_ascii_uppercase().as_str() {
            "FILE" => {
                flush_track(&mut current_track, &mut sheet.tracks);
                current_file = Some(cue_quoted_value(value));
            }
            "TRACK" => {
                flush_track(&mut current_track, &mut sheet.tracks);
                let mut parts = value.split_whitespace();
                let number = parts
                    .next()
                    .ok_or_else(|| CoreError::InvalidInput("Línea TRACK incompleta.".to_owned()))?
                    .parse::<u32>()
                    .map_err(|_| CoreError::InvalidInput("Número TRACK no válido.".to_owned()))?;
                skip_track = !parts
                    .next()
                    .is_some_and(|kind| kind.eq_ignore_ascii_case("AUDIO"));
                if !skip_track {
                    current_track = Some(CueTrack {
                        number,
                        title: String::new(),
                        performer: String::new(),
                        file: current_file.clone(),
                        index00_frame: None,
                        index01_frame: None,
                    });
                }
            }
            "TITLE" if !skip_track => {
                let value = cue_quoted_value(value);
                if let Some(track) = current_track.as_mut() {
                    track.title = value;
                } else {
                    sheet.album = value;
                }
            }
            "PERFORMER" if !skip_track => {
                let value = cue_quoted_value(value);
                if let Some(track) = current_track.as_mut() {
                    track.performer = value;
                } else {
                    sheet.performer = value;
                }
            }
            "INDEX" if !skip_track => {
                let mut parts = value.split_whitespace();
                let index = parts
                    .next()
                    .and_then(|index| index.parse::<u8>().ok())
                    .ok_or_else(|| CoreError::InvalidInput("Índice CUE no válido.".to_owned()))?;
                let time = parts.next().ok_or_else(|| {
                    CoreError::InvalidInput("Tiempo INDEX incompleto.".to_owned())
                })?;
                let frame = parse_cue_time(time)?;
                if let Some(track) = current_track.as_mut() {
                    match index {
                        0 => track.index00_frame = Some(frame),
                        1 => track.index01_frame = Some(frame),
                        _ => {}
                    }
                }
            }
            "REM" if current_track.is_none() => {
                if let Some((key, value)) = value.split_once(char::is_whitespace) {
                    let value = cue_quoted_value(value);
                    match key.to_ascii_uppercase().as_str() {
                        "GENRE" => sheet.genre = value,
                        "DATE" => sheet.date = value,
                        "COMMENT" => sheet.comment = value,
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    flush_track(&mut current_track, &mut sheet.tracks);
    if sheet.tracks.is_empty() {
        return Err(CoreError::InvalidInput(
            "El archivo CUE no contiene pistas de audio.".to_owned(),
        ));
    }
    for track in &sheet.tracks {
        if track.index00_frame.is_none() && track.index01_frame.is_none() {
            return Err(CoreError::InvalidInput(format!(
                "La pista {} no tiene un índice de inicio.",
                track.number
            )));
        }
    }
    Ok(sheet)
}

pub fn load_cue(path: &Path) -> Result<CueSheet> {
    let bytes = std::fs::read(path).map_err(|error| {
        CoreError::InvalidInput(format!(
            "No se pudo leer el CUE {}: {error}",
            path.display()
        ))
    })?;
    let text = String::from_utf8_lossy(&bytes);
    parse_cue_text(&text, path)
}

fn flush_track(track: &mut Option<CueTrack>, tracks: &mut Vec<CueTrack>) {
    if let Some(track) = track.take() {
        tracks.push(track);
    }
}

fn cue_quoted_value(value: &str) -> String {
    let value = value.trim();
    if let Some(rest) = value.strip_prefix('"') {
        if let Some((quoted, _)) = rest.split_once('"') {
            return quoted.trim().to_owned();
        }
    }
    if let Some(rest) = value.strip_prefix('\'') {
        if let Some((quoted, _)) = rest.split_once('\'') {
            return quoted.trim().to_owned();
        }
    }
    value
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .to_owned()
}

fn resolve_source(
    sheet: &CueSheet,
    track: &CueTrack,
    image_path: Option<&Path>,
) -> Result<PathBuf> {
    if let Some(image) = image_path {
        return Ok(image.to_path_buf());
    }
    if let Some(filename) = track.file.as_deref() {
        let path = PathBuf::from(filename);
        return Ok(if path.is_absolute() {
            path
        } else {
            sheet
                .path
                .parent()
                .unwrap_or_else(|| Path::new("."))
                .join(path)
        });
    }
    for extension in CUE_IMAGE_EXTENSIONS {
        let candidate = sheet.path.with_extension(extension);
        if candidate.is_file() {
            return Ok(candidate);
        }
    }
    Err(CoreError::InvalidInput(
        "No se encontró la imagen del álbum; indica un archivo FILE en el CUE o una imagen de entrada."
            .to_owned(),
    ))
}

fn track_duration(sheet: &CueSheet, index: usize) -> Option<f64> {
    let current = sheet.tracks.get(index)?;
    let next = sheet.tracks.get(index + 1)?;
    if current.file.as_deref() != next.file.as_deref() {
        return None;
    }
    let difference = next.start_frame().checked_sub(current.start_frame())?;
    Some(difference as f64 / 75.0)
}

fn external_cover_path(sheet: &CueSheet, requested: Option<&Path>) -> Option<PathBuf> {
    if let Some(path) = requested {
        return Some(path.to_path_buf());
    }
    let parent = sheet.path.parent().unwrap_or_else(|| Path::new("."));
    let mut candidates = Vec::new();
    for stem in ["cover", "folder", "front", "album"] {
        for extension in ["jpg", "jpeg", "png", "webp"] {
            candidates.push(parent.join(format!("{stem}.{extension}")));
        }
    }
    for extension in ["jpg", "jpeg", "png", "webp"] {
        candidates.push(sheet.path.with_extension(extension));
    }
    candidates.into_iter().find(|candidate| candidate.is_file())
}

pub fn build_split_args(
    source: &Path,
    destination: &Path,
    sheet: &CueSheet,
    track: &CueTrack,
    duration_seconds: Option<f64>,
    bitrate_kbps: u16,
) -> Vec<String> {
    let mut args = vec![
        "-hide_banner".to_owned(),
        "-loglevel".to_owned(),
        "error".to_owned(),
        "-nostdin".to_owned(),
        "-n".to_owned(),
        "-ss".to_owned(),
        format!("{:.3}", track.start_seconds()),
    ];
    if let Some(duration) = duration_seconds {
        args.extend(["-t".to_owned(), format!("{duration:.3}")]);
    }
    args.extend([
        "-i".to_owned(),
        source.to_string_lossy().into_owned(),
        "-map".to_owned(),
        "0:a:0".to_owned(),
        "-vn".to_owned(),
        "-map_metadata".to_owned(),
        "-1".to_owned(),
        "-c:a".to_owned(),
        "libopus".to_owned(),
        "-b:a".to_owned(),
        format!("{bitrate_kbps}k"),
        "-vbr".to_owned(),
        "on".to_owned(),
    ]);
    add_metadata(&mut args, "title", &track.title);
    add_metadata(
        &mut args,
        "artist",
        if track.performer.is_empty() {
            &sheet.performer
        } else {
            &track.performer
        },
    );
    add_metadata(&mut args, "album", &sheet.album);
    add_metadata(&mut args, "album_artist", &sheet.performer);
    add_metadata(&mut args, "track", &track.number.to_string());
    add_metadata(&mut args, "date", &sheet.date);
    add_metadata(&mut args, "genre", &sheet.genre);
    add_metadata(&mut args, "comment", &sheet.comment);
    args.push(destination.to_string_lossy().into_owned());
    args
}

fn add_metadata(args: &mut Vec<String>, field: &str, value: &str) {
    if !value.is_empty() {
        args.push("-metadata".to_owned());
        args.push(format!("{field}={value}"));
    }
}

pub fn split_cue(options: &CueSplitOptions) -> Result<Vec<CueSplitResult>> {
    if !(64..=256).contains(&options.bitrate_kbps) {
        return Err(CoreError::InvalidInput(
            "El bitrate de Opus debe estar entre 64 y 256 kbps.".to_owned(),
        ));
    }
    let sheet = load_cue(&options.cue_path)?;
    let album = if sheet.album.is_empty() {
        options
            .cue_path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    } else {
        sheet.album.clone()
    };
    let destination_root = options.output_dir.clone().unwrap_or_else(|| {
        options
            .cue_path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join(sanitize_filename(&album))
    });

    let mut used = HashSet::new();
    let mut results = Vec::new();
    let mut cover_files = HashMap::<PathBuf, NamedTempFile>::new();
    for (index, track) in sheet.tracks.iter().enumerate() {
        let source = resolve_source(&sheet, track, options.image_path.as_deref())?;
        let metadata = TrackMetadata {
            artist: if track.performer.is_empty() {
                sheet.performer.clone()
            } else {
                track.performer.clone()
            },
            album_artist: sheet.performer.clone(),
            title: if track.title.is_empty() {
                format!("Pista {:02}", track.number)
            } else {
                track.title.clone()
            },
            album: sheet.album.clone(),
            track: track.number.to_string(),
            year: sheet.date.clone(),
            genre: sheet.genre.clone(),
            ..TrackMetadata::default()
        };
        let title = metadata.title.clone();
        let rendered = render_filename(&options.template, &metadata, &options.cue_path)?;
        let candidate = destination_root.join(format!("{rendered}.opus"));
        let destination = unique_cue_destination(candidate, &mut used);
        let mut result = CueSplitResult {
            track_number: track.number,
            title,
            source: source.clone(),
            destination: destination.clone(),
            status: CueSplitStatus::Planned,
            error: None,
        };
        if destination.exists() {
            result.status = CueSplitStatus::Skipped;
            result.error = Some("Ya existe el archivo de salida.".to_owned());
            results.push(result);
            continue;
        }
        if options.dry_run {
            results.push(result);
            continue;
        }
        if !source.is_file() {
            result.status = CueSplitStatus::Failed;
            result.error = Some(format!(
                "No existe la imagen del álbum: {}",
                source.display()
            ));
            results.push(result);
            continue;
        }
        if let Some(cover_path) = options.cover_path.as_ref() {
            if !cover_path.is_file() {
                result.status = CueSplitStatus::Failed;
                result.error = Some(format!("No existe la carátula: {}", cover_path.display()));
                results.push(result);
                continue;
            }
        } else if !cover_files.contains_key(&source) && external_cover_path(&sheet, None).is_none()
        {
            let cover = NamedTempFile::new().map_err(|error| {
                CoreError::InvalidInput(format!(
                    "No se pudo preparar la carátula temporal: {error}"
                ))
            })?;
            if extract_cover(&source, cover.path(), false)?.is_some() {
                cover_files.insert(source.clone(), cover);
            }
        }

        let duration = track_duration(&sheet, index);
        if let Some(parent) = destination.parent() {
            std::fs::create_dir_all(parent).map_err(|error| {
                CoreError::InvalidInput(format!(
                    "No se pudo crear la carpeta de salida {}: {error}",
                    parent.display()
                ))
            })?;
        }
        let temporary = tempfile::Builder::new()
            .prefix(".opusmate-cue-")
            .suffix(".opus")
            .tempfile_in(destination.parent().unwrap_or_else(|| Path::new(".")))
            .map_err(|error| CoreError::InvalidInput(error.to_string()))?
            .into_temp_path();
        std::fs::remove_file(&temporary)
            .map_err(|error| CoreError::InvalidInput(error.to_string()))?;
        let args = build_split_args(
            &source,
            &temporary,
            &sheet,
            track,
            duration,
            options.bitrate_kbps,
        );
        let output = Command::new(&options.ffmpeg)
            .args(args)
            .output()
            .map_err(|error| CoreError::ExternalTool {
                tool: options.ffmpeg.clone(),
                message: error.to_string(),
            })?;
        if !output.status.success() {
            result.status = CueSplitStatus::Failed;
            result.error = Some(String::from_utf8_lossy(&output.stderr).trim().to_owned());
            results.push(result);
            continue;
        }
        if !temporary.is_file() {
            result.status = CueSplitStatus::Failed;
            result.error = Some("FFmpeg no creó la pista de salida.".to_owned());
            results.push(result);
            continue;
        }
        let cover_path = if let Some(image_path) = options.cover_path.as_deref() {
            Some(image_path.to_path_buf())
        } else if let Some(path) = external_cover_path(&sheet, None) {
            Some(path)
        } else {
            cover_files
                .get(&source)
                .map(|temporary| temporary.path().to_path_buf())
        };
        if let Some(cover_path) = cover_path {
            if let Err(error) = embed_cover(&temporary, &cover_path, false) {
                result.status = CueSplitStatus::Failed;
                result.error = Some(format!(
                    "La pista se cortó, pero no se pudo insertar la carátula: {error}"
                ));
                results.push(result);
                continue;
            }
        }
        std::fs::hard_link(&temporary, &destination).map_err(|error| {
            CoreError::InvalidInput(format!(
                "No se pudo finalizar la pista {} sin sobrescribir: {error}",
                destination.display()
            ))
        })?;
        std::fs::remove_file(&temporary)
            .map_err(|error| CoreError::InvalidInput(error.to_string()))?;
        result.status = CueSplitStatus::Split;
        results.push(result);
    }
    Ok(results)
}

fn unique_cue_destination(destination: PathBuf, used: &mut HashSet<String>) -> PathBuf {
    let mut candidate = destination.clone();
    let mut suffix = 2;
    while !used.insert(candidate.to_string_lossy().to_lowercase()) {
        candidate = destination.with_file_name(format!(
            "{} ({suffix}).opus",
            destination
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
        ));
        suffix += 1;
    }
    candidate
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"
FILE "Album.flac" WAVE
  TRACK 01 AUDIO
    TITLE "Primera"
    PERFORMER "Artista"
    INDEX 01 00:00:00
  TRACK 02 AUDIO
    TITLE "Segunda"
    INDEX 01 03:15:30
"#;

    #[test]
    fn parses_cue_metadata_and_frame_accurate_durations() {
        let cue = parse_cue_text(SAMPLE, Path::new("Album.cue")).unwrap();
        assert_eq!(cue.tracks.len(), 2);
        assert_eq!(cue.tracks[0].start_frame(), 0);
        assert_eq!(cue.tracks[1].start_frame(), 14655);
        assert_eq!(track_duration(&cue, 0), Some(195.4));
        assert_eq!(parse_cue_time("01:02:37").unwrap(), 4687);
        assert!(parse_cue_time("00:60:00").is_err());
    }

    #[test]
    fn split_command_cuts_directly_to_opus_with_track_tags() {
        let cue = parse_cue_text(SAMPLE, Path::new("Album.cue")).unwrap();
        let args = build_split_args(
            Path::new("Album.flac"),
            Path::new("01 - Primera.opus"),
            &cue,
            &cue.tracks[0],
            Some(195.0),
            128,
        );
        assert!(args.windows(2).any(|pair| pair == ["-t", "195.000"]));
        assert!(args.windows(2).any(|pair| pair == ["-c:a", "libopus"]));
        assert!(args.iter().any(|arg| arg == "title=Primera"));
        assert!(!args.iter().any(|arg| arg == "wav"));
    }

    #[test]
    fn dry_run_plans_tracks_without_creating_outputs_or_copying_the_source() {
        let temp = tempfile::tempdir().unwrap();
        let cue_path = temp.path().join("Album.cue");
        std::fs::write(&cue_path, SAMPLE).unwrap();
        let output = temp.path().join("output");
        let results = split_cue(&CueSplitOptions {
            cue_path: cue_path.clone(),
            output_dir: Some(output.clone()),
            dry_run: true,
            ..CueSplitOptions::default()
        })
        .unwrap();
        assert_eq!(results.len(), 2);
        assert!(
            results
                .iter()
                .all(|result| result.status == CueSplitStatus::Planned)
        );
        assert!(!output.exists());
        assert!(!temp.path().join("Album.flac").exists());
    }
}
