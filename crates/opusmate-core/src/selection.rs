use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde::Serialize;
use walkdir::WalkDir;

use crate::formats::AudioFormat;
use crate::{CoreError, Result, error::io_error};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SelectionSummary {
    pub paths: Vec<PathBuf>,
    pub selected_directories: Vec<PathBuf>,
    pub valid_files: usize,
    pub total_bytes: u64,
    pub ignored_files: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PathValidation {
    pub exists: bool,
    pub is_file: bool,
    pub is_directory: bool,
}

pub fn inspect_paths(inputs: &[PathBuf]) -> Result<SelectionSummary> {
    let mut summary = SelectionSummary {
        paths: Vec::new(),
        selected_directories: Vec::new(),
        valid_files: 0,
        total_bytes: 0,
        ignored_files: 0,
    };
    let mut seen = HashSet::new();

    for input in inputs {
        let metadata = std::fs::metadata(input).map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                CoreError::InvalidInput(format!("No existe la ruta: {}", input.display()))
            } else {
                io_error(input, error)
            }
        })?;

        if metadata.is_file() {
            inspect_file(input, &mut summary, &mut seen)?;
        } else if metadata.is_dir() {
            let canonical =
                crate::paths::canonicalize(input).map_err(|error| io_error(input, error))?;
            if !summary.selected_directories.contains(&canonical) {
                summary.selected_directories.push(canonical);
            }
            for entry in WalkDir::new(input).follow_links(false) {
                let entry = entry?;
                if entry.file_type().is_file() {
                    inspect_file(entry.path(), &mut summary, &mut seen)?;
                }
            }
        } else {
            return Err(CoreError::InvalidInput(format!(
                "La ruta no es un archivo ni una carpeta: {}",
                input.display()
            )));
        }
    }

    Ok(summary)
}

pub fn validate_path(path: &Path) -> Result<PathValidation> {
    match std::fs::metadata(path) {
        Ok(metadata) => Ok(PathValidation {
            exists: true,
            is_file: metadata.is_file(),
            is_directory: metadata.is_dir(),
        }),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(PathValidation {
            exists: false,
            is_file: false,
            is_directory: false,
        }),
        Err(error) => Err(io_error(path, error)),
    }
}

fn inspect_file(
    path: &Path,
    summary: &mut SelectionSummary,
    seen: &mut HashSet<String>,
) -> Result<()> {
    let canonical = crate::paths::canonicalize(path).map_err(|error| io_error(path, error))?;
    let key = path_key(&canonical);
    if !seen.insert(key) {
        return Ok(());
    }

    if AudioFormat::from_path(&canonical).is_none() {
        summary.ignored_files += 1;
        return Ok(());
    }

    let metadata = std::fs::metadata(&canonical).map_err(|error| io_error(&canonical, error))?;
    summary.valid_files += 1;
    summary.total_bytes = summary.total_bytes.saturating_add(metadata.len());
    summary.paths.push(canonical);
    Ok(())
}

fn path_key(path: &Path) -> String {
    let value = path.to_string_lossy().into_owned();
    if cfg!(windows) {
        value.to_lowercase()
    } else {
        value
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inspects_nested_audio_and_deduplicates_overlapping_inputs() {
        let temp = tempfile::tempdir().unwrap();
        let album = temp.path().join("Álbum con espacios");
        std::fs::create_dir(&album).unwrap();
        let track = album.join("01 - canción.MP3");
        let ignored = album.join("portada.txt");
        std::fs::write(&track, [1, 2, 3, 4]).unwrap();
        std::fs::write(&ignored, [5, 6]).unwrap();

        let summary = inspect_paths(&[album, track.clone()]).unwrap();

        assert_eq!(summary.valid_files, 1);
        assert_eq!(summary.total_bytes, 4);
        assert_eq!(summary.ignored_files, 1);
        assert_eq!(summary.paths, [crate::paths::canonicalize(&track).unwrap()]);
    }

    #[test]
    fn reports_missing_paths_and_validates_manual_input() {
        let temp = tempfile::tempdir().unwrap();
        let missing = temp.path().join("missing");
        assert!(!validate_path(&missing).unwrap().exists);
        assert!(inspect_paths(std::slice::from_ref(&missing)).is_err());

        let validation = validate_path(temp.path()).unwrap();
        assert!(validation.exists);
        assert!(validation.is_directory);
    }

    #[test]
    fn counts_unsupported_files_without_rejecting_supported_audio() {
        let temp = tempfile::tempdir().unwrap();
        let audio = temp.path().join("tema.flac");
        let document = temp.path().join("notas.txt");
        std::fs::write(&audio, [0; 8]).unwrap();
        std::fs::write(&document, [0; 3]).unwrap();

        let summary = inspect_paths(&[audio, document]).unwrap();

        assert_eq!(summary.valid_files, 1);
        assert_eq!(summary.total_bytes, 8);
        assert_eq!(summary.ignored_files, 1);
    }
}
