use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use opusmate_core::bitrate::BitrateChoice;
use opusmate_core::config::{Config, load_config, save_config};
use opusmate_core::convert::{ConversionOptions, ConversionResult, convert_file_with_cancel};
use opusmate_core::formats::{AudioFormat, OutputFormat};
use opusmate_core::library::{
    LibraryEntry, LibraryScanSummary, LibraryStats, library_stats, list_library_filtered_page,
    scan_library,
};
use opusmate_core::selection::{PathValidation, SelectionSummary, inspect_paths, validate_path};
use serde::Deserialize;
use serde_json::Value;
use tauri::{Emitter, Manager, State};

mod tools;

#[derive(Default)]
struct AppState {
    operations: Mutex<std::collections::HashMap<String, Arc<AtomicBool>>>,
    undo: Mutex<Option<tools::ToolUndo>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct QueueConversionOptions {
    sources: Vec<String>,
    output_directory: String,
    same_folder: bool,
    format: String,
    quality: String,
    target_lufs: f32,
    ffmpeg: Option<String>,
    normalize: bool,
    clean_tags: bool,
    copy_covers: bool,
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
    offset: Option<usize>,
    filter: Option<String>,
    sort_field: Option<String>,
    ascending: Option<bool>,
) -> Result<Vec<LibraryEntry>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        list_library_filtered_page(
            &PathBuf::from(database),
            search.as_deref(),
            filter.as_deref(),
            sort_field.as_deref().unwrap_or("path"),
            ascending.unwrap_or(true),
            limit,
            offset.unwrap_or_default(),
        )
        .map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| format!("Falló la lista de biblioteca: {error}"))?
}

