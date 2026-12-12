use std::collections::HashMap;
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};

use crate::audio_analysis::probe_audio_info;

use serde::Serialize;

use crate::metatags::{first_value, read_tags};
use crate::naming::sanitize_filename;
use crate::progress::{NoProgress, ProgressSink};
use crate::{CoreError, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DuplicateMode {
    Hash,
    Name,
    Tags,
    Duration,
    Fingerprint,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DuplicateGroup {
    pub key: String,
    pub paths: Vec<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DuplicateMove {
    pub source: PathBuf,
    pub destination: Option<PathBuf>,
    pub sent_to_trash: bool,
    pub dry_run: bool,
}

pub fn find_duplicates(paths: &[PathBuf], mode: DuplicateMode) -> Result<Vec<DuplicateGroup>> {
    find_duplicates_with_options(paths, mode, 2.0, None)
}

pub fn find_duplicates_with_options(
    paths: &[PathBuf],
    mode: DuplicateMode,
    duration_tolerance_seconds: f64,
    fpcalc: Option<&Path>,
) -> Result<Vec<DuplicateGroup>> {
    find_duplicates_with_progress(paths, mode, duration_tolerance_seconds, fpcalc, &NoProgress)
}

pub fn find_duplicates_with_progress(
    paths: &[PathBuf],
    mode: DuplicateMode,
    duration_tolerance_seconds: f64,
    fpcalc: Option<&Path>,
    progress: &dyn ProgressSink,
) -> Result<Vec<DuplicateGroup>> {
    if mode == DuplicateMode::Duration
        && (!duration_tolerance_seconds.is_finite() || duration_tolerance_seconds < 0.0)
    {
        return Err(CoreError::InvalidInput(
            "La tolerancia de duración debe ser un número no negativo.".to_owned(),
        ));
    }
    if mode == DuplicateMode::Duration {
        return group_by_duration(paths, duration_tolerance_seconds, progress);
    }

    let mut groups: HashMap<String, Vec<PathBuf>> = HashMap::new();
    for (index, path) in paths.iter().enumerate() {
        if progress.is_cancelled() {
            return Err(CoreError::Cancelled);
        }
        progress.update(index, paths.len(), path);
        if !path.is_file() {
            return Err(CoreError::InvalidInput(format!(
                "El archivo no existe: {}",
                path.display()
            )));
        }
        let key = match mode {
            DuplicateMode::Hash => hash_file_with_progress(path, progress)?,
            DuplicateMode::Name => path
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .trim()
                .to_lowercase(),
            DuplicateMode::Tags => {
                let tags = read_tags(path)?;
                let artist = first_value(&tags, "artist").trim().to_lowercase();
                let title = first_value(&tags, "title").trim().to_lowercase();
                let album = first_value(&tags, "album").trim().to_lowercase();
                if artist.is_empty() || title.is_empty() {
                    continue;
                }
                format!("{artist}\0{title}\0{album}")
            }
            DuplicateMode::Fingerprint => fingerprint_file(path, fpcalc)?,
            DuplicateMode::Duration => unreachable!("duration mode is handled above"),
        };
        groups.entry(key).or_default().push(path.clone());
    }
    progress.update(paths.len(), paths.len(), Path::new(""));

    let mut result: Vec<_> = groups
        .into_iter()
        .filter_map(|(key, mut paths)| {
            (paths.len() > 1).then(|| {
                paths.sort_by_key(|path| path.to_string_lossy().to_lowercase());
                DuplicateGroup { key, paths }
            })
        })
        .collect();
    result.sort_by(|left, right| left.key.cmp(&right.key));
    Ok(result)
}

fn group_by_duration(
    paths: &[PathBuf],
    tolerance_seconds: f64,
    progress: &dyn ProgressSink,
) -> Result<Vec<DuplicateGroup>> {
    let mut durations = Vec::new();
    for (index, path) in paths.iter().enumerate() {
        if progress.is_cancelled() {
            return Err(CoreError::Cancelled);
        }
        progress.update(index, paths.len(), path);
        if !path.is_file() {
            return Err(CoreError::InvalidInput(format!(
                "El archivo no existe: {}",
                path.display()
            )));
        }
        if let Some(duration) = probe_audio_info(path)?.duration_seconds {
            durations.push((duration, path.clone()));
        }
    }
    progress.update(paths.len(), paths.len(), Path::new(""));
    durations.sort_by(|left, right| left.0.total_cmp(&right.0));

    let mut groups: Vec<(f64, Vec<PathBuf>)> = Vec::new();
    for (duration, path) in durations {
        if let Some((_, paths)) = groups
            .iter_mut()
            .find(|(reference, _)| (duration - *reference).abs() <= tolerance_seconds)
        {
            paths.push(path);
        } else {
            groups.push((duration, vec![path]));
        }
    }
    let mut result = groups
        .into_iter()
        .filter_map(|(reference, mut paths)| {
            (paths.len() > 1).then(|| {
                paths.sort_by_key(|path| path.to_string_lossy().to_lowercase());
                DuplicateGroup {
                    key: format!("duración ~{reference:.1}s"),
                    paths,
                }
            })
        })
        .collect::<Vec<_>>();
    result.sort_by(|left, right| left.key.cmp(&right.key));
    Ok(result)
}

fn fingerprint_file(path: &Path, executable: Option<&Path>) -> Result<String> {
    let executable = executable.unwrap_or_else(|| Path::new("fpcalc"));
    let output = crate::process::new_command(executable)
        .arg("-json")
        .arg(path)
        .output()
        .map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                CoreError::InvalidInput(format!(
                    "No se encontró fpcalc. Instala Chromaprint y pon fpcalc en PATH, o indica --fpcalc: {error}"
                ))
            } else {
                CoreError::InvalidInput(format!(
                    "No se pudo ejecutar fpcalc para {}: {error}",
                    path.display()
                ))
            }
        })?;
    if !output.status.success() {
        let detail = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        return Err(CoreError::InvalidInput(format!(
            "fpcalc falló para {}: {}",
            path.display(),
            if detail.is_empty() {
                output.status.to_string()
            } else {
                detail
            }
        )));
    }
    parse_fingerprint(&output.stdout)
}

