use std::path::{Path, PathBuf};

use rusqlite::{Connection, OptionalExtension, params};
use walkdir::WalkDir;

use crate::formats::AudioFormat;
use crate::{CoreError, Result, error::io_error};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryScanSummary {
    pub root: PathBuf,
    pub total: usize,
    pub added: usize,
    pub updated: usize,
    pub unchanged: usize,
}

pub fn scan_library(root: &Path, database: &Path) -> Result<LibraryScanSummary> {
    if !root.is_dir() {
        return Err(CoreError::InvalidInput(format!(
            "La carpeta de música no existe o no es una carpeta: {}",
            root.display()
        )));
    }

    if let Some(parent) = database.parent() {
        std::fs::create_dir_all(parent).map_err(|error| io_error(parent, error))?;
    }
    let mut connection =
        Connection::open(database).map_err(|error| CoreError::Database(error))?;
    connection.execute_batch(
        "PRAGMA journal_mode = WAL;
         CREATE TABLE IF NOT EXISTS files (
             path TEXT PRIMARY KEY NOT NULL,
             size INTEGER NOT NULL,
             mtime_ns INTEGER NOT NULL,
             format TEXT NOT NULL,
             status TEXT NOT NULL DEFAULT 'pending'
         );
         CREATE INDEX IF NOT EXISTS idx_files_status ON files(status);",
    )?;

    let transaction = connection.transaction()?;
    let mut summary = LibraryScanSummary {
        root: root.to_path_buf(),
        total: 0,
        added: 0,
        updated: 0,
        unchanged: 0,
    };

    for entry in WalkDir::new(root).follow_links(false) {
        let entry = entry?;
        if !entry.file_type().is_file() || AudioFormat::from_path(entry.path()).is_none() {
            continue;
        }
        summary.total += 1;
        let path = entry.path();
        let metadata = entry.metadata().map_err(|error| io_error(path, error))?;
        let modified_ns = metadata
            .modified()
            .ok()
            .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|duration| duration.as_nanos().min(i64::MAX as u128) as i64)
            .unwrap_or_default();
        let path_key = canonical_or_absolute(path);
        let previous: Option<(i64, i64)> = transaction
            .query_row(
                "SELECT size, mtime_ns FROM files WHERE path = ?1",
                [&path_key],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        let format = AudioFormat::from_path(path)
            .expect("audio extension was checked before processing");
        let size = metadata.len().min(i64::MAX as u64) as i64;

        match previous {
            Some((old_size, old_modified)) if old_size == size && old_modified == modified_ns => {
                summary.unchanged += 1;
            }
            Some(_) => {
                transaction.execute(
                    "UPDATE files SET size = ?2, mtime_ns = ?3, format = ?4, status = 'pending'
                     WHERE path = ?1",
                    params![path_key, size, modified_ns, format.extension()],
                )?;
                summary.updated += 1;
            }
            None => {
                transaction.execute(
                    "INSERT INTO files(path, size, mtime_ns, format) VALUES (?1, ?2, ?3, ?4)",
                    params![path_key, size, modified_ns, format.extension()],
                )?;
                summary.added += 1;
            }
        }
    }
    transaction.commit()?;
    Ok(summary)
}

fn canonical_or_absolute(path: &Path) -> String {
    path.canonicalize()
        .unwrap_or_else(|_| path.to_path_buf())
        .to_string_lossy()
        .into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn incremental_scan_only_updates_new_or_changed_files() {
        let temp = tempfile::tempdir().unwrap();
        let music = temp.path().join("music");
        std::fs::create_dir_all(&music).unwrap();
        let track = music.join("track.mp3");
        let database = temp.path().join("library.sqlite3");
        std::fs::write(&track, b"fixture, no decoder required").unwrap();

        let first = scan_library(&music, &database).unwrap();
        let second = scan_library(&music, &database).unwrap();
        assert_eq!((first.total, first.added, first.unchanged), (1, 1, 0));
        assert_eq!((second.added, second.updated, second.unchanged), (0, 0, 1));

        std::fs::write(&track, b"changed fixture").unwrap();
        let third = scan_library(&music, &database).unwrap();
        assert_eq!(third.updated, 1);
        assert_eq!(third.added, 0);
    }

    #[test]
    fn rejects_missing_library_root_in_spanish() {
        let temp = tempfile::tempdir().unwrap();
        let error = scan_library(
            &temp.path().join("missing"),
            &temp.path().join("library.sqlite3"),
        )
        .unwrap_err();
        assert!(error.to_string().contains("carpeta de música"));
    }
}