#[tauri::command]
async fn analyze_tool(
    app: tauri::AppHandle,
    operation: String,
    paths: Vec<String>,
    mut options: Value,
) -> Result<tools::ToolAnalysis, String> {
    apply_ffmpeg_default(&app, &mut options)?;
    tauri::async_runtime::spawn_blocking(move || {
        let paths = paths.into_iter().map(PathBuf::from).collect::<Vec<_>>();
        tools::analyze(&operation, &paths, &options).map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| format!("Falló el análisis: {error}"))?
}

#[tauri::command]
async fn apply_tool(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    operation: String,
    changes: Vec<tools::ToolChange>,
    mut options: Value,
) -> Result<Value, String> {
    apply_ffmpeg_default(&app, &mut options)?;
    let task =
        tauri::async_runtime::spawn_blocking(move || tools::apply(&operation, &changes, &options))
            .await
            .map_err(|error| format!("Falló la tarea de aplicación: {error}"))?;

    match task {
        Ok((result, undo)) => {
            *state
                .undo
                .lock()
                .map_err(|_| "No se pudo guardar la acción de deshacer.".to_owned())? = Some(undo);
            Ok(result)
        }
        Err(failure) => {
            if !failure.undo.is_empty() {
                *state
                    .undo
                    .lock()
                    .map_err(|_| "No se pudo guardar la acción de deshacer.".to_owned())? =
                    Some(failure.undo);
            }
            Err(failure.message)
        }
    }
}

#[tauri::command]
async fn undo_last_operation(state: State<'_, AppState>) -> Result<(), String> {
    let undo = state
        .undo
        .lock()
        .map_err(|_| "No se pudo acceder al historial.".to_owned())?
        .take()
        .ok_or_else(|| "No hay ninguna operación que deshacer.".to_owned())?;
    let task = tauri::async_runtime::spawn_blocking(move || {
        let result = tools::undo(&undo).map_err(|error| error.to_string());
        (undo, result)
    })
    .await
    .map_err(|error| format!("Falló la tarea para deshacer: {error}"))?;
    let (undo, result) = task;
    if let Err(error) = result {
        *state
            .undo
            .lock()
            .map_err(|_| "No se pudo restaurar el historial.".to_owned())? = Some(undo);
        return Err(error);
    }
    Ok(())
}

#[tauri::command]
fn load_app_settings(app: tauri::AppHandle) -> Result<Config, String> {
    let path = app
        .path()
        .app_config_dir()
        .map_err(|error| format!("No se pudo ubicar la configuración: {error}"))?
        .join("config.toml");
    load_config(&path).map_err(|error| error.to_string())
}

fn default_ffmpeg_path(
    app: &tauri::AppHandle,
    configured: Option<&str>,
) -> Result<PathBuf, String> {
    if let Some(path) = configured.filter(|path| !path.trim().is_empty()) {
        return Ok(PathBuf::from(path));
    }

    let bundled = app
        .path()
        .resource_dir()
        .map_err(|error| format!("No se pudo localizar FFmpeg incluido: {error}"))?
        .join("ffmpeg.exe");
    if bundled.is_file() {
        return Ok(bundled);
    }

    Ok(PathBuf::from("ffmpeg"))
}

fn apply_ffmpeg_default(app: &tauri::AppHandle, options: &mut Value) -> Result<(), String> {
    if !options.is_object() {
        *options = Value::Object(Default::default());
    }
    let configured = options
        .get("ffmpeg")
        .and_then(Value::as_str)
        .filter(|path| !path.trim().is_empty());
    let path = default_ffmpeg_path(app, configured)?;
    let object = options
        .as_object_mut()
        .ok_or_else(|| "No se pudieron preparar las opciones de FFmpeg.".to_owned())?;
    object.insert(
        "ffmpeg".to_owned(),
        Value::String(path.to_string_lossy().into_owned()),
    );
    Ok(())
}

#[tauri::command]
fn save_app_settings(app: tauri::AppHandle, config: Config) -> Result<(), String> {
    let path = app
        .path()
        .app_config_dir()
        .map_err(|error| format!("No se pudo ubicar la configuración: {error}"))?
        .join("config.toml");
    save_config(&config, &path)
        .map(|_| ())
        .map_err(|error| error.to_string())
}

#[tauri::command]
async fn inspect_selection(
    app: tauri::AppHandle,
    paths: Vec<String>,
) -> Result<SelectionSummary, String> {
    let summary = tauri::async_runtime::spawn_blocking(move || {
        let paths = paths.into_iter().map(PathBuf::from).collect::<Vec<_>>();
        inspect_paths(&paths).map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| format!("Falló el análisis de selección: {error}"))??;
    for path in &summary.paths {
        app.asset_protocol_scope()
            .allow_file(path)
            .map_err(|error| format!("No se pudo habilitar la vista previa de audio: {error}"))?;
    }
    Ok(summary)
}

#[tauri::command]
fn validate_manual_path(path: String) -> Result<PathValidation, String> {
    validate_path(&PathBuf::from(path)).map_err(|error| error.to_string())
}

#[tauri::command]
fn show_in_explorer(path: String) -> Result<(), String> {
    let path = PathBuf::from(path);
    if !path.exists() {
        return Err(format!("No existe la ruta: {}", path.display()));
    }

    #[cfg(target_os = "windows")]
    let result = if path.is_dir() {
        std::process::Command::new("explorer.exe")
            .arg(&path)
            .spawn()
    } else {
        std::process::Command::new("explorer.exe")
            .arg(format!("/select,{}", path.display()))
            .spawn()
    };

    #[cfg(target_os = "macos")]
    let result = std::process::Command::new("open")
        .arg(if path.is_dir() {
            path.as_path()
        } else {
            path.parent().unwrap_or(&path)
        })
        .spawn();

    #[cfg(all(unix, not(target_os = "macos")))]
    let result = std::process::Command::new("xdg-open")
        .arg(if path.is_dir() {
            path.as_path()
        } else {
            path.parent().unwrap_or(&path)
        })
        .spawn();

    result
        .map(|_| ())
        .map_err(|error| format!("No se pudo abrir la ubicación en el explorador: {error}"))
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

    let ffmpeg = default_ffmpeg_path(&app, None)?;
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
                ffmpeg: ffmpeg.clone(),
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
async fn convert_queue(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    job_id: String,
    options: QueueConversionOptions,
) -> Result<serde_json::Value, String> {
    let QueueConversionOptions {
        sources,
        output_directory,
        same_folder,
        format,
        quality,
        target_lufs,
        ffmpeg,
        normalize,
        clean_tags,
        copy_covers,
    } = options;
    if sources.is_empty() {
        return Err("Añade al menos un archivo para convertir.".to_owned());
    }
    let output_format = match format.as_str() {
        "opus" => OutputFormat::Opus,
        "mp3" => OutputFormat::Mp3,
        "aac" => OutputFormat::Aac,
        "flac" => OutputFormat::Flac,
        _ => return Err(format!("Formato de salida no válido: {format}.")),
    };
    let bitrate_choice = if quality == "auto" {
        BitrateChoice::Auto
    } else {
        BitrateChoice::Custom(
            quality
                .parse::<u16>()
                .map_err(|error| format!("Bitrate no válido: {error}"))?,
        )
    };
    opusmate_core::bitrate::resolve_bitrate(bitrate_choice).map_err(|error| error.to_string())?;
    if !same_folder && output_directory.trim().is_empty() {
        return Err("Elige una carpeta de salida o activa la subcarpeta /opus.".to_owned());
    }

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

    let app_for_task = app.clone();
    let event_job_id = job_id.clone();
    let ffmpeg_path = default_ffmpeg_path(&app, ffmpeg.as_deref())?;
    let task = tauri::async_runtime::spawn_blocking(move || {
        let sources = sources.into_iter().map(PathBuf::from).collect::<Vec<_>>();
        let total = sources.len();
        let output_root = PathBuf::from(output_directory);
        let ffmpeg = ffmpeg_path;
        let mut destinations = HashSet::new();
        let mut items = Vec::new();
        let mut source_bytes = 0_u64;
        let mut output_bytes = 0_u64;
        let mut cancelled = false;

        for (index, source) in sources.iter().enumerate() {
            if token.load(Ordering::Relaxed) {
                cancelled = true;
                break;
            }
            let output_dir = if same_folder {
                source
                    .parent()
                    .unwrap_or_else(|| std::path::Path::new("."))
                    .join("opus")
            } else {
                output_root.clone()
            };
            let mut destination = output_dir.join(source.file_name().unwrap_or_default());
            destination.set_extension(output_format.extension());
            if !destinations.insert(destination.clone()) {
                let parent_name = source
                    .parent()
                    .and_then(|path| path.file_name())
                    .unwrap_or_default()
                    .to_string_lossy();
                let stem = source.file_stem().unwrap_or_default().to_string_lossy();
                destination = output_dir.join(format!(
                    "{stem} - {parent_name}.{}",
                    output_format.extension()
                ));
                destinations.insert(destination.clone());
            }

            let _ = app_for_task.emit(
                "conversion-progress",
                serde_json::json!({
                    "jobId": event_job_id,
                    "completed": index,
                    "total": total,
                    "current": source,
                    "stage": "started"
                }),
            );
            let options = ConversionOptions {
                source: source.clone(),
                destination: destination.clone(),
                format: output_format,
                quality: bitrate_choice,
                source_kbps: None,
                source_is_lossless: AudioFormat::from_path(source)
                    .is_some_and(AudioFormat::is_lossless),
                copy_covers,
                clean_tags,
                normalize: normalize && output_format == OutputFormat::Opus,
                target_lufs,
                ffmpeg: ffmpeg.clone(),
                dry_run: false,
            };
            let item = match convert_file_with_cancel(&options, Some(&token)) {
                Ok(result) => {
                    if result.status == opusmate_core::convert::ConversionStatus::Converted {
                        source_bytes = source_bytes.saturating_add(
                            std::fs::metadata(source)
                                .map(|metadata| metadata.len())
                                .unwrap_or_default(),
                        );
                        output_bytes = output_bytes.saturating_add(
                            std::fs::metadata(&result.destination)
                                .map(|metadata| metadata.len())
                                .unwrap_or_default(),
                        );
                    }
                    serde_json::json!({
                        "source": result.source,
                        "destination": result.destination,
                        "status": result.status,
                        "bitrateKbps": result.bitrate_kbps,
                        "warning": result.warning_es,
                        "error": null
                    })
                }
                Err(opusmate_core::CoreError::Cancelled) => {
                    cancelled = true;
                    break;
                }
                Err(error) => serde_json::json!({
                    "source": source,
                    "destination": destination,
                    "status": "error",
                    "error": error.to_string()
                }),
            };
            items.push(item);
            let _ = app_for_task.emit(
                "conversion-progress",
                serde_json::json!({
                    "jobId": event_job_id,
                    "completed": items.len(),
                    "total": total,
                    "current": source,
                    "stage": "finished"
                }),
            );
        }
        let completed = items.len();
        Ok::<_, String>(serde_json::json!({
            "items": items,
            "completed": completed,
            "total": total,
            "cancelled": cancelled,
            "sourceBytes": source_bytes,
            "outputBytes": output_bytes
        }))
    })
    .await
    .map_err(|error| format!("Falló la cola de conversión: {error}"))?;

    state
        .operations
        .lock()
        .map_err(|_| "No se pudo limpiar el estado de operaciones.".to_owned())?
        .remove(&job_id);
    let result = task?;
    let created = result
        .get("items")
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
        .filter(|item| item.get("status").and_then(serde_json::Value::as_str) == Some("converted"))
        .filter_map(|item| {
            item.get("destination")
                .and_then(serde_json::Value::as_str)
                .map(PathBuf::from)
        })
        .collect::<Vec<_>>();
    if !created.is_empty() {
        *state
            .undo
            .lock()
            .map_err(|_| "No se pudo guardar la acción de deshacer.".to_owned())? =
            Some(tools::ToolUndo::from_created(created));
    }
    Ok(result)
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
        .plugin(tauri_plugin_dialog::init())
        .manage(AppState::default())
        .invoke_handler(tauri::generate_handler![
            scan_music_library,
            get_library_stats,
            list_library_tracks,
            analyze_tool,
            apply_tool,
            undo_last_operation,
            load_app_settings,
            save_app_settings,
            inspect_selection,
            validate_manual_path,
            show_in_explorer,
            convert_track,
            convert_queue,
            cancel_operation
        ])
        .run(tauri::generate_context!())
        .expect("No se pudo iniciar OpusMate");
}
