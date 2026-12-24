use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use rayon::prelude::*;
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use walkdir::WalkDir;

use crate::audio_analysis::{AudioProbe, probe_audio_info};
use crate::compare::{LibrarySavings, savings_from_totals};
use crate::duplicates::hash_file_with_progress;
use crate::formats::AudioFormat;
use crate::metatags::{TagSnapshot, first_value, read_tag_snapshot};
use crate::progress::{NoProgress, ProgressSink};
use crate::reports::{ReportFormat, ReportResult, write_report};
use crate::{CoreError, Result, error::io_error};

// SQLite's WAL/schema setup is performed when each library connection opens.
// Serialize that short setup phase so concurrent first readers cannot race the
// initial journal/schema creation. Queries continue concurrently after setup.
static LIBRARY_OPEN_LOCK: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LibraryScanSummary {
    pub root: PathBuf,
    pub total: usize,
    pub added: usize,
    pub updated: usize,
    pub unchanged: usize,
    pub warnings: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LibraryEntry {
    pub path: PathBuf,
    pub size_bytes: u64,
    pub format: String,
    pub status: String,
    pub hash: Option<String>,
    pub artist: String,
    pub title: String,
    pub album: String,
    pub has_cover: bool,
    pub bitrate_kbps: Option<u32>,
    pub duration_seconds: Option<f64>,
    pub warning: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LibraryStats {
    pub total: usize,
    pub total_bytes: u64,
    pub pending: usize,
    pub converted: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct LibraryReportRow {
    pub record_type: String,
    pub track_count: Option<usize>,
    pub original_bytes: Option<u64>,
    pub converted_bytes: Option<u64>,
    pub saved_bytes: Option<i64>,
    pub reduction_percent: Option<f64>,
    pub path: Option<String>,
    pub format: Option<String>,
    pub status: Option<String>,
    pub artist: Option<String>,
    pub title: Option<String>,
    pub album: Option<String>,
    pub file_bytes: Option<u64>,
    pub converted_path: Option<String>,
    pub has_cover: Option<bool>,
    pub bitrate_kbps: Option<u32>,
    pub duration_seconds: Option<f64>,
    pub warning: Option<String>,
}

pub fn export_library_report(
    database: &Path,
    output: &Path,
    format: ReportFormat,
    dry_run: bool,
) -> Result<ReportResult> {
    if output.exists() && !dry_run {
        return Err(CoreError::InvalidInput(format!(
            "Ya existe un informe de biblioteca en {}; elige otra ruta para no sobrescribirlo.",
            output.display()
        )));
    }
    let stats = library_stats(database)?;
    let savings = library_conversion_savings(database)?;
    let mut rows = vec![LibraryReportRow {
        record_type: "summary".to_owned(),
        track_count: Some(stats.total),
        original_bytes: Some(savings.original_bytes),
        converted_bytes: Some(savings.converted_bytes),
        saved_bytes: Some(savings.saved_bytes),
        reduction_percent: savings.reduction_percent,
        path: None,
        format: None,
        status: None,
        artist: None,
        title: None,
        album: None,
        file_bytes: None,
        converted_path: None,
        has_cover: None,
        bitrate_kbps: None,
        duration_seconds: None,
        warning: None,
    }];
    let page_size = 1000;
    let mut offset = 0;
    loop {
        let page =
            list_library_filtered_page(database, None, None, "title", true, page_size, offset)?;
        let page_len = page.len();
        rows.extend(page.into_iter().map(|entry| LibraryReportRow {
            record_type: "track".to_owned(),
            track_count: None,
            original_bytes: None,
            converted_bytes: None,
            saved_bytes: None,
            reduction_percent: None,
            path: Some(crate::paths::to_display(&entry.path)),
            format: Some(entry.format),
            status: Some(entry.status),
            artist: Some(entry.artist),
            title: Some(entry.title),
            album: Some(entry.album),
            file_bytes: Some(entry.size_bytes),
            converted_path: None,
            has_cover: Some(entry.has_cover),
            bitrate_kbps: entry.bitrate_kbps,
            duration_seconds: entry.duration_seconds,
            warning: entry.warning,
        }));
        if page_len < page_size {
            break;
        }
        offset = offset.saturating_add(page_len);
    }
    write_report(output, &rows, format, dry_run)
}

pub fn scan_library(root: &Path, database: &Path) -> Result<LibraryScanSummary> {
    scan_library_with_progress(root, database, &NoProgress)
}

pub fn scan_library_with_progress(
    root: &Path,
    database: &Path,
    progress: &dyn ProgressSink,
) -> Result<LibraryScanSummary> {
    if !root.is_dir() {
        return Err(CoreError::InvalidInput(format!(
            "La carpeta de música no existe o no es una carpeta: {}",
            root.display()
        )));
    }

    progress.stage("progress.openingDatabase");
    if let Some(parent) = database
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        std::fs::create_dir_all(parent).map_err(|error| io_error(parent, error))?;
    }
    let mut connection = open_library(database)?;

    progress.stage("progress.findingAudio");
    let mut files = Vec::new();
    for entry in WalkDir::new(root).follow_links(false) {
        if progress.is_cancelled() {
            return Err(CoreError::Cancelled);
        }
        let entry = entry?;
        if entry.file_type().is_file() && AudioFormat::from_path(entry.path()).is_some() {
            files.push(entry.into_path());
            if files.len() % 256 == 0 {
                let last = files.last().cloned().unwrap_or_else(|| root.to_path_buf());
                progress.update(0, 0, &last);
            }
        }
    }
    let total = files.len();
    progress.update(0, total, root);

    progress.stage("progress.checkingChanges");
    let mut summary = LibraryScanSummary {
        root: root.to_path_buf(),
        total,
        added: 0,
        updated: 0,
        unchanged: 0,
        warnings: 0,
    };
    let mut items = Vec::with_capacity(total);
    for path in files {
        if progress.is_cancelled() {
            return Err(CoreError::Cancelled);
        }
        let metadata = std::fs::metadata(&path).map_err(|error| io_error(&path, error))?;
        let modified_ns = metadata
            .modified()
            .ok()
            .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|duration| duration.as_nanos().min(i64::MAX as u128) as i64)
            .unwrap_or_default();
        let path_key = canonical_or_absolute(&path);
        let previous: Option<(i64, i64)> = connection
            .query_row(
                "SELECT size, mtime_ns FROM files WHERE path = ?1",
                [&path_key],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        let format = AudioFormat::from_path(&path)
            .expect("audio extension was checked before processing")
            .extension();
        let size = metadata.len().min(i64::MAX as u64) as i64;
        let unchanged = previous.is_some_and(|(old_size, old_modified)| {
            old_size == size && old_modified == modified_ns
        });
        if unchanged {
            summary.unchanged += 1;
        }
        items.push(ScanItem {
            path,
            path_key,
            size,
            modified_ns,
            format,
            exists: previous.is_some(),
            unchanged,
        });
    }

    // La lectura de etiquetas/hashes se paraleliza y no toca SQLite. Así no se
    // mantiene ningún bloqueo de escritura mientras se procesan los archivos.
    progress.stage("progress.readingTags");
    let processed = AtomicUsize::new(0);
    let prepared = items
        .into_par_iter()
        .map(|item| {
            if progress.is_cancelled() {
                return Err(CoreError::Cancelled);
            }
            let indexed = if item.unchanged {
                None
            } else {
                Some(index_file_with_progress(&item.path, item.size, progress)?)
            };
            let done = processed.fetch_add(1, Ordering::Relaxed) + 1;
            progress.update(done, total, &item.path);
            Ok(PreparedFile { item, indexed })
        })
        .collect::<Result<Vec<_>>>()?;
    let present_paths = prepared
        .iter()
        .map(|entry| entry.item.path_key.clone())
        .collect::<HashSet<_>>();

    progress.stage("progress.savingIndex");
    for chunk in prepared.chunks(256) {
        if progress.is_cancelled() {
            return Err(CoreError::Cancelled);
        }
        let transaction = connection.transaction()?;
        for entry in chunk {
            let Some(indexed) = &entry.indexed else {
                continue;
            };
            summary.warnings += usize::from(indexed.warning.is_some());
            if entry.item.exists {
                transaction.execute(
                    "UPDATE files SET size = ?2, mtime_ns = ?3, format = ?4, status = 'pending',
                        hash = ?5, artist = ?6, title = ?7, album = ?8, has_cover = ?9,
                        bitrate_kbps = ?10, duration_seconds = ?11, warning = ?12
                     WHERE path = ?1",
                    params![
                        entry.item.path_key,
                        entry.item.size,
                        entry.item.modified_ns,
                        entry.item.format,
                        indexed.hash,
                        indexed.artist,
                        indexed.title,
                        indexed.album,
                        indexed.has_cover,
                        indexed.bitrate_kbps,
                        indexed.duration_seconds,
                        indexed.warning
                    ],
                )?;
                summary.updated += 1;
            } else {
                transaction.execute(
                    "INSERT INTO files(
                        path, size, mtime_ns, format, hash, artist, title, album, has_cover,
                        bitrate_kbps, duration_seconds, warning
                     ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
                    params![
                        entry.item.path_key,
                        entry.item.size,
                        entry.item.modified_ns,
                        entry.item.format,
                        indexed.hash,
                        indexed.artist,
                        indexed.title,
                        indexed.album,
                        indexed.has_cover,
                        indexed.bitrate_kbps,
                        indexed.duration_seconds,
                        indexed.warning
                    ],
                )?;
                summary.added += 1;
            }
        }
        transaction.commit()?;
    }
    let root_path = crate::paths::canonical_or_original(root);
    let stale_paths = {
        let mut statement = connection.prepare("SELECT path FROM files")?;
        let rows = statement.query_map([], |row| row.get::<_, String>(0))?;
        rows.collect::<rusqlite::Result<Vec<_>>>()?
            .into_iter()
            .filter(|path| {
                PathBuf::from(path).starts_with(&root_path) && !present_paths.contains(path)
            })
            .collect::<Vec<_>>()
    };
    if !stale_paths.is_empty() {
        let transaction = connection.transaction()?;
        for path in stale_paths {
            transaction.execute("DELETE FROM files WHERE path = ?1", [&path])?;
        }
        transaction.commit()?;
    }
    progress.update(total, total, root);
    Ok(summary)
}

struct ScanItem {
    path: PathBuf,
    path_key: String,
    size: i64,
    modified_ns: i64,
    format: &'static str,
    exists: bool,
    unchanged: bool,
}

struct PreparedFile {
    item: ScanItem,
    indexed: Option<IndexedFile>,
}

pub fn discover_audio_files(root: &Path) -> Result<Vec<PathBuf>> {
    if !root.is_dir() {
        return Err(CoreError::InvalidInput(format!(
            "La carpeta de música no existe o no es una carpeta: {}",
            root.display()
        )));
    }
    let mut files = WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .filter_map(|entry| match entry {
            Ok(entry) if entry.file_type().is_file() => {
                AudioFormat::from_path(entry.path()).map(|_| Ok(entry.into_path()))
            }
            Ok(_) => None,
            Err(error) => Some(Err(CoreError::Walk(error))),
        })
        .collect::<Result<Vec<_>>>()?;
    files.sort_by_key(|path| path.to_string_lossy().to_lowercase());
    Ok(files)
}

pub fn list_library(
    database: &Path,
    search: Option<&str>,
    limit: usize,
) -> Result<Vec<LibraryEntry>> {
    list_library_page(database, search, limit, 0)
}

pub fn list_library_page(
    database: &Path,
    search: Option<&str>,
    limit: usize,
    offset: usize,
) -> Result<Vec<LibraryEntry>> {
    list_library_filtered_page(database, search, None, "path", true, limit, offset)
}

pub fn list_library_filtered_page(
    database: &Path,
    search: Option<&str>,
    filter: Option<&str>,
    sort_field: &str,
    ascending: bool,
    limit: usize,
    offset: usize,
) -> Result<Vec<LibraryEntry>> {
    let order_by = match sort_field {
        "title" => "COALESCE(title, '')",
        "artist" => "COALESCE(artist, '')",
        "album" => "COALESCE(album, '')",
        _ => "path",
    };
    let direction = if ascending { "ASC" } else { "DESC" };
    let query = format!(
        "SELECT path, size, format, status, hash, artist, title, album, has_cover,
                bitrate_kbps, duration_seconds, warning FROM files
         WHERE (?1 IS NULL OR path LIKE '%' || ?1 || '%'
                OR COALESCE(artist, '') LIKE '%' || ?1 || '%'
                OR COALESCE(title, '') LIKE '%' || ?1 || '%'
                OR COALESCE(album, '') LIKE '%' || ?1 || '%')
           AND (?2 IS NULL OR ?2 = 'all'
                OR (?2 = 'cover' AND has_cover = 1)
                OR (?2 = 'no-cover' AND has_cover = 0)
                OR (?2 = 'warning' AND warning IS NOT NULL AND warning != '')
                OR (?2 = 'converted' AND status = 'converted'))
         ORDER BY {order_by} COLLATE NOCASE {direction}, path COLLATE NOCASE
         LIMIT ?3 OFFSET ?4"
    );
    let connection = open_library(database)?;
    let mut statement = connection.prepare(&query)?;
    let rows = statement.query_map(
        params![
            search,
            filter,
            limit.min(i64::MAX as usize) as i64,
            offset.min(i64::MAX as usize) as i64
        ],
        |row| {
            let size: i64 = row.get(1)?;
            Ok(LibraryEntry {
                path: PathBuf::from(row.get::<_, String>(0)?),
                size_bytes: size.max(0) as u64,
                format: row.get(2)?,
                status: row.get(3)?,
                hash: row.get(4)?,
                artist: row.get(5)?,
                title: row.get(6)?,
                album: row.get(7)?,
                has_cover: row.get(8)?,
                bitrate_kbps: row
                    .get::<_, Option<i64>>(9)?
                    .map(|value| value.max(0) as u32),
                duration_seconds: row.get(10)?,
                warning: row.get(11)?,
            })
        },
    )?;
    rows.collect::<std::result::Result<Vec<_>, _>>()
        .map_err(CoreError::Database)
}

pub fn library_stats(database: &Path) -> Result<LibraryStats> {
    let connection = open_library(database)?;
    let (total, total_bytes, pending, converted): (i64, i64, i64, i64) = connection.query_row(
        "SELECT COUNT(*), COALESCE(SUM(size), 0),
                COALESCE(SUM(status = 'pending'), 0),
                COALESCE(SUM(status = 'converted'), 0)
         FROM files",
        [],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
    )?;
    Ok(LibraryStats {
        total: total.max(0) as usize,
        total_bytes: total_bytes.max(0) as u64,
        pending: pending.max(0) as usize,
        converted: converted.max(0) as usize,
    })
}

pub fn mark_converted(database: &Path, source: &Path) -> Result<bool> {
    let connection = open_library(database)?;
    let path_key = canonical_or_absolute(source);
    let updated = connection.execute(
        "UPDATE files
         SET status = 'converted', converted_path = NULL, converted_size = NULL
         WHERE path = ?1",
        [&path_key],
    )?;
    Ok(updated != 0)
}

pub fn mark_conversion(database: &Path, source: &Path, converted: &Path) -> Result<bool> {
    let converted_metadata =
        std::fs::metadata(converted).map_err(|error| io_error(converted, error))?;
    let connection = open_library(database)?;
    let source_key = canonical_or_absolute(source);
    let converted_key = canonical_or_absolute(converted);
    let converted_size = converted_metadata.len().min(i64::MAX as u64) as i64;
    let updated = connection.execute(
        "UPDATE files
         SET status = 'converted', converted_path = ?2, converted_size = ?3
         WHERE path = ?1",
        params![source_key, converted_key, converted_size],
    )?;
    if updated != 0 {
        return Ok(true);
    }

    let source_metadata = std::fs::metadata(source).map_err(|error| io_error(source, error))?;
    let format = AudioFormat::from_path(source).ok_or_else(|| {
        CoreError::InvalidInput(format!(
            "No se puede registrar un formato de audio no compatible: {}",
            source.display()
        ))
    })?;
    let size = source_metadata.len().min(i64::MAX as u64) as i64;
    let modified_ns = source_metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|duration| duration.as_nanos().min(i64::MAX as u128) as i64)
        .unwrap_or_default();
    let indexed = index_file(source, size);
    connection.execute(
        "INSERT INTO files(
            path, size, mtime_ns, format, status, hash, artist, title, album, has_cover,
            bitrate_kbps, duration_seconds, warning, converted_path, converted_size
         ) VALUES (?1, ?2, ?3, ?4, 'converted', ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
        params![
            source_key,
            size,
            modified_ns,
            format.extension(),
            indexed.hash,
            indexed.artist,
            indexed.title,
            indexed.album,
            indexed.has_cover,
            indexed.bitrate_kbps,
            indexed.duration_seconds,
            indexed.warning,
            converted_key,
            converted_size
        ],
    )?;
    Ok(true)
}

pub fn library_conversion_savings(database: &Path) -> Result<LibrarySavings> {
    let connection = open_library(database)?;
    let (original_bytes, converted_bytes, tracks): (i64, i64, i64) = connection.query_row(
        "SELECT COALESCE(SUM(size), 0), COALESCE(SUM(converted_size), 0), COUNT(*)
         FROM files
         WHERE status = 'converted' AND converted_size IS NOT NULL",
        [],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
    )?;
    Ok(savings_from_totals(
        original_bytes.max(0) as u64,
        converted_bytes.max(0) as u64,
        tracks.max(0) as usize,
    ))
}

pub fn is_converted(database: &Path, source: &Path) -> Result<bool> {
    let connection = open_library(database)?;
    let path_key = canonical_or_absolute(source);
    let status: Option<String> = connection
        .query_row(
            "SELECT status FROM files WHERE path = ?1",
            [&path_key],
            |row| row.get(0),
        )
        .optional()?;
    Ok(status.as_deref() == Some("converted"))
}

pub fn converted_paths(database: &Path) -> Result<HashSet<PathBuf>> {
    let connection = open_library(database)?;
    let mut statement = connection.prepare("SELECT path FROM files WHERE status = 'converted'")?;
    let rows = statement.query_map([], |row| row.get::<_, String>(0))?;
    rows.map(|row| row.map(PathBuf::from).map_err(CoreError::Database))
        .collect()
}

fn open_library(database: &Path) -> Result<Connection> {
    let _open_guard = LIBRARY_OPEN_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(parent) = database
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        std::fs::create_dir_all(parent).map_err(|error| io_error(parent, error))?;
    }
    let connection = Connection::open(database).map_err(CoreError::Database)?;
    connection
        .busy_timeout(Duration::from_secs(5))
        .map_err(CoreError::Database)?;
    connection.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA synchronous = NORMAL;
         CREATE TABLE IF NOT EXISTS files (
             path TEXT PRIMARY KEY NOT NULL,
             size INTEGER NOT NULL,
             mtime_ns INTEGER NOT NULL,
             format TEXT NOT NULL,
             status TEXT NOT NULL DEFAULT 'pending',
             hash TEXT,
             artist TEXT NOT NULL DEFAULT '',
             title TEXT NOT NULL DEFAULT '',
             album TEXT NOT NULL DEFAULT '',
             has_cover INTEGER NOT NULL DEFAULT 0,
             bitrate_kbps INTEGER,
             duration_seconds REAL,
             warning TEXT,
             converted_path TEXT,
             converted_size INTEGER
         );
         CREATE INDEX IF NOT EXISTS idx_files_status ON files(status);",
    )?;
    let columns = {
        let mut statement = connection.prepare("PRAGMA table_info(files)")?;
        statement
            .query_map([], |row| row.get::<_, String>(1))?
            .collect::<std::result::Result<Vec<_>, _>>()?
    };
    for (name, definition) in [
        ("hash", "TEXT"),
        ("artist", "TEXT NOT NULL DEFAULT ''"),
        ("title", "TEXT NOT NULL DEFAULT ''"),
        ("album", "TEXT NOT NULL DEFAULT ''"),
        ("has_cover", "INTEGER NOT NULL DEFAULT 0"),
        ("bitrate_kbps", "INTEGER"),
        ("duration_seconds", "REAL"),
        ("warning", "TEXT"),
        ("converted_path", "TEXT"),
        ("converted_size", "INTEGER"),
    ] {
        if !columns.iter().any(|column| column == name) {
            connection.execute_batch(&format!(
                "ALTER TABLE files ADD COLUMN {name} {definition};"
            ))?;
        }
    }
    Ok(connection)
}

