#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use opusmate_core::bitrate::BitrateChoice;
use opusmate_core::config::{Config, load_config, save_config};
use opusmate_core::convert::{ConversionOptions, ConversionResult, convert_file_with_cancel};
use opusmate_core::formats::{AudioFormat, OutputFormat};
use opusmate_core::library::{
    LibraryEntry, LibraryScanSummary, LibraryStats, library_stats, list_library_filtered_page,
    scan_library_with_progress,
};
use opusmate_core::metatags::{metadata_from_tags, read_tags};
use opusmate_core::naming::{DEFAULT_TEMPLATE, render_filename, sanitize_filename};
use opusmate_core::progress::ProgressSink;
use opusmate_core::selection::{PathValidation, SelectionSummary, inspect_paths, validate_path};
use opusmate_core::watermarks::{WatermarkRules, clean_text};
use serde::Deserialize;
use serde_json::Value;
use tauri::{Emitter, Manager, State};
use tracing::{info, warn};

mod logging;
mod storage;
mod tools;

static START: OnceLock<Instant> = OnceLock::new();

fn elapsed_since_start() -> u128 {
    START
        .get()
        .map(|started| started.elapsed().as_millis())
        .unwrap_or_default()
}

#[derive(Default)]
struct AppState {
    operations: Mutex<std::collections::HashMap<String, Arc<AtomicBool>>>,
    undo: Mutex<Option<tools::ToolUndo>>,
}

fn register_job(state: &State<'_, AppState>, job_id: &str) -> Result<Arc<AtomicBool>, String> {
    let token = Arc::new(AtomicBool::new(false));
    let mut operations = state
        .operations
        .lock()
        .map_err(|_| "No se pudo acceder al estado de operaciones.".to_owned())?;
    if operations.contains_key(job_id) {
        return Err("Ya hay una operación con ese identificador.".to_owned());
    }
    operations.insert(job_id.to_owned(), Arc::clone(&token));
    Ok(token)
}

fn unregister_job(state: &State<'_, AppState>, job_id: &str) {
    if let Ok(mut operations) = state.operations.lock() {
        operations.remove(job_id);
    }
}

struct TaskProgress {
    app: tauri::AppHandle,
    job_id: String,
    task: String,
    started: Instant,
    cancel: Arc<AtomicBool>,
    last: Mutex<(usize, usize, String)>,
    step: Mutex<String>,
    emit_lock: Mutex<Option<Instant>>,
}

impl TaskProgress {
    fn new(
        app: tauri::AppHandle,
        job_id: String,
        task: &str,
        cancel: Arc<AtomicBool>,
    ) -> Arc<Self> {
        Arc::new(Self {
            app,
            job_id,
            task: task.to_owned(),
            started: Instant::now(),
            cancel,
            last: Mutex::new((0, 0, String::new())),
            step: Mutex::new("Preparando…".to_owned()),
            emit_lock: Mutex::new(None),
        })
    }

    fn start(&self, total: usize) {
        self.emit(0, total, "", "running", None, false, None);
    }

    fn finish(&self, summary: String, undo: bool, notice: &str) {
        let (done, total, current) = self
            .last
            .lock()
            .map(|last| last.clone())
            .unwrap_or_default();
        self.emit(
            done,
            total,
            &current,
            "finished",
            Some(summary),
            undo,
            Some(notice),
        );
    }

    fn fail(&self, message: &str) {
        let (done, total, current) = self
            .last
            .lock()
            .map(|last| last.clone())
            .unwrap_or_default();
        self.emit(
            done,
            total,
            &current,
            "error",
            Some(message.to_owned()),
            false,
            None,
        );
    }

