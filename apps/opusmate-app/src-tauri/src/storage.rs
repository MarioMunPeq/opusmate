//! Resolución de rutas de datos: instalación normal frente a modo portátil.
//!
//! El modo portátil se activa si junto al ejecutable existe `portable.flag` o
//! una carpeta `data`. En ese caso configuración, base de datos, caché, copias
//! de seguridad y estado de la ventana viven en `./data`; si no, en AppData.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tauri::Manager;

use opusmate_core::message::Message;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppPaths {
    pub portable: bool,
    pub data_dir: String,
    pub database: String,
    pub config: String,
    pub cache_dir: String,
    pub backups_dir: String,
    pub window_state: String,
    pub operation_history: String,
    pub conversion_queue: String,
}

fn executable_directory() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(Path::to_path_buf))
}

/// `true` si el ejecutable lleva `portable.flag` al lado o ya tiene `data`.
pub fn is_portable(directory: &Path) -> bool {
    directory.join("portable.flag").is_file() || directory.join("data").is_dir()
}

pub fn resolve(app: &tauri::AppHandle) -> Result<AppPaths, Message> {
    let exe_dir = executable_directory();
    let portable = exe_dir.as_deref().map(is_portable).unwrap_or(false);

    let data_dir = if portable {
        exe_dir
            .as_ref()
            .map(|directory| directory.join("data"))
            .ok_or_else(|| {
                Message::new("error.executableFolder")
                    .es("No se pudo localizar la carpeta del ejecutable.")
            })?
    } else {
        app.path().app_data_dir().map_err(|error| {
            Message::new("error.appDataFolder")
                .with("detail", &error)
                .es(format!("No se pudo ubicar la carpeta de datos: {error}"))
        })?
    };

    let cache_dir = data_dir.join("cache");
    let backups_dir = data_dir.join("backups");
    for directory in [&data_dir, &cache_dir, &backups_dir] {
        std::fs::create_dir_all(directory).map_err(|error| {
            Message::new("error.createDataFolder")
                .with("path", directory.display())
                .with("detail", &error)
                .es(format!(
                    "No se pudo crear la carpeta de datos {}: {error}",
                    directory.display()
                ))
        })?;
    }

    Ok(AppPaths {
        portable,
        database: data_dir
            .join("opusmate-library.sqlite3")
            .to_string_lossy()
            .into_owned(),
        config: data_dir.join("config.toml").to_string_lossy().into_owned(),
        cache_dir: cache_dir.to_string_lossy().into_owned(),
        backups_dir: backups_dir.to_string_lossy().into_owned(),
        window_state: data_dir.join("window.json").to_string_lossy().into_owned(),
        operation_history: data_dir
            .join("operation-history.json")
            .to_string_lossy()
            .into_owned(),
        conversion_queue: data_dir
            .join("pending-conversion.json")
            .to_string_lossy()
            .into_owned(),
        data_dir: data_dir.to_string_lossy().into_owned(),
    })
}

pub fn save_json<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("No se pudo crear {}: {error}", parent.display()))?;
    }
    let bytes = serde_json::to_vec(value)
        .map_err(|error| format!("No se pudo serializar {}: {error}", path.display()))?;
    let temporary = path.with_extension("json.tmp");
    std::fs::write(&temporary, bytes)
        .map_err(|error| format!("No se pudo guardar {}: {error}", temporary.display()))?;
    std::fs::rename(&temporary, path)
        .map_err(|error| format!("No se pudo actualizar {}: {error}", path.display()))
}

pub fn load_json<T: for<'de> Deserialize<'de>>(path: &Path) -> Option<T> {
    let bytes = std::fs::read(path).ok()?;
    serde_json::from_slice(&bytes).ok()
}

pub fn load_operation_history<T: for<'de> Deserialize<'de>>(path: &Path) -> Option<Vec<T>> {
    let contents = std::fs::read(path).ok()?;
    serde_json::from_slice(&contents).ok()
}

pub fn save_operation_history<T: Serialize>(path: &Path, entries: &[T]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("No se pudo crear {}: {error}", parent.display()))?;
    }
    let contents = serde_json::to_vec(entries)
        .map_err(|error| format!("No se pudo serializar el historial: {error}"))?;
    std::fs::write(path, contents).map_err(|error| {
        format!(
            "No se pudo guardar el historial {}: {error}",
            path.display()
        )
    })
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct WindowState {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    #[serde(default)]
    pub maximized: bool,
}

pub fn load_window_state(path: &Path) -> Option<WindowState> {
    let contents = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&contents).ok()
}

pub fn save_window_state(path: &Path, state: &WindowState) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("No se pudo crear {}: {error}", parent.display()))?;
    }
    let contents = serde_json::to_string_pretty(state)
        .map_err(|error| format!("No se pudo serializar la ventana: {error}"))?;
    std::fs::write(path, contents)
        .map_err(|error| format!("No se pudo guardar la ventana: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::{ToolUndo, UndoHistoryRecord};

    fn temporary_directory() -> PathBuf {
        static NEXT_TEMP_DIRECTORY: std::sync::atomic::AtomicU64 =
            std::sync::atomic::AtomicU64::new(0);
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let sequence = NEXT_TEMP_DIRECTORY.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("opusmate-storage-{unique}-{sequence}"));
        std::fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn detects_portable_flag_or_data_folder() {
        let directory = temporary_directory();
        assert!(!is_portable(&directory));
        std::fs::write(directory.join("portable.flag"), b"").unwrap();
        assert!(is_portable(&directory));
        std::fs::remove_file(directory.join("portable.flag")).unwrap();
        std::fs::create_dir(directory.join("data")).unwrap();
        assert!(is_portable(&directory));
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn saves_and_loads_window_state() {
        let directory = temporary_directory();
        let path = directory.join("data/window.json");
        let state = WindowState {
            x: 40,
            y: 60,
            width: 1280,
            height: 800,
            maximized: true,
        };
        save_window_state(&path, &state).unwrap();
        let loaded = load_window_state(&path).unwrap();
        assert_eq!(loaded.width, 1280);
        assert_eq!(loaded.height, 800);
        assert!(loaded.maximized);
        assert_eq!(loaded.x, 40);
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn persists_and_loads_operation_history() {
        let directory = temporary_directory();
        let path = directory.join("data/operation-history.json");
        let history = vec![UndoHistoryRecord {
            id: 8,
            operation: "report".to_owned(),
            created_unix_ms: 1234,
            undo: ToolUndo::from_created(vec![PathBuf::from("C:/music/converted.opus")]),
        }];
        save_operation_history(&path, &history).unwrap();
        let loaded = load_operation_history::<UndoHistoryRecord>(&path).unwrap();
        assert_eq!(loaded, history);
        std::fs::remove_dir_all(directory).unwrap();
    }
}