struct IndexedFile {
    hash: Option<String>,
    artist: String,
    title: String,
    album: String,
    has_cover: bool,
    bitrate_kbps: Option<u32>,
    duration_seconds: Option<f64>,
    warning: Option<String>,
}

fn index_file(path: &Path, size: i64) -> IndexedFile {
    index_file_with_progress(path, size, &NoProgress).expect("NoProgress never cancels")
}

fn index_file_with_progress(
    path: &Path,
    size: i64,
    progress: &dyn ProgressSink,
) -> Result<IndexedFile> {
    let mut warnings = Vec::new();
    let hash = match hash_file_with_progress(path, progress) {
        Ok(hash) => Some(hash),
        Err(CoreError::Cancelled) => return Err(CoreError::Cancelled),
        Err(error) => {
            warnings.push(error.to_string());
            None
        }
    };
    let snapshot = match read_tag_snapshot(path) {
        Ok(snapshot) => snapshot,
        Err(error) => {
            warnings.push(error.to_string());
            TagSnapshot {
                tags: Default::default(),
                has_cover: false,
            }
        }
    };
    let probe = match probe_audio_info(path) {
        Ok(probe) => probe,
        Err(error) => {
            warnings.push(error.to_string());
            AudioProbe {
                duration_seconds: None,
                sample_rate: None,
                channels: None,
            }
        }
    };
    let bitrate_kbps = probe.duration_seconds.and_then(|duration| {
        (duration > 0.0).then(|| (size as f64 * 8.0 / duration / 1000.0).round() as u32)
    });
    Ok(IndexedFile {
        hash,
        artist: first_value(&snapshot.tags, "artist").to_owned(),
        title: first_value(&snapshot.tags, "title").to_owned(),
        album: first_value(&snapshot.tags, "album").to_owned(),
        has_cover: snapshot.has_cover,
        bitrate_kbps,
        duration_seconds: probe.duration_seconds,
        warning: (!warnings.is_empty()).then(|| warnings.join(" | ")),
    })
}