    fn cancel(&self) {
        let (done, total, current) = self
            .last
            .lock()
            .map(|last| last.clone())
            .unwrap_or_default();
        self.emit(
            done,
            total,
            &current,
            "cancelled",
            Some("Operación cancelada.".to_owned()),
            false,
            None,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn emit(
        &self,
        done: usize,
        total: usize,
        current: &str,
        stage: &str,
        summary: Option<String>,
        undo_available: bool,
        notice: Option<&str>,
    ) {
        let elapsed_ms = self.started.elapsed().as_millis() as u64;
        let elapsed_seconds = (elapsed_ms as f64 / 1000.0).max(0.001);
        let speed = done as f64 / elapsed_seconds;
        let eta = if done > 0 && total > done {
            Some((total - done) as f64 / speed)
        } else {
            None
        };
        let percent = if total > 0 {
            (done as f64 / total as f64 * 100.0).clamp(0.0, 100.0)
        } else {
            0.0
        };
        let step = self
            .step
            .lock()
            .map(|step| step.clone())
            .unwrap_or_else(|_| "Preparando…".to_owned());
        let _ = self.app.emit(
            "task-progress",
            serde_json::json!({
                "jobId": self.job_id,
                "task": self.task,
                "done": done,
                "total": total,
                "percent": percent,
                "current": current,
                "step": step,
                "elapsedMs": elapsed_ms,
                "speedPerSecond": speed,
                "etaSeconds": eta,
                "stage": stage,
                "summary": summary,
                "undoAvailable": undo_available,
                "notice": notice
            }),
        );
    }
}

impl ProgressSink for TaskProgress {
    fn update(&self, done: usize, total: usize, current: &std::path::Path) {
        let current = opusmate_core::paths::to_display(current);
        if let Ok(mut last) = self.last.lock() {
            *last = (done, total, current.clone());
        }
        let final_update = total > 0 && done + 1 >= total;
        let should_emit = if let Ok(mut emitted) = self.emit_lock.lock() {
            let due = emitted.is_none_or(|instant| instant.elapsed() >= Duration::from_millis(100));
            if due || final_update {
                *emitted = Some(Instant::now());
            }
            due || final_update
        } else {
            true
        };
        if should_emit {
            self.emit(done, total, &current, "running", None, false, None);
        }
    }

    fn stage(&self, label: &str) {
        let changed = if let Ok(mut step) = self.step.lock() {
            if step.as_str() == label {
                false
            } else {
                *step = label.to_owned();
                true
            }
        } else {
            false
        };
        if !changed {
            return;
        }
        let (done, total, current) = self
            .last
            .lock()
            .map(|last| last.clone())
            .unwrap_or_default();
        self.emit(done, total, &current, "running", None, false, None);
    }

    fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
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
    #[serde(default = "default_filename_template")]
    filename_template: String,
}

fn default_filename_template() -> String {
    DEFAULT_TEMPLATE.to_owned()
}

#[tauri::command]
async fn scan_music_library(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    job_id: String,
    folder: String,
    database: String,
) -> Result<LibraryScanSummary, String> {
    let token = register_job(&state, &job_id)?;
    let progress = TaskProgress::new(app, job_id.clone(), "Analizar biblioteca", token);
    progress.start(0);
    info!(job_id = %job_id, folder = %folder, "library scan started");
    let scan_started = Instant::now();
    let task_progress = Arc::clone(&progress);
    let task = tauri::async_runtime::spawn_blocking(move || {
        scan_library_with_progress(
            &PathBuf::from(folder),
            &PathBuf::from(database),
            task_progress.as_ref(),
        )
    })
    .await;
    unregister_job(&state, &job_id);
    match task {
        Ok(Ok(summary)) => {
            info!(
                job_id = %job_id,
                elapsed_ms = scan_started.elapsed().as_millis(),
                total = summary.total,
                added = summary.added,
                updated = summary.updated,
                unchanged = summary.unchanged,
                warnings = summary.warnings,
                "library scan finished"
            );
            progress.finish(
                format!(
                    "{} archivos analizados ({} nuevos, {} modificados).",
                    summary.total, summary.added, summary.updated
                ),
                false,
                "success",
            );
            Ok(summary)
        }
        Ok(Err(error)) => {
            warn!(
                job_id = %job_id,
                elapsed_ms = scan_started.elapsed().as_millis(),
                error = %error,
                "library scan failed"
            );
            if matches!(error, opusmate_core::CoreError::Cancelled) {
                progress.cancel();
            } else {
                progress.fail(&error.to_string());
            }
            Err(error.to_string())
        }
        Err(error) => {
            warn!(job_id = %job_id, error = %error, "library scan task join failed");
            progress.fail(&error.to_string());
            Err(format!("Falló la tarea de escaneo: {error}"))
        }
    }
}

#[tauri::command]
async fn get_library_stats(database: String) -> Result<LibraryStats, String> {
    let started = Instant::now();
    let result = tauri::async_runtime::spawn_blocking(move || {
        library_stats(&PathBuf::from(database)).map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| format!("Falló la consulta de biblioteca: {error}"))?;
    info!(
        elapsed_ms = started.elapsed().as_millis(),
        ok = result.is_ok(),
        "library stats loaded"
    );
    result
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
    state: State<'_, AppState>,
    job_id: String,
    operation: String,
    paths: Vec<String>,
    mut options: Value,
) -> Result<tools::ToolAnalysis, String> {
    apply_ffmpeg_default(&app, &mut options)?;
    apply_storage_defaults(&app, &mut options)?;
    let token = register_job(&state, &job_id)?;
    let progress = TaskProgress::new(app, job_id.clone(), "Analizar", token);
    progress.start(paths.len());
    let count = paths.len();
    info!(job_id = %job_id, %operation, files = count, "analysis started");
    let started = Instant::now();
    let task_progress = Arc::clone(&progress);
    let task_operation = operation.clone();
    let task = tauri::async_runtime::spawn_blocking(move || {
        let paths = paths
            .into_iter()
            .map(|path| PathBuf::from(opusmate_core::paths::clean_path_string(&path)))
            .collect::<Vec<_>>();
        tools::analyze_with_progress(&task_operation, &paths, &options, task_progress.as_ref())
    })
    .await;
    unregister_job(&state, &job_id);
    match task {
        Ok(Ok(result)) => {
            info!(
                job_id = %job_id,
                operation = %result.operation,
                files = count,
                rows = result.rows.len(),
                elapsed_ms = started.elapsed().as_millis(),
                "analysis finished"
            );
            progress.finish(result.summary.clone(), false, "success");
            Ok(result)
        }
        Ok(Err(error)) => {
            warn!(
                job_id = %job_id,
                %operation,
                files = count,
                elapsed_ms = started.elapsed().as_millis(),
                error = %error,
                "analysis failed"
            );
            if matches!(error, opusmate_core::CoreError::Cancelled) {
                progress.cancel();
            } else {
                progress.fail(&error.to_string());
            }
            Err(error.to_string())
        }
        Err(error) => {
            warn!(job_id = %job_id, %operation, error = %error, "analysis task join failed");
            progress.fail(&error.to_string());
            Err(format!("Falló el análisis: {error}"))
        }
    }
}

#[tauri::command]
async fn apply_tool(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    job_id: String,
    operation: String,
    changes: Vec<tools::ToolChange>,
    mut options: Value,
) -> Result<Value, String> {
    apply_ffmpeg_default(&app, &mut options)?;
    apply_storage_defaults(&app, &mut options)?;
    let selected_count = changes.iter().filter(|change| change.selected).count();
    let token = register_job(&state, &job_id)?;
    let progress = TaskProgress::new(app, job_id.clone(), "Aplicar", token);
    progress.start(selected_count);
    let task_progress = Arc::clone(&progress);
    let task = tauri::async_runtime::spawn_blocking(move || {
        tools::apply_with_progress(&operation, &changes, &options, task_progress.as_ref())
    })
    .await;
    unregister_job(&state, &job_id);
    let task = match task {
        Ok(task) => task,
        Err(error) => {
            progress.fail(&error.to_string());
            return Err(format!("Falló la tarea de aplicación: {error}"));
        }
    };

    match task {
        Ok((result, undo)) => {
            *state
                .undo
                .lock()
                .map_err(|_| "No se pudo guardar la acción de deshacer.".to_owned())? = Some(undo);
            progress.finish(
                format!("{selected_count} cambio(s) aplicados."),
                true,
                "success",
            );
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
            if failure.message.contains("cancelada") {
                progress.cancel();
            } else {
                progress.fail(&failure.message);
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
fn app_paths(app: tauri::AppHandle) -> Result<storage::AppPaths, String> {
    let started = Instant::now();
    let paths = storage::resolve(&app)?;
    info!(
        elapsed_ms = started.elapsed().as_millis(),
        total_ms = elapsed_since_start(),
        portable = paths.portable,
        "app paths resolved"
    );
    Ok(paths)
}

#[tauri::command]
fn load_app_settings(app: tauri::AppHandle) -> Result<Config, String> {
    let started = Instant::now();
    let paths = storage::resolve(&app)?;
    let config = load_config(Path::new(&paths.config)).map_err(|error| error.to_string())?;
    info!(
        elapsed_ms = started.elapsed().as_millis(),
        total_ms = elapsed_since_start(),
        "app settings loaded"
    );
    Ok(config)
}

fn default_ffmpeg_path(
    app: &tauri::AppHandle,
    configured: Option<&str>,
) -> Result<PathBuf, String> {
    // Orden único de resolución: portátil, recurso del instalador, ruta
    // configurada y, por último, PATH. Así el paquete funciona sin instalar
    // nada y una ruta antigua no tapa el binario incluido.
    if let Ok(executable) = std::env::current_exe()
        && let Some(directory) = executable.parent()
    {
        let portable_ffmpeg = directory.join("ffmpeg.exe");
        if portable_ffmpeg.is_file() {
            return Ok(portable_ffmpeg);
        }
    }

    let bundled = app
        .path()
        .resource_dir()
        .map_err(|error| format!("No se pudo localizar FFmpeg incluido: {error}"))?
        .join("ffmpeg.exe");
    if bundled.is_file() {
        return Ok(bundled);
    }

    if let Some(path) = configured.filter(|path| !path.trim().is_empty()) {
        return Ok(PathBuf::from(path));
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

fn apply_storage_defaults(app: &tauri::AppHandle, options: &mut Value) -> Result<(), String> {
    let paths = storage::resolve(app)?;
    if !options.is_object() {
        *options = Value::Object(Default::default());
    }
    let object = options
        .as_object_mut()
        .ok_or_else(|| "No se pudieron preparar las opciones de almacenamiento.".to_owned())?;
    let cache = PathBuf::from(&paths.cache_dir).join("cover-cache.sqlite3");
    object
        .entry("cacheDatabase")
        .or_insert_with(|| Value::String(cache.to_string_lossy().into_owned()));
    object
        .entry("backupDirectory")
        .or_insert_with(|| Value::String(paths.backups_dir.clone()));
    Ok(())
}

#[tauri::command]
fn save_app_settings(app: tauri::AppHandle, config: Config) -> Result<(), String> {
    let paths = storage::resolve(&app)?;
    save_config(&config, Path::new(&paths.config))
        .map(|_| ())
        .map_err(|error| error.to_string())
}

#[tauri::command]
async fn cover_preview(
    path: String,
    size: u32,
) -> Result<Option<opusmate_core::covers::CoverImage>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let path = PathBuf::from(opusmate_core::paths::clean_path_string(&path));
        opusmate_core::covers::cover_preview(&path, size).map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| format!("Falló la miniatura de carátula: {error}"))?
}

#[tauri::command]
async fn audio_visuals(
    path: String,
    points: usize,
) -> Result<opusmate_core::visuals::AudioVisuals, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let path = PathBuf::from(opusmate_core::paths::clean_path_string(&path));
        opusmate_core::visuals::audio_visuals(&path, points).map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| format!("Falló el análisis visual: {error}"))?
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
    validate_path(&PathBuf::from(opusmate_core::paths::clean_path_string(
        &path,
    )))
    .map_err(|error| error.to_string())
}

#[tauri::command]
fn open_release_page(url: String) -> Result<(), String> {
    let url = url.trim();
    let expected = "https://github.com/MarioMunPeq/opusmate/releases/";
    if !url.starts_with(expected) {
        return Err("Solo se puede abrir la página oficial de Releases de OpusMate.".to_owned());
    }

    #[cfg(target_os = "windows")]
    let result = opusmate_core::process::new_command("explorer.exe")
        .arg(url)
        .spawn();

    #[cfg(target_os = "macos")]
    let result = std::process::Command::new("open").arg(url).spawn();

    #[cfg(all(unix, not(target_os = "macos")))]
    let result = std::process::Command::new("xdg-open").arg(url).spawn();

    result
        .map(|_| ())
        .map_err(|error| format!("No se pudo abrir la página de descargas: {error}"))
}

#[tauri::command]
fn show_in_explorer(path: String) -> Result<(), String> {
    let path = PathBuf::from(opusmate_core::paths::clean_path_string(&path));
    if !path.exists() {
        return Err(format!("No existe la ruta: {}", path.display()));
    }

    #[cfg(target_os = "windows")]
    let result = if path.is_dir() {
        opusmate_core::process::new_command("explorer.exe")
            .arg(&path)
            .spawn()
    } else {
        opusmate_core::process::new_command("explorer.exe")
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

fn conversion_destination(
    source: &Path,
    output_dir: &Path,
    format: OutputFormat,
    template: &str,
    clean_tags: bool,
    used: &mut HashSet<String>,
) -> Result<PathBuf, String> {
    let tags = read_tags(source).unwrap_or_default();
    let metadata = metadata_from_tags(&tags);
    let mut stem = render_filename(template, &metadata, source)
        .map_err(|error| format!("No se pudo preparar el nombre de salida: {error}"))?;
    if clean_tags {
        let cleaned = clean_text(&stem, &WatermarkRules::default())
            .map_err(|error| format!("No se pudo limpiar el nombre de salida: {error}"))?;
        if !cleaned.is_empty() {
            stem = cleaned;
        }
    }
    let mut base = sanitize_filename(&stem);
    if base.is_empty() {
        base = source
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
    }
    if base.is_empty() {
        base = "audio".to_owned();
    }
    let extension = format.extension();
    let mut suffix = 2;
    let mut candidate = base.clone();
    loop {
        let destination = output_dir.join(format!("{candidate}.{extension}"));
        let key = destination.to_string_lossy().to_lowercase();
        if !destination.exists() && used.insert(key) {
            return Ok(destination);
        }
        candidate = format!("{base} ({suffix})");
        suffix += 1;
    }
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
    let token = register_job(&state, &job_id)?;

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
                source: PathBuf::from(opusmate_core::paths::clean_path_string(&source)),
                destination: PathBuf::from(opusmate_core::paths::clean_path_string(&destination)),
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
        filename_template,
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

    let total_sources = sources.len();
    let token = register_job(&state, &job_id)?;
    let progress = TaskProgress::new(app.clone(), job_id.clone(), "Convertir", Arc::clone(&token));
    progress.start(total_sources);

    let app_for_task = app.clone();
    let event_job_id = job_id.clone();
    let task_progress = Arc::clone(&progress);
    let ffmpeg_path = default_ffmpeg_path(&app, ffmpeg.as_deref())?;
    let task = tauri::async_runtime::spawn_blocking(move || {
        let sources = sources
            .into_iter()
            .map(|path| PathBuf::from(opusmate_core::paths::clean_path_string(&path)))
            .collect::<Vec<_>>();
        let total = sources.len();
        let output_root = PathBuf::from(output_directory);
        let ffmpeg = ffmpeg_path;
        let template = if filename_template.trim().is_empty() {
            DEFAULT_TEMPLATE.to_owned()
        } else {
            filename_template
        };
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
            let destination = match conversion_destination(
                source,
                &output_dir,
                output_format,
                &template,
                clean_tags,
                &mut destinations,
            ) {
                Ok(destination) => destination,
                Err(error) => {
                    items.push(serde_json::json!({
                        "source": source,
                        "destination": output_dir,
                        "status": "error",
                        "error": error
                    }));
                    continue;
                }
            };

            task_progress.update(index, total, source);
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
            task_progress.update(items.len(), total, source);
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
        let converted = items
            .iter()
            .filter(|item| item["status"] == "converted")
            .count();
        let skipped = items
            .iter()
            .filter(|item| item["status"] == "skipped")
            .count();
        let failed = items
            .iter()
            .filter(|item| item["status"] == "error")
            .count();
        Ok::<_, String>(serde_json::json!({
            "items": items,
            "completed": completed,
            "converted": converted,
            "skipped": skipped,
            "failed": failed,
            "total": total,
            "cancelled": cancelled,
            "sourceBytes": source_bytes,
            "outputBytes": output_bytes
        }))
    })
    .await
    .map_err(|error| format!("Falló la cola de conversión: {error}"))?;
    unregister_job(&state, &job_id);
    let result = match task {
        Ok(result) => result,
        Err(error) => {
            progress.fail(&error);
            return Err(error);
        }
    };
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
    let undo_available = !created.is_empty();
    if undo_available {
        *state
            .undo
            .lock()
            .map_err(|_| "No se pudo guardar la acción de deshacer.".to_owned())? =
            Some(tools::ToolUndo::from_created(created));
    }
    let count = |key: &str| {
        result
            .get(key)
            .and_then(serde_json::Value::as_u64)
            .unwrap_or_default()
    };
    let converted = count("converted");
    let skipped = count("skipped");
    let failed = count("failed");
    let cancelled = result
        .get("cancelled")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    if cancelled {
        progress.cancel();
    } else {
        let notice = if converted > 0 { "success" } else { "info" };
        progress.finish(
            format!(
                "{converted} convertidos, {skipped} omitidos y {failed} con error de {total_sources} archivo(s)."
            ),
            undo_available,
            notice,
        );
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
    info!(%job_id, "cancellation requested");
    Ok(())
}

#[tauri::command]
fn frontend_ready(ms_since_navigation: f64) {
    info!(
        elapsed_ms = elapsed_since_start(),
        navigation_ms = ms_since_navigation,
        "frontend ready"
    );
}

fn main() {
    let process_started = Instant::now();
    let _ = START.set(process_started);
    let log_path = logging::init();
    info!(
        version = env!("CARGO_PKG_VERSION"),
        log = log_path
            .as_ref()
            .map(|path| path.display().to_string())
            .unwrap_or_default(),
        "OpusMate starting"
    );

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(AppState::default())
        .setup(move |app| {
            info!(elapsed_ms = elapsed_since_start(), "tauri setup started");
            let handle = app.handle().clone();
            // Restaurar la geometría de la ventana no debe retrasar la creación
            // del WebView ni la primera pintura.
            std::thread::spawn(move || {
                let started = Instant::now();
                if let Ok(paths) = storage::resolve(&handle)
                    && let Some(window) = handle.get_webview_window("main")
                    && let Some(state) = storage::load_window_state(Path::new(&paths.window_state))
                {
                    let _ = window.set_size(tauri::PhysicalSize::new(state.width, state.height));
                    let _ = window.set_position(tauri::PhysicalPosition::new(state.x, state.y));
                    if state.maximized {
                        let _ = window.maximize();
                    }
                }
                info!(
                    elapsed_ms = started.elapsed().as_millis(),
                    total_ms = elapsed_since_start(),
                    "window state restored"
                );
            });
            info!(elapsed_ms = elapsed_since_start(), "tauri setup finished");
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { .. } = event
                && let Ok(paths) = storage::resolve(window.app_handle())
            {
                let maximized = window.is_maximized().unwrap_or(false);
                let size = window.inner_size().unwrap_or_default();
                let position = window.outer_position().unwrap_or_default();
                let state = storage::WindowState {
                    x: position.x,
                    y: position.y,
                    width: size.width,
                    height: size.height,
                    maximized,
                };
                let _ = storage::save_window_state(Path::new(&paths.window_state), &state);
            }
        })
        .invoke_handler(tauri::generate_handler![
            app_paths,
            scan_music_library,
            get_library_stats,
            list_library_tracks,
            analyze_tool,
            apply_tool,
            undo_last_operation,
            load_app_settings,
            save_app_settings,
            audio_visuals,
            cover_preview,
            inspect_selection,
            validate_manual_path,
            show_in_explorer,
            open_release_page,
            convert_track,
            convert_queue,
            cancel_operation,
            frontend_ready
        ])
        .run(tauri::generate_context!())
        .expect("No se pudo iniciar OpusMate");
    info!(
        elapsed_ms = process_started.elapsed().as_millis(),
        "OpusMate stopped"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_mp3(path: &Path) {
        let frame_size = 417;
        let mut bytes = Vec::new();
        for _ in 0..4 {
            bytes.extend_from_slice(&[0xff, 0xfb, 0x90, 0x00]);
            bytes.extend(std::iter::repeat_n(0, frame_size - 4));
        }
        std::fs::write(path, bytes).unwrap();
    }

    #[test]
    fn conversion_destination_cleans_names_and_reserves_collisions() {
        let temp = tempfile::tempdir().unwrap();
        let output = temp.path().join("opus");
        std::fs::create_dir_all(&output).unwrap();
        let first = temp
            .path()
            .join("A Horse With No Name_spotdown.org (1).mp3");
        let second = temp.path().join("A Horse with No Name_spotdown.org.mp3");
        make_mp3(&first);
        make_mp3(&second);
        let mut used = HashSet::new();
        let first_destination = conversion_destination(
            &first,
            &output,
            OutputFormat::Opus,
            DEFAULT_TEMPLATE,
            true,
            &mut used,
        )
        .unwrap();
        let second_destination = conversion_destination(
            &second,
            &output,
            OutputFormat::Opus,
            DEFAULT_TEMPLATE,
            true,
            &mut used,
        )
        .unwrap();
        assert_eq!(
            first_destination.file_name().unwrap().to_string_lossy(),
            "A Horse With No Name.opus"
        );
        assert_eq!(
            second_destination.file_name().unwrap().to_string_lossy(),
            "A Horse with No Name (2).opus"
        );
        assert!(!first_destination.exists());
    }

    #[test]
    fn conversion_destination_uses_template_and_cleans_tags() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("Flames of Fortune_spotdown.org.mp3");
        make_mp3(&source);
        opusmate_core::metatags::write_tags(
            &source,
            &opusmate_core::metatags::TagUpdates::from([
                (
                    "artist".to_owned(),
                    Some("Don Toliver & Ludwig Göransson, Sinners Movie".to_owned()),
                ),
                ("title".to_owned(), Some("Flames of Fortune".to_owned())),
            ]),
            false,
        )
        .unwrap();
        let destination = conversion_destination(
            &source,
            temp.path(),
            OutputFormat::Opus,
            "{artist} - {title}",
            true,
            &mut HashSet::new(),
        )
        .unwrap();
        let name = destination.file_name().unwrap().to_string_lossy();
        assert!(!name.contains("spotdown"));
        assert!(name.contains("Flames of Fortune.opus"));
    }
}
