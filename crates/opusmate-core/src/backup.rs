use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::error::io_error;
use crate::progress::{NoProgress, ProgressSink};
use crate::{CoreError, Result};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupEntry {
    pub original: PathBuf,
    pub backup: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Backup {
    pub directory: PathBuf,
    pub entries: Vec<BackupEntry>,
}

#[derive(Debug, Serialize, Deserialize)]
struct Manifest {
    created_unix_seconds: u64,
    label: String,
    files: Vec<BackupEntry>,
}

pub fn default_backup_root() -> PathBuf {
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        return PathBuf::from(local).join("opusmate").join("backups");
    }
    if let Some(data) = std::env::var_os("XDG_DATA_HOME") {
        return PathBuf::from(data).join("opusmate").join("backups");
    }
    std::env::temp_dir().join("opusmate").join("backups")
}

pub fn create_backup(paths: &[PathBuf], destination: Option<&Path>, label: &str) -> Result<Backup> {
    create_backup_with_progress(paths, destination, label, &NoProgress)
}

pub fn create_backup_with_progress(
    paths: &[PathBuf],
    destination: Option<&Path>,
    label: &str,
    progress: &dyn ProgressSink,
) -> Result<Backup> {
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let safe_label = sanitize_label(label);
    let base = destination
        .map(Path::to_path_buf)
        .unwrap_or_else(default_backup_root);
    std::fs::create_dir_all(&base).map_err(|error| io_error(&base, error))?;
    let mut suffix = 0_u32;
    let directory = loop {
        let name = if suffix == 0 {
            format!("{timestamp}-{safe_label}")
        } else {
            format!("{timestamp}-{safe_label}-{suffix}")
        };
        let candidate = base.join(name);
        match std::fs::create_dir(&candidate) {
            Ok(()) => break candidate,
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                suffix = suffix.saturating_add(1);
            }
            Err(error) => return Err(io_error(&candidate, error)),
        }
    };

    let mut entries = Vec::new();
    let mut used_names = HashSet::new();
    for (index, source) in paths.iter().enumerate() {
        if progress.is_cancelled() {
            let _ = std::fs::remove_dir_all(&directory);
            return Err(CoreError::Cancelled);
        }
        progress.update(index, paths.len(), source);
        if !source.is_file() {
            continue;
        }
        let original = crate::paths::canonical_or_original(source);
        let name = unique_name(source.file_name().unwrap_or_default(), &mut used_names);
        let backup_path = directory.join(name);
        if let Err(error) = std::fs::copy(&original, &backup_path) {
            let _ = std::fs::remove_dir_all(&directory);
            return Err(io_error(&original, error));
        }
        entries.push(BackupEntry {
            original,
            backup: backup_path,
        });
    }

    let manifest = Manifest {
        created_unix_seconds: timestamp,
        label: safe_label,
        files: entries.clone(),
    };
    let encoded = serde_json::to_vec_pretty(&manifest).map_err(|error| {
        CoreError::InvalidInput(format!("No se pudo serializar el manifiesto: {error}"))
    })?;
    let manifest_path = directory.join("manifest.json");
    if let Err(error) = std::fs::write(&manifest_path, encoded) {
        let _ = std::fs::remove_dir_all(&directory);
        return Err(io_error(manifest_path, error));
    }
    Ok(Backup { directory, entries })
}

pub fn read_backup(source: &Path) -> Result<Backup> {
    let manifest_path = if source.is_dir() {
        source.join("manifest.json")
    } else {
        source.to_path_buf()
    };
    let contents =
        std::fs::read(&manifest_path).map_err(|error| io_error(&manifest_path, error))?;
    let manifest: Manifest = serde_json::from_slice(&contents).map_err(|error| {
        CoreError::InvalidInput(format!(
            "El manifiesto de copia está dañado ({}): {error}",
            manifest_path.display()
        ))
    })?;
    Ok(Backup {
        directory: manifest_path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .to_path_buf(),
        entries: manifest.files,
    })
}

