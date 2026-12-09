use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use opusmate_core::bitrate::BitrateChoice;
use opusmate_core::convert::{ConversionOptions, ConversionResult, convert_file_with_cancel};
use opusmate_core::formats::OutputFormat;
use opusmate_core::library::{
    LibraryEntry, LibraryScanSummary, LibraryStats, library_stats, list_library, scan_library,
};
use tauri::{Emitter, State};

#[derive(Default)]
struct AppState {
    operations: Mutex<std::collections::HashMap<String, Arc<AtomicBool>>>,
}

#[tauri::command]
async fn scan_music_library(
    folder: String,
    database: String,
) -> Result<LibraryScanSummary, String> {
    tauri::async_runtime::spawn_blocking(move || {
        scan_library(&PathBuf::from(folder), &PathBuf::from(database))
            .map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| format!("Falló la tarea de escaneo: {error}"))?
}

#[tauri::command]
async fn get_library_stats(database: String) -> Result<LibraryStats, String> {
    tauri::async_runtime::spawn_blocking(move || {
        library_stats(&PathBuf::from(database)).map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| format!("Falló la consulta de biblioteca: {error}"))?
}

#[tauri::command]
async fn list_library_tracks(
    database: String,
    search: Option<String>,
    limit: usize,
) -> Result<Vec<LibraryEntry>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        list_library(&PathBuf::from(database), search.as_deref(), limit)
            .map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| format!("Falló la lista de biblioteca: {error}"))?
}

#[tauri::command]
async fn convert_track(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    job_id: String,
    source: String,
    destination: String,
    format: String,
    bitrate_kbps: u16,
) -> Result<ConversionResult, String> {
    let token = Arc::new(AtomicBool::new(false));
    {
        let mut operations = state
            .operations
            .lock()
            .map_err(|_| "No se pudo acceder al estado de operaciones.".to_owned())?;
        if operations.contains_key(&job_id) {
            return Err("Ya hay una operación con ese identificador.".to_owned());
        }
        operations.insert(job_id.clone(), Arc::clone(&token));
    }

    let output_format = match format.as_str() {
        "opus" => OutputFormat::Opus,
        "mp3" => OutputFormat::Mp3,
        "aac" => OutputFormat::Aac,
        "flac" => OutputFormat::Flac,
        _ => {
            state
                .operations
                .lock()
                .map_err(|_| "No se pudo limpiar el estado de operaciones.".to_owned())?
                .remove(&job_id);
            return Err(format!("Formato de salida no válido: {format}."));
        }
    };

    let app_for_task = app.clone();
    let event_job_id = job_id.clone();
    let task_result = tauri::async_runtime::spawn_blocking(move || {
        let _ = app_for_task.emit(
            "operation-progress",
            serde_json::json!({"jobId": event_job_id, "stage": "started"}),
        );
        convert_file_with_cancel(
            &ConversionOptions {
                source: PathBuf::from(source),
                destination: PathBuf::from(destination),
                format: output_format,
                quality: BitrateChoice::Preset(bitrate_kbps),
                source_kbps: None,
                source_is_lossless: false,
                copy_covers: true,
                clean_tags: true,
                normalize: output_format == OutputFormat::Opus,
                target_lufs: -18.0,
                ffmpeg: PathBuf::from("ffmpeg"),
                dry_run: false,
            },
            Some(&token),
        )
    })
    .await;

    state
        .operations
        .lock()
        .map_err(|_| "No se pudo limpiar el estado de operaciones.".to_owned())?
        .remove(&job_id);
    let result = task_result.map_err(|error| format!("Falló la tarea de conversión: {error}"))?;
    if let Ok(result) = &result {
        let _ = app.emit(
            "operation-progress",
            serde_json::json!({"jobId": job_id, "stage": "finished", "status": result.status}),
        );
    }
    result.map_err(|error| error.to_string())
}

#[tauri::command]
fn cancel_operation(state: State<'_, AppState>, job_id: String) -> Result<(), String> {
    let operations = state
        .operations
        .lock()
        .map_err(|_| "No se pudo acceder al estado de operaciones.".to_owned())?;
    let token = operations
        .get(&job_id)
        .ok_or_else(|| "No existe una operación activa con ese identificador.".to_owned())?;
    token.store(true, Ordering::Relaxed);
    Ok(())
}

fn main() {
    tauri::Builder::default()
        .manage(AppState::default())
        .invoke_handler(tauri::generate_handler![
            scan_music_library,
            get_library_stats,
            list_library_tracks,
            convert_track,
            cancel_operation
        ])
        .run(tauri::generate_context!())
        .expect("No se pudo iniciar OpusMate");
}
