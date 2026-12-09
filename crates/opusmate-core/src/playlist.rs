use std::path::{Path, PathBuf};

use crate::error::io_error;
use crate::{CoreError, Result};

pub fn build_m3u(paths: &[PathBuf], base_directory: Option<&Path>) -> Result<String> {
    let mut lines = vec!["#EXTM3U".to_owned()];
    for path in paths {
        let absolute = path.canonicalize().unwrap_or_else(|_| path.clone());
        let entry = if let Some(base) = base_directory {
            match absolute.strip_prefix(base.canonicalize().unwrap_or_else(|_| base.to_path_buf()))
            {
                Ok(relative) => relative.to_string_lossy().replace('\\', "/"),
                Err(_) => {
                    if absolute.is_absolute() {
                        absolute.to_string_lossy().replace('\\', "/")
                    } else {
                        return Err(CoreError::InvalidInput(format!(
                            "No se pudo resolver la ruta de la lista: {}",
                            path.display()
                        )));
                    }
                }
            }
        } else {
            absolute.to_string_lossy().replace('\\', "/")
        };
        lines.push(entry);
    }
    Ok(format!("{}\n", lines.join("\n")))
}

pub fn write_m3u(
    paths: &[PathBuf],
    output: &Path,
    base_directory: Option<&Path>,
    dry_run: bool,
) -> Result<PathBuf> {
    let content = build_m3u(paths, base_directory)?;
    if !dry_run {
        if let Some(parent) = output.parent() {
            std::fs::create_dir_all(parent).map_err(|error| io_error(parent, error))?;
        }
        std::fs::write(output, content).map_err(|error| io_error(output, error))?;
    }
    Ok(output.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_relative_utf8_playlist_and_includes_newline() {
        let base = Path::new("music");
        let paths = vec![PathBuf::from("music/Artista/Tema.flac")];
        let result = build_m3u(&paths, Some(base)).unwrap();
        assert_eq!(result, "#EXTM3U\nArtista/Tema.flac\n");
    }

    #[test]
    fn dry_run_does_not_create_playlist() {
        let temp = tempfile::tempdir().unwrap();
        let output = temp.path().join("lists/list.m3u");
        write_m3u(&[], &output, None, true).unwrap();
        assert!(!output.exists());
    }
}