fn canonical_or_absolute(path: &Path) -> String {
    crate::paths::to_display(&crate::paths::canonical_or_original(path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metatags::{TagUpdates, write_tags};
    use std::io::Write;

    fn make_wav(path: &Path) {
        let sample_rate = 48_000_u32;
        let sample_count = sample_rate / 2;
        let data_size = sample_count * 2;
        let mut file = std::fs::File::create(path).unwrap();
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
        for _ in 0..sample_count {
            file.write_all(&0_i16.to_le_bytes()).unwrap();
        }
    }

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
    fn scan_removes_files_that_were_deleted_from_the_folder() {
        let temp = tempfile::tempdir().unwrap();
        let music = temp.path().join("music");
        std::fs::create_dir_all(&music).unwrap();
        let track = music.join("track.mp3");
        let database = temp.path().join("library.sqlite3");
        std::fs::write(&track, b"fixture").unwrap();

        scan_library(&music, &database).unwrap();
        assert_eq!(library_stats(&database).unwrap().total, 1);
        std::fs::remove_file(track).unwrap();
        scan_library(&music, &database).unwrap();

        assert_eq!(library_stats(&database).unwrap().total, 0);
        assert!(list_library(&database, None, 10).unwrap().is_empty());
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

    #[test]
    fn lists_library_and_reports_stats_with_optional_search() {
        let temp = tempfile::tempdir().unwrap();
        let music = temp.path().join("music");
        std::fs::create_dir_all(&music).unwrap();
        std::fs::write(music.join("track.mp3"), b"fixture").unwrap();
        std::fs::write(music.join("other.flac"), b"another").unwrap();
        let database = temp.path().join("library.sqlite3");
        scan_library(&music, &database).unwrap();

        let entries = list_library(&database, Some("track"), 10).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].format, "mp3");
        assert!(entries[0].hash.is_some());
        assert!(!entries[0].warning.as_deref().unwrap_or_default().is_empty());
        let stats = library_stats(&database).unwrap();
        assert_eq!((stats.total, stats.pending, stats.converted), (2, 2, 0));
        assert_eq!(stats.total_bytes, 14);
        assert!(mark_converted(&database, &music.join("track.mp3")).unwrap());
        assert!(is_converted(&database, &music.join("track.mp3")).unwrap());
        assert_eq!(library_stats(&database).unwrap().converted, 1);
        let converted =
            list_library_filtered_page(&database, None, Some("converted"), "path", true, 10, 0)
                .unwrap();
        assert_eq!(converted.len(), 1);
        assert_eq!(
            crate::paths::canonicalize(&converted[0].path).unwrap(),
            crate::paths::canonicalize(&music.join("track.mp3")).unwrap()
        );
    }

    #[test]
    fn exports_library_rows_with_a_conversion_savings_summary() {
        let temp = tempfile::tempdir().unwrap();
        let music = temp.path().join("music");
        std::fs::create_dir_all(&music).unwrap();
        let track = music.join("track.mp3");
        let database = temp.path().join("library.sqlite3");
        std::fs::write(&track, b"small fixture").unwrap();
        scan_library(&music, &database).unwrap();
        let output = temp.path().join("library.json");
        export_library_report(&database, &output, ReportFormat::Json, false).unwrap();
        let rows: Vec<serde_json::Value> =
            serde_json::from_slice(&std::fs::read(output).unwrap()).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0]["record_type"], "summary");
        assert_eq!(rows[0]["track_count"], 1);
        assert_eq!(rows[1]["record_type"], "track");
        assert_eq!(
            rows[1]["path"].as_str().unwrap().to_lowercase(),
            crate::paths::to_display(&crate::paths::canonicalize(&track).unwrap()).to_lowercase()
        );
    }

    #[test]
    fn tracks_converted_file_sizes_for_library_savings() {
        let temp = tempfile::tempdir().unwrap();
        let music = temp.path().join("music");
        std::fs::create_dir_all(&music).unwrap();
        let source = music.join("track.mp3");
        let converted = temp.path().join("output/track.opus");
        let database = temp.path().join("library.sqlite3");
        std::fs::write(&source, [0; 100]).unwrap();
        std::fs::create_dir_all(converted.parent().unwrap()).unwrap();
        std::fs::write(&converted, [0; 40]).unwrap();
        scan_library(&music, &database).unwrap();

        assert!(mark_conversion(&database, &source, &converted).unwrap());
        let savings = library_conversion_savings(&database).unwrap();
        assert_eq!(
            (
                savings.original_bytes,
                savings.converted_bytes,
                savings.saved_bytes,
                savings.tracks
            ),
            (100, 40, 60, 1)
        );
        assert_eq!(savings.reduction_percent, Some(60.0));

        std::fs::write(&source, [0; 110]).unwrap();
        scan_library(&music, &database).unwrap();
        assert_eq!(
            library_conversion_savings(&database).unwrap().tracks,
            0,
            "a changed source must no longer contribute stale conversion savings"
        );
    }

    #[test]
    fn conversion_registers_a_source_missing_from_the_library() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("unindexed.mp3");
        let converted = temp.path().join("unindexed.opus");
        let database = temp.path().join("library.sqlite3");
        std::fs::write(&source, [0; 80]).unwrap();
        std::fs::write(&converted, [0; 20]).unwrap();

        assert!(mark_conversion(&database, &source, &converted).unwrap());
        let savings = library_conversion_savings(&database).unwrap();
        assert_eq!(
            (
                savings.original_bytes,
                savings.converted_bytes,
                savings.tracks
            ),
            (80, 20, 1)
        );
    }

    #[test]
    fn migrates_existing_library_schema_with_metadata_columns() {
        let temp = tempfile::tempdir().unwrap();
        let database = temp.path().join("legacy.sqlite3");
        let connection = Connection::open(&database).unwrap();
        connection
            .execute_batch(
                "CREATE TABLE files (
                    path TEXT PRIMARY KEY NOT NULL,
                    size INTEGER NOT NULL,
                    mtime_ns INTEGER NOT NULL,
                    format TEXT NOT NULL,
                    status TEXT NOT NULL DEFAULT 'pending'
                );",
            )
            .unwrap();
        drop(connection);
        open_library(&database).unwrap();
        let entries = list_library(&database, None, 10).unwrap();
        assert!(entries.is_empty());
    }

    #[test]
    fn concurrent_first_connections_initialize_library_database_once() {
        let temp = tempfile::tempdir().unwrap();
        let database = temp.path().join("nested/library.sqlite3");
        let workers = (0..12)
            .map(|_| {
                let database = database.clone();
                std::thread::spawn(move || {
                    let connection = open_library(&database).unwrap();
                    connection
                        .query_row("SELECT COUNT(*) FROM files", [], |row| row.get::<_, i64>(0))
                        .unwrap()
                })
            })
            .collect::<Vec<_>>();
        for worker in workers {
            assert_eq!(worker.join().unwrap(), 0);
        }
    }

    #[test]
    fn caches_tags_hash_and_audio_probe_for_changed_files() {
        let temp = tempfile::tempdir().unwrap();
        let music = temp.path().join("music");
        std::fs::create_dir_all(&music).unwrap();
        let track = music.join("track.wav");
        make_wav(&track);
        write_tags(
            &track,
            &TagUpdates::from([
                ("artist".to_owned(), Some("Artista".to_owned())),
                ("title".to_owned(), Some("Tema".to_owned())),
                ("album".to_owned(), Some("Álbum".to_owned())),
            ]),
            false,
        )
        .unwrap();
        let database = temp.path().join("library.sqlite3");
        let scan = scan_library(&music, &database).unwrap();
        assert_eq!(scan.warnings, 0);
        let entry = list_library(&database, None, 10).unwrap().remove(0);
        assert_eq!(
            (
                entry.artist.as_str(),
                entry.title.as_str(),
                entry.album.as_str()
            ),
            ("Artista", "Tema", "Álbum")
        );
        assert!(entry.hash.is_some());
        assert!(entry.duration_seconds.is_some());
        assert!(entry.bitrate_kbps.is_some());
        assert_eq!(entry.warning, None);
    }
}