fn parse_fingerprint(payload: &[u8]) -> Result<String> {
    let json: serde_json::Value = serde_json::from_slice(payload).map_err(|error| {
        CoreError::InvalidInput(format!("fpcalc devolvió JSON inválido: {error}"))
    })?;
    match json.get("fingerprint") {
        Some(serde_json::Value::String(value)) if !value.is_empty() => Ok(value.clone()),
        Some(serde_json::Value::Array(values)) if !values.is_empty() => Ok(values
            .iter()
            .map(serde_json::Value::to_string)
            .collect::<Vec<_>>()
            .join(",")),
        _ => Err(CoreError::InvalidInput(
            "fpcalc no devolvió una huella de audio válida.".to_owned(),
        )),
    }
}

pub fn move_duplicate(
    source: &Path,
    destination_folder: &Path,
    send_to_trash: bool,
    dry_run: bool,
) -> Result<DuplicateMove> {
    if !source.is_file() {
        return Err(CoreError::InvalidInput(format!(
            "El archivo duplicado no existe: {}",
            source.display()
        )));
    }
    if send_to_trash {
        if !dry_run {
            trash::delete(source).map_err(|error| {
                CoreError::InvalidInput(format!(
                    "No se pudo enviar {} a la papelera: {error}",
                    source.display()
                ))
            })?;
        }
        return Ok(DuplicateMove {
            source: source.to_path_buf(),
            destination: None,
            sent_to_trash: true,
            dry_run,
        });
    }

    if !dry_run {
        std::fs::create_dir_all(destination_folder).map_err(|error| {
            CoreError::InvalidInput(format!(
                "No se pudo crear la carpeta de duplicados {}: {error}",
                destination_folder.display()
            ))
        })?;
    }
    let filename = source.file_name().unwrap_or_default().to_string_lossy();
    let stem = sanitize_filename(&source.file_stem().unwrap_or_default().to_string_lossy());
    let extension = source
        .extension()
        .map(|extension| format!(".{}", extension.to_string_lossy()))
        .unwrap_or_default();
    let mut destination = destination_folder.join(filename.as_ref());
    let mut suffix = 2;
    while destination.exists() {
        destination = destination_folder.join(format!("{stem} ({suffix}){extension}"));
        suffix += 1;
    }
    if !dry_run {
        move_file_without_overwrite(source, &destination)?;
    }
    Ok(DuplicateMove {
        source: source.to_path_buf(),
        destination: Some(destination),
        sent_to_trash: false,
        dry_run,
    })
}

pub fn hash_file(path: &Path) -> Result<String> {
    hash_file_with_cancel(path, || false)
}

pub fn hash_file_with_progress(path: &Path, progress: &dyn ProgressSink) -> Result<String> {
    hash_file_with_cancel(path, || progress.is_cancelled())
}

fn hash_file_with_cancel(path: &Path, cancelled: impl Fn() -> bool) -> Result<String> {
    let file = File::open(path).map_err(|error| {
        CoreError::InvalidInput(format!("No se pudo leer {}: {error}", path.display()))
    })?;
    let mut reader = BufReader::new(file);
    let mut hasher = blake3::Hasher::new();
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        if cancelled() {
            return Err(CoreError::Cancelled);
        }
        let read = reader.read(&mut buffer).map_err(|error| {
            CoreError::InvalidInput(format!("No se pudo leer {}: {error}", path.display()))
        })?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hasher.finalize().to_hex().to_string())
}

