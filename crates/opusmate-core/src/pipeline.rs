use std::collections::HashSet;
use std::path::{Path, PathBuf};

use rayon::prelude::*;

use crate::bitrate::BitrateChoice;
use crate::convert::{ConversionOptions, ConversionResult, ConversionStatus, convert_file};
use crate::formats::OutputFormat;
use crate::library::{converted_paths, mark_conversion};
use crate::{CoreError, Result};

#[derive(Debug, Clone)]
pub struct BatchConversionOptions {
    pub input_root: PathBuf,
    pub output_root: PathBuf,
    pub format: OutputFormat,
    pub quality: BitrateChoice,
    pub copy_covers: bool,
    pub clean_tags: bool,
    pub normalize: bool,
    pub target_lufs: f32,
    pub ffmpeg: PathBuf,
    pub dry_run: bool,
    pub threads: Option<usize>,
    pub database: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatchConversionEntry {
    pub source: PathBuf,
    pub destination: PathBuf,
    pub result: Option<ConversionResult>,
    pub error: Option<String>,
}

pub fn convert_many(
    sources: &[PathBuf],
    options: &BatchConversionOptions,
) -> Result<Vec<BatchConversionEntry>> {
    if options.threads == Some(0) {
        return Err(CoreError::InvalidInput(
            "El número de procesos de conversión debe ser mayor que cero.".to_owned(),
        ));
    }
    if !options.input_root.is_dir() {
        return Err(CoreError::InvalidInput(format!(
            "La carpeta de origen no existe: {}",
            options.input_root.display()
        )));
    }
    let input_root = crate::paths::canonical_or_original(&options.input_root);
    let already_converted = options
        .database
        .as_deref()
        .map(converted_paths)
        .transpose()?
        .unwrap_or_default();
    let thread_count = options.threads.unwrap_or_else(rayon::current_num_threads);
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(thread_count)
        .build()
        .map_err(|error| {
            CoreError::InvalidInput(format!("No se pudo iniciar el grupo de procesos: {error}"))
        })?;

    let mut results = pool.install(|| {
        sources
            .par_iter()
            .map(|source| convert_one(source, &input_root, options, &already_converted))
            .collect::<Vec<_>>()
    });

    if !options.dry_run
        && let Some(database) = options.database.as_deref()
    {
        for entry in &mut results {
            let Some(result) = &entry.result else {
                continue;
            };
            if result.status == ConversionStatus::Converted
                && let Err(error) = mark_conversion(database, &entry.source, &result.destination)
            {
                entry.error = Some(format!(
                    "Se convirtió el archivo, pero no se pudo actualizar la biblioteca: {error}"
                ));
            }
        }
    }
    Ok(results)
}

fn convert_one(
    source: &Path,
    input_root: &Path,
    options: &BatchConversionOptions,
    already_converted: &HashSet<PathBuf>,
) -> BatchConversionEntry {
    let source_absolute = crate::paths::canonical_or_original(source);
    let destination = match source_absolute.strip_prefix(input_root) {
        Ok(relative) => {
            let mut destination = options.output_root.join(relative);
            destination.set_extension(options.format.extension());
            destination
        }
        Err(_) => {
            return BatchConversionEntry {
                source: source.to_path_buf(),
                destination: options.output_root.clone(),
                result: None,
                error: Some(format!(
                    "El archivo {} no pertenece a la carpeta de origen {}.",
                    source.display(),
                    input_root.display()
                )),
            };
        }
    };
    if already_converted.contains(&source_absolute) {
        return BatchConversionEntry {
            source: source.to_path_buf(),
            destination: destination.clone(),
            result: Some(ConversionResult {
                source: source.to_path_buf(),
                destination,
                status: ConversionStatus::Skipped,
                bitrate_kbps: None,
                warnings: vec![
                    crate::message::Message::new("warning.alreadyInLibrary")
                        .es("Ya figura como convertida en la biblioteca."),
                ],
                warning_es: Some("Ya figura como convertida en la biblioteca.".to_owned()),
            }),
            error: None,
        };
    }

    match convert_file(&ConversionOptions {
        source: source.to_path_buf(),
        destination: destination.clone(),
        format: options.format,
        quality: options.quality,
        source_kbps: None,
        source_is_lossless: false,
        copy_covers: options.copy_covers,
        clean_tags: options.clean_tags,
        normalize: options.normalize,
        target_lufs: options.target_lufs,
        ffmpeg: options.ffmpeg.clone(),
        dry_run: options.dry_run,
    }) {
        Ok(result) => BatchConversionEntry {
            source: source.to_path_buf(),
            destination,
            result: Some(result),
            error: None,
        },
        Err(error) => BatchConversionEntry {
            source: source.to_path_buf(),
            destination,
            result: None,
            error: Some(error.to_string()),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::{mark_converted, scan_library};

    fn make_mp3(path: &Path) {
        let frame_size = 417;
        let mut bytes = Vec::new();
        for _ in 0..4 {
            bytes.extend_from_slice(&[0xff, 0xfb, 0x90, 0x00]);
            bytes.extend(std::iter::repeat_n(0, frame_size - 4));
        }
        std::fs::write(path, bytes).unwrap();
    }

    #[test]
    fn plans_folder_conversion_in_parallel_without_creating_outputs() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("music");
        let first = root.join("album/01.mp3");
        let second = root.join("album/02.mp3");
        std::fs::create_dir_all(first.parent().unwrap()).unwrap();
        make_mp3(&first);
        make_mp3(&second);
        let output = temp.path().join("opus");

        let results = convert_many(
            &[first.clone(), second.clone()],
            &BatchConversionOptions {
                input_root: root,
                output_root: output.clone(),
                format: OutputFormat::Opus,
                quality: BitrateChoice::Preset(128),
                copy_covers: false,
                clean_tags: false,
                normalize: false,
                target_lufs: -18.0,
                ffmpeg: temp.path().join("ffmpeg-not-installed.exe"),
                dry_run: true,
                threads: Some(2),
                database: None,
            },
        )
        .unwrap();

        assert_eq!(results.len(), 2);
        assert!(results.iter().all(|entry| entry.error.is_none()));
        assert_eq!(results[0].destination, output.join("album").join("01.opus"));
        assert_eq!(results[1].destination, output.join("album").join("02.opus"));
        assert!(!output.exists());
    }

    #[test]
    fn skips_sources_already_marked_converted_in_library() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("music");
        let source = root.join("track.mp3");
        std::fs::create_dir_all(&root).unwrap();
        make_mp3(&source);
        let database = temp.path().join("library.sqlite3");
        scan_library(&root, &database).unwrap();
        mark_converted(&database, &source).unwrap();

        let results = convert_many(
            std::slice::from_ref(&source),
            &BatchConversionOptions {
                input_root: root,
                output_root: temp.path().join("opus"),
                format: OutputFormat::Opus,
                quality: BitrateChoice::Preset(128),
                copy_covers: false,
                clean_tags: false,
                normalize: false,
                target_lufs: -18.0,
                ffmpeg: temp.path().join("ffmpeg-not-installed.exe"),
                dry_run: false,
                threads: Some(1),
                database: Some(database),
            },
        )
        .unwrap();

        assert_eq!(
            results[0].result.as_ref().unwrap().status,
            ConversionStatus::Skipped
        );
        assert!(results[0].error.is_none());
    }
}
