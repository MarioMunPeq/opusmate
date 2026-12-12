use std::collections::HashSet;
use std::fs::{File, OpenOptions};
use std::io::copy;
use std::path::{Path, PathBuf};

use crate::error::io_error;
use crate::metatags::{metadata_from_tags, read_tags};
use crate::naming::{primary_artist, render_template, sanitize_filename};
use crate::progress::{NoProgress, ProgressSink};
use crate::{CoreError, Result};

pub const DEFAULT_ORGANIZE_TEMPLATE: &str = "{artist}/{album}/{track} - {title}";

#[derive(Debug, Clone)]
pub struct OrganizeOptions {
    pub paths: Vec<PathBuf>,
    pub destination: PathBuf,
    pub template: String,
    pub move_files: bool,
    pub dry_run: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrganizeResult {
    pub source: PathBuf,
    pub destination: Option<PathBuf>,
    pub moved: bool,
    pub error: Option<String>,
}

pub fn render_relative_path(template: &str, source: &Path) -> Result<PathBuf> {
    let tags = read_tags(source)?;
    let mut metadata = metadata_from_tags(&tags);
    metadata.artist = primary_artist(&metadata.artist_full);
    let mut parts = Vec::new();
    for component in template.split(['/', '\\']) {
        if component.trim().is_empty() {
            continue;
        }
        let rendered = render_template(component, &metadata, source)?;
        let safe = sanitize_filename(&rendered);
        if !safe.is_empty() {
            parts.push(safe);
        }
    }
    let Some(filename) = parts.pop() else {
        return Err(CoreError::InvalidInput(format!(
            "La plantilla {template:?} genera una ruta vacía."
        )));
    };
    let filename = format!(
        "{filename}{}",
        source
            .extension()
            .map(|extension| format!(".{}", extension.to_string_lossy()))
            .unwrap_or_default()
    );
    let mut relative = PathBuf::new();
    for part in parts {
        relative.push(part);
    }
    relative.push(filename);
    Ok(relative)
}

pub fn organize_files(options: &OrganizeOptions) -> Vec<OrganizeResult> {
    organize_files_with_progress(options, &NoProgress)
}

pub fn organize_files_with_progress(
    options: &OrganizeOptions,
    progress: &dyn ProgressSink,
) -> Vec<OrganizeResult> {
    let mut used = HashSet::new();
    let mut results = Vec::new();
    for (index, source) in options.paths.iter().enumerate() {
        if progress.is_cancelled() {
            break;
        }
        progress.update(index, options.paths.len(), source);
        results.push(organize_one(source, options, &mut used));
    }
    results
}

fn organize_one(
    source: &Path,
    options: &OrganizeOptions,
    used: &mut HashSet<String>,
) -> OrganizeResult {
    let relative = match render_relative_path(&options.template, source) {
        Ok(relative) => relative,
        Err(error) => return error_result(source, error),
    };
    let destination = options.destination.join(relative);
    if same_path(source, &destination) {
        return OrganizeResult {
            source: source.to_path_buf(),
            destination: Some(destination),
            moved: false,
            error: None,
        };
    }
    let destination = unique_destination(destination, used);
    if !options.dry_run
        && let Err(error) = copy_or_move(source, &destination, options.move_files)
    {
        return error_result(source, error);
    }
    OrganizeResult {
        source: source.to_path_buf(),
        destination: Some(destination),
        moved: options.move_files,
        error: None,
    }
}

fn unique_destination(destination: PathBuf, used: &mut HashSet<String>) -> PathBuf {
    let mut candidate = destination.clone();
    let mut counter = 2;
    while candidate.exists() || !used.insert(path_key(&candidate)) {
        let Some(filename) = candidate.file_name().map(|name| name.to_string_lossy()) else {
            break;
        };
        let path = Path::new(filename.as_ref());
        candidate = candidate.with_file_name(format!(
            "{} ({counter}){}",
            path.file_stem().unwrap_or_default().to_string_lossy(),
            path.extension()
                .map(|extension| format!(".{}", extension.to_string_lossy()))
                .unwrap_or_default()
        ));
        counter += 1;
    }
    used.insert(path_key(&candidate));
    candidate
}

fn path_key(path: &Path) -> String {
    path.to_string_lossy().to_lowercase()
}

fn same_path(left: &Path, right: &Path) -> bool {
    let left = crate::paths::canonical_or_original(left);
    let right = crate::paths::canonical_or_original(right);
    left == right
}

fn copy_or_move(source: &Path, destination: &Path, move_file: bool) -> Result<()> {
    let parent = destination.parent().unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(parent).map_err(|error| io_error(parent, error))?;

    let mut input = File::open(source).map_err(|error| io_error(source, error))?;
    let mut output = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(destination)
        .map_err(|error| io_error(destination, error))?;
    let copy_result = copy(&mut input, &mut output)
        .map(|_| ())
        .map_err(|error| io_error(destination, error))
        .and_then(|()| {
            let permissions = std::fs::metadata(source)
                .map_err(|error| io_error(source, error))?
                .permissions();
            output
                .set_permissions(permissions)
                .map_err(|error| io_error(destination, error))
        });
    if let Err(error) = copy_result {
        drop(output);
        let _ = std::fs::remove_file(destination);
        return Err(error);
    }
    drop(output);

    if move_file {
        if let Err(error) = std::fs::remove_file(source) {
            if let Err(cleanup_error) = std::fs::remove_file(destination) {
                return Err(CoreError::Metadata(format!(
                    "No se pudo retirar el origen {} ({error}); la copia quedó en {} y tampoco se pudo revertir ({cleanup_error}).",
                    source.display(),
                    destination.display()
                )));
            }
            return Err(io_error(source, error));
        }
    }
    Ok(())
}

fn error_result(source: &Path, error: CoreError) -> OrganizeResult {
    OrganizeResult {
        source: source.to_path_buf(),
        destination: None,
        moved: false,
        error: Some(error.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metatags::{TagUpdates, write_tags};

    fn make_mp3(path: &Path, artist: &str, title: &str) {
        let frame_size = 417;
        let mut bytes = Vec::new();
        for _ in 0..4 {
            bytes.extend_from_slice(&[0xff, 0xfb, 0x90, 0x00]);
            bytes.extend(std::iter::repeat_n(0, frame_size - 4));
        }
        std::fs::write(path, bytes).unwrap();
        write_tags(
            path,
            &TagUpdates::from([
                ("artist".to_owned(), Some(artist.to_owned())),
                ("album".to_owned(), Some("Álbum".to_owned())),
                ("track".to_owned(), Some("2".to_owned())),
                ("title".to_owned(), Some(title.to_owned())),
            ]),
            false,
        )
        .unwrap();
    }

    #[test]
    fn renders_safe_artist_album_and_track_paths() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("source.mp3");
        make_mp3(&source, "Artista A feat. Artista B", "Canción/versión");

        let result =
            render_relative_path("{artist}/{album}/{track:02} - {title}", &source).unwrap();

        assert_eq!(
            result,
            PathBuf::from("Artista A")
                .join("Álbum")
                .join("02 - Canción-versión.mp3")
        );
        assert_eq!(
            render_relative_path("{artist_full}", &source).unwrap(),
            PathBuf::from("Artista A feat. Artista B.mp3")
        );
    }

    #[test]
    fn dry_run_plans_unique_destinations_without_copying() {
        let temp = tempfile::tempdir().unwrap();
        let first = temp.path().join("first.mp3");
        let second = temp.path().join("second.mp3");
        let destination = temp.path().join("organized");
        make_mp3(&first, "Artista", "Tema");
        make_mp3(&second, "Artista", "Tema");

        let results = organize_files(&OrganizeOptions {
            paths: vec![first.clone(), second.clone()],
            destination: destination.clone(),
            template: "{artist}/{title}".to_owned(),
            move_files: false,
            dry_run: true,
        });

        assert!(results.iter().all(|result| result.error.is_none()));
        assert_eq!(
            results[1]
                .destination
                .as_ref()
                .unwrap()
                .file_name()
                .unwrap(),
            "Tema (2).mp3"
        );
        assert!(first.exists());
        assert!(second.exists());
        assert!(!destination.exists());
    }

    #[test]
    fn move_removes_source_only_after_copy_succeeds() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("source.mp3");
        make_mp3(&source, "Artista", "Tema");

        let results = organize_files(&OrganizeOptions {
            paths: vec![source.clone()],
            destination: temp.path().join("organized"),
            template: "{artist}/{title}".to_owned(),
            move_files: true,
            dry_run: false,
        });

        let result = &results[0];
        assert!(result.error.is_none());
        assert!(result.moved);
        assert!(!source.exists());
        assert!(result.destination.as_ref().unwrap().is_file());
    }
}