fn move_file_without_overwrite(source: &Path, destination: &Path) -> Result<()> {
    if destination.exists() {
        return Err(CoreError::InvalidInput(format!(
            "La ruta de destino ya existe: {}",
            destination.display()
        )));
    }
    if std::fs::rename(source, destination).is_ok() {
        return Ok(());
    }

    let parent = destination.parent().unwrap_or_else(|| Path::new("."));
    let temporary = tempfile::Builder::new()
        .prefix(".opusmate-move-")
        .tempfile_in(parent)
        .map_err(|error| {
            CoreError::InvalidInput(format!(
                "No se pudo preparar el movimiento a {}: {error}",
                destination.display()
            ))
        })?;
    std::fs::copy(source, temporary.path()).map_err(|error| {
        CoreError::InvalidInput(format!(
            "No se pudo copiar {} al destino: {error}",
            source.display()
        ))
    })?;
    temporary.persist(destination).map_err(|error| {
        CoreError::InvalidInput(format!(
            "No se pudo finalizar el movimiento a {}: {}",
            destination.display(),
            error.error
        ))
    })?;
    std::fs::remove_file(source).map_err(|error| {
        CoreError::InvalidInput(format!(
            "El duplicado se copió, pero no se pudo retirar el origen {}: {error}",
            source.display()
        ))
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn write_wav(path: &Path, seconds: u32) {
        let sample_rate = 8_000_u32;
        let sample_count = sample_rate * seconds;
        let data_size = sample_count * 2;
        let mut file = File::create(path).unwrap();
        file.write_all(b"RIFF").unwrap();
        file.write_all(&(36 + data_size).to_le_bytes()).unwrap();
        file.write_all(b"WAVEfmt ").unwrap();
        file.write_all(&16_u32.to_le_bytes()).unwrap();
        file.write_all(&1_u16.to_le_bytes()).unwrap();
        file.write_all(&1_u16.to_le_bytes()).unwrap();
        file.write_all(&sample_rate.to_le_bytes()).unwrap();
        file.write_all(&(sample_rate * 2).to_le_bytes()).unwrap();
        file.write_all(&2_u16.to_le_bytes()).unwrap();
        file.write_all(&16_u16.to_le_bytes()).unwrap();
        file.write_all(b"data").unwrap();
        file.write_all(&data_size.to_le_bytes()).unwrap();
        file.write_all(&vec![0; data_size as usize]).unwrap();
    }

    #[test]
    fn finds_hash_duplicates_with_streaming_content_hashes() {
        let temp = tempfile::tempdir().unwrap();
        let one = temp.path().join("one.mp3");
        let two = temp.path().join("two.flac");
        let different = temp.path().join("different.mp3");
        std::fs::write(&one, b"same bytes").unwrap();
        std::fs::write(&two, b"same bytes").unwrap();
        std::fs::write(&different, b"other bytes").unwrap();
        let groups =
            find_duplicates(&[one.clone(), two.clone(), different], DuplicateMode::Hash).unwrap();
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].paths, [one, two]);
    }

    #[test]
    fn groups_audio_within_duration_tolerance() {
        let temp = tempfile::tempdir().unwrap();
        let one = temp.path().join("one.wav");
        let close = temp.path().join("close.wav");
        let separate = temp.path().join("separate.wav");
        write_wav(&one, 1);
        write_wav(&close, 2);
        write_wav(&separate, 5);

        let groups = find_duplicates_with_options(
            &[one.clone(), close.clone(), separate],
            DuplicateMode::Duration,
            1.0,
            None,
        )
        .unwrap();

        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].paths, [close, one]);
    }

    #[test]
    fn parses_fpcalc_fingerprints_and_reports_missing_tool() {
        assert_eq!(
            parse_fingerprint(br#"{"fingerprint":"abc,def"}"#).unwrap(),
            "abc,def"
        );
        assert_eq!(
            parse_fingerprint(br#"{"fingerprint":[12,34]}"#).unwrap(),
            "12,34"
        );
        let temp = tempfile::tempdir().unwrap();
        let audio = temp.path().join("track.mp3");
        std::fs::write(&audio, b"fixture").unwrap();
        let error =
            fingerprint_file(&audio, Some(&temp.path().join("missing-fpcalc.exe"))).unwrap_err();
        assert!(error.to_string().contains("Chromaprint"));
    }

    #[test]
    fn dry_run_and_move_keep_sources_recoverable() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("track.mp3");
        let destination = temp.path().join("duplicates");
        std::fs::write(&source, b"fixture").unwrap();
        let planned = move_duplicate(&source, &destination, false, true).unwrap();
        assert!(planned.dry_run);
        assert!(source.exists());
        let moved = move_duplicate(&source, &destination, false, false).unwrap();
        assert!(!source.exists());
        assert_eq!(
            std::fs::read(moved.destination.unwrap()).unwrap(),
            b"fixture"
        );
    }

    #[test]
    fn trash_action_is_non_destructive_in_dry_run() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("track.mp3");
        std::fs::write(&source, b"fixture").unwrap();
        let result = move_duplicate(&source, temp.path(), true, true).unwrap();
        assert!(result.sent_to_trash);
        assert!(source.exists());
    }
}