pub fn restore_backup(backup: &Backup, dry_run: bool) -> Result<Vec<BackupEntry>> {
    let mut restored = Vec::new();
    for entry in &backup.entries {
        if !entry.backup.is_file() {
            continue;
        }
        if !dry_run {
            if let Some(parent) = entry.original.parent() {
                std::fs::create_dir_all(parent).map_err(|error| io_error(parent, error))?;
            }
            std::fs::copy(&entry.backup, &entry.original)
                .map_err(|error| io_error(&entry.original, error))?;
        }
        restored.push(entry.clone());
    }
    Ok(restored)
}

pub fn list_backups(destination: Option<&Path>) -> Result<Vec<PathBuf>> {
    let root = destination
        .map(Path::to_path_buf)
        .unwrap_or_else(default_backup_root);
    if !root.is_dir() {
        return Ok(Vec::new());
    }
    let mut backups = Vec::new();
    for entry in std::fs::read_dir(&root).map_err(|error| io_error(&root, error))? {
        let path = entry.map_err(|error| io_error(&root, error))?.path();
        if path.join("manifest.json").is_file() {
            backups.push(path);
        }
    }
    backups.sort_by(|left, right| right.file_name().cmp(&left.file_name()));
    Ok(backups)
}

fn sanitize_label(label: &str) -> String {
    let label: String = label
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || matches!(character, '-' | '_') {
                character
            } else {
                '-'
            }
        })
        .collect();
    let label = label.trim_matches('-');
    if label.is_empty() {
        "backup".to_owned()
    } else {
        label.to_owned()
    }
}

fn unique_name(name: &std::ffi::OsStr, used: &mut HashSet<String>) -> String {
    let original = name.to_string_lossy();
    let path = Path::new(original.as_ref());
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let extension = path.extension().map(|value| value.to_string_lossy());
    let mut index = 0_u32;
    loop {
        let candidate = if index == 0 {
            original.to_string()
        } else if let Some(extension) = &extension {
            format!("{stem}-{index}.{extension}")
        } else {
            format!("{stem}-{index}")
        };
        if used.insert(candidate.to_ascii_lowercase()) {
            return candidate;
        }
        index += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backup_manifest_can_restore_files_and_dry_run_is_read_only() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("track.mp3");
        std::fs::write(&source, b"before").unwrap();
        let backup = create_backup(
            std::slice::from_ref(&source),
            Some(&temp.path().join("backups")),
            "meta edit",
        )
        .unwrap();
        std::fs::write(&source, b"after").unwrap();

        assert_eq!(restore_backup(&backup, true).unwrap().len(), 1);
        assert_eq!(std::fs::read(&source).unwrap(), b"after");
        assert_eq!(
            restore_backup(&read_backup(&backup.directory).unwrap(), false)
                .unwrap()
                .len(),
            1
        );
        assert_eq!(std::fs::read(&source).unwrap(), b"before");
        assert_eq!(
            list_backups(Some(&temp.path().join("backups"))).unwrap(),
            [backup.directory]
        );
    }

    #[test]
    fn duplicate_names_get_distinct_backup_paths() {
        let temp = tempfile::tempdir().unwrap();
        let first = temp.path().join("a/track.mp3");
        let second = temp.path().join("b/track.mp3");
        std::fs::create_dir_all(first.parent().unwrap()).unwrap();
        std::fs::create_dir_all(second.parent().unwrap()).unwrap();
        std::fs::write(&first, b"one").unwrap();
        std::fs::write(&second, b"two").unwrap();

        let backup =
            create_backup(&[first, second], Some(&temp.path().join("backups")), "tags").unwrap();
        assert_ne!(backup.entries[0].backup, backup.entries[1].backup);
        assert_ne!(
            std::fs::read(&backup.entries[0].backup).unwrap(),
            std::fs::read(&backup.entries[1].backup).unwrap()
        );
    }
}
