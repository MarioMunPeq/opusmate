//! Regresión de cancelación cooperativa.
//!
//! Estas pruebas garantizan que las operaciones largas comprueban el token de
//! cancelación con frecuencia suficiente para terminar en menos de un segundo,
//! incluso cuando el usuario cancela antes de que llegue el primer progreso.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use opusmate_core::CoreError;
use opusmate_core::duplicates::{
    DuplicateMode, find_duplicates_with_progress, hash_file_with_progress,
};
use opusmate_core::library::scan_library_with_progress;
use opusmate_core::progress::ProgressSink;

/// Sink que pide cancelar tras un número de actualizaciones (0 = inmediato).
struct CancelAfter {
    updates: AtomicUsize,
    cancel_after: usize,
}

impl CancelAfter {
    fn new(cancel_after: usize) -> Self {
        Self {
            updates: AtomicUsize::new(0),
            cancel_after,
        }
    }
}

impl ProgressSink for CancelAfter {
    fn update(&self, _done: usize, _total: usize, _current: &Path) {
        self.updates.fetch_add(1, Ordering::Relaxed);
    }

    fn is_cancelled(&self) -> bool {
        self.updates.load(Ordering::Relaxed) >= self.cancel_after
    }
}

/// Sink que pide cancelar tras un número de comprobaciones del token. Permite
/// probar bucles que leen un archivo sin emitir progreso por cada bloque.
struct CancelAfterChecks {
    checks: AtomicUsize,
    limit: usize,
}

impl CancelAfterChecks {
    fn new(limit: usize) -> Self {
        Self {
            checks: AtomicUsize::new(0),
            limit,
        }
    }
}

impl ProgressSink for CancelAfterChecks {
    fn update(&self, _done: usize, _total: usize, _current: &Path) {}

    fn is_cancelled(&self) -> bool {
        self.checks.fetch_add(1, Ordering::Relaxed) >= self.limit
    }
}

fn write_files(directory: &Path, count: usize) -> Vec<PathBuf> {
    std::fs::create_dir_all(directory).unwrap();
    (0..count)
        .map(|index| {
            let path = directory.join(format!("track-{index}.mp3"));
            std::fs::write(&path, vec![index as u8; 4096]).unwrap();
            path
        })
        .collect()
}

/// El escaneo debe abandonar en la fase de recorrido/lectura sin mantener la
/// base de datos bloqueada.
#[test]
fn scan_library_aborts_quickly_when_cancelled() {
    let temp = tempfile::tempdir().unwrap();
    write_files(&temp.path().join("music"), 64);
    let database = temp.path().join("library.db");
    let progress = CancelAfter::new(1);

    let started = Instant::now();
    let result = scan_library_with_progress(&temp.path().join("music"), &database, &progress);
    let elapsed = started.elapsed();

    assert!(matches!(result, Err(CoreError::Cancelled)), "{result:?}");
    assert!(
        elapsed < Duration::from_secs(1),
        "la cancelación tardó {elapsed:?}"
    );
}

/// La cancelación inmediata también debe funcionar antes de tocar archivos.
#[test]
fn duplicates_abort_before_first_file_when_cancelled() {
    let temp = tempfile::tempdir().unwrap();
    let files = write_files(&temp.path().join("music"), 8);
    let progress = CancelAfter::new(0);

    let started = Instant::now();
    let result = find_duplicates_with_progress(&files, DuplicateMode::Name, 2.0, None, &progress);
    let elapsed = started.elapsed();

    assert!(matches!(result, Err(CoreError::Cancelled)), "{result:?}");
    assert!(
        elapsed < Duration::from_secs(1),
        "la cancelación tardó {elapsed:?}"
    );
}

/// El hash comprueba el token dentro del bucle de lectura, así que un archivo
/// grande no bloquea la cancelación.
#[test]
fn hashing_stops_mid_file_when_cancelled() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("big.mp3");
    std::fs::write(&path, vec![7_u8; 4 * 1024 * 1024]).unwrap();
    let progress = CancelAfterChecks::new(1);

    let started = Instant::now();
    let result = hash_file_with_progress(&path, &progress);
    let elapsed = started.elapsed();

    assert!(matches!(result, Err(CoreError::Cancelled)), "{result:?}");
    assert!(
        elapsed < Duration::from_secs(1),
        "la cancelación tardó {elapsed:?}"
    );
}
