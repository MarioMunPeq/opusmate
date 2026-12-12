//! Registro de diagnóstico en `./data/logs/opusmate.log`.
//!
//! El modo portátil escribe junto al ejecutable. En una instalación normal se
//! usa `%LOCALAPPDATA%\OpusMate\logs` para no requerir permisos de escritura en
//! la carpeta de instalación.

use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};

use tracing_subscriber::fmt::MakeWriter;

#[derive(Clone)]
struct SharedFile(Arc<Mutex<File>>);

struct SharedFileGuard<'a>(MutexGuard<'a, File>);

impl Write for SharedFileGuard<'_> {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        self.0.write(buffer)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}

impl<'a> MakeWriter<'a> for SharedFile {
    type Writer = SharedFileGuard<'a>;

    fn make_writer(&'a self) -> Self::Writer {
        SharedFileGuard(self.0.lock().unwrap_or_else(|error| error.into_inner()))
    }
}

/// Devuelve la carpeta de registros usada por esta instalación.
pub fn logs_directory() -> Option<PathBuf> {
    let executable = std::env::current_exe().ok()?;
    let directory = executable.parent()?.to_path_buf();
    if crate::storage::is_portable(&directory) {
        return Some(directory.join("data").join("logs"));
    }
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or(directory);
    Some(base.join("OpusMate").join("logs"))
}

/// Inicializa `tracing` escribiendo en `opusmate.log`. Es idempotente: si el
/// suscriptor ya estaba instalado (tests, reejecución) no falla.
pub fn init() -> Option<PathBuf> {
    let directory = logs_directory()?;
    std::fs::create_dir_all(&directory).ok()?;
    let path = directory.join("opusmate.log");
    let file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .ok()?;
    let writer = SharedFile(Arc::new(Mutex::new(file)));
    let _ = tracing_subscriber::fmt()
        .with_writer(writer)
        .with_ansi(false)
        .with_target(true)
        .with_thread_ids(true)
        .try_init();
    Some(path)
}
