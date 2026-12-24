#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, mpsc};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use notify::{RecursiveMode, Watcher};
use opusmate_core::bitrate::BitrateChoice;
use opusmate_core::config::{Config, load_config, save_config};
use opusmate_core::convert::{ConversionOptions, ConversionResult, convert_file_with_cancel};
use opusmate_core::formats::{AudioFormat, OutputFormat};
use opusmate_core::library::{
    LibraryEntry, LibraryScanSummary, LibraryStats, export_library_report,
    library_conversion_savings, library_stats, list_library_filtered_page,
    scan_library_with_progress,
};
use opusmate_core::message::Message;
use opusmate_core::metatags::{metadata_from_tags, read_tags};
use opusmate_core::naming::{DEFAULT_TEMPLATE, render_filename, sanitize_filename};
use opusmate_core::progress::ProgressSink;
use opusmate_core::selection::{PathValidation, SelectionSummary, inspect_paths, validate_path};
use opusmate_core::watermarks::{WatermarkRules, clean_text};
use serde::Deserialize;
use serde_json::Value;
use tauri::{Emitter, Manager, State};
use tracing::{info, warn};

mod context_menu;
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
    undo: Mutex<Vec<tools::UndoHistoryRecord>>,
    watchers: Mutex<HashMap<String, Arc<AtomicBool>>>,
    paused_operations: Arc<Mutex<HashSet<String>>>,
}

fn save_history(app: &tauri::AppHandle, state: &AppState) {
    let Ok(paths) = storage::resolve(app) else {
        warn!("could not resolve storage path for operation history");
        return;
    };
    let Ok(history) = state.undo.lock() else {
        warn!("could not lock operation history for saving");
        return;
    };
    if let Err(error) =
        storage::save_operation_history(Path::new(&paths.operation_history), history.as_slice())
    {
        warn!(%error, "could not save operation history");
    }
}

fn prune_history(app: &tauri::AppHandle, state: &AppState) {
    let retention_days = storage::resolve(app)
        .ok()
        .and_then(|paths| load_config(Path::new(&paths.config)).ok())
        .map(|config| u64::from(config.undo_retention_days.clamp(1, 3650)))
        .unwrap_or(30);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .min(u128::from(u64::MAX)) as u64;
    let oldest = now.saturating_sub(retention_days * 24 * 60 * 60 * 1000);
    let mut changed = false;
    if let Ok(mut history) = state.undo.lock() {
        let previous = history.len();
        history.retain(|entry| entry.created_unix_ms >= oldest);
        changed = history.len() != previous;
    }
    if changed {
        save_history(app, state);
    }
}

fn record_undo(app: &tauri::AppHandle, state: &AppState, operation: &str, undo: tools::ToolUndo) {
    if undo.is_empty() {
        return;
    }
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .min(u128::from(u64::MAX)) as u64;
    if let Ok(mut history) = state.undo.lock() {
        let id = history
            .last()
            .map_or(timestamp, |last| last.id.saturating_add(1).max(timestamp));
        history.push(tools::UndoHistoryRecord {
            id,
            operation: operation.to_owned(),
            created_unix_ms: timestamp,
            undo,
        });
    } else {
        warn!(operation, "could not lock operation history after a change");
        return;
    }
    prune_history(app, state);
    save_history(app, state);
}

fn register_job(state: &State<'_, AppState>, job_id: &str) -> Result<Arc<AtomicBool>, Message> {
    let token = Arc::new(AtomicBool::new(false));
    let mut operations = state.operations.lock().map_err(|_| {
        Message::new("error.stateLock").es("No se pudo acceder al estado de operaciones.")
    })?;
    if operations.contains_key(job_id) {
        return Err(
            Message::new("error.jobExists").es("Ya hay una operación con ese identificador.")
        );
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
            step: Mutex::new("progress.preparing".to_owned()),
            emit_lock: Mutex::new(None),
        })
    }

    fn start(&self, total: usize) {
        self.emit(0, total, "", "running", None, false, None);
    }

    fn finish(&self, summary: Message, undo: bool, notice: &str) {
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

    fn fail(&self, message: Message) {
        let (done, total, current) = self
            .last
            .lock()
            .map(|last| last.clone())
            .unwrap_or_default();
        self.emit(done, total, &current, "error", Some(message), false, None);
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
            Some(Message::new("error.cancelled").es("Operación cancelada.")),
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
        summary: Option<Message>,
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
            .unwrap_or_else(|_| "progress.preparing".to_owned());
        let summary = summary.and_then(|summary| serde_json::to_value(summary).ok());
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

#[derive(Clone, Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct QueueConversionOptions {
    sources: Vec<String>,
    #[serde(default)]
    source_directories: Vec<String>,
    output_directory: String,
    same_folder: bool,
    #[serde(default)]
    preserve_subfolders: bool,
    #[serde(default)]
    sync_only_new: bool,
    format: String,
    quality: String,
    target_lufs: f32,
    ffmpeg: Option<String>,
    normalize: bool,
    clean_tags: bool,
    copy_covers: bool,
    #[serde(default = "default_filename_template")]
    filename_template: String,
    #[serde(default)]
    simulate_only: bool,
    #[serde(default)]
    completed_sources: Vec<String>,
}

fn default_filename_template() -> String {
    DEFAULT_TEMPLATE.to_owned()
}

fn persist_queue_source(
    path: &Path,
    options: &mut QueueConversionOptions,
    source: &Path,
    completed: bool,
) {
    let source = source.to_string_lossy().into_owned();
    if completed {
        if !options
            .completed_sources
            .iter()
            .any(|entry| entry == &source)
        {
            options.completed_sources.push(source);
        }
    } else {
        options.completed_sources.retain(|entry| entry != &source);
    }
    if let Err(error) = storage::save_json(path, options) {
        warn!(%error, "could not persist conversion queue progress");
    }
}

#[tauri::command]
async fn scan_music_library(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    job_id: String,
    folder: String,
    database: String,
) -> Result<LibraryScanSummary, Message> {
    let token = register_job(&state, &job_id)?;
    let progress = TaskProgress::new(app, job_id.clone(), "task.scanLibrary", token);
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
                Message::new("task.scanSummary")
                    .with("total", summary.total)
                    .with("added", summary.added)
                    .with("updated", summary.updated)
                    .counted(summary.total as u64)
                    .es(format!(
                        "{} archivos analizados ({} nuevos, {} modificados).",
                        summary.total, summary.added, summary.updated
                    )),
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
                progress.fail(error.to_message());
            }
            Err(error.to_message())
        }
        Err(error) => {
            warn!(job_id = %job_id, error = %error, "library scan task join failed");
            let message = Message::new("error.scanJoinFailed")
                .with("detail", &error)
                .es(format!("Falló la tarea de escaneo: {error}"));
            progress.fail(message.clone());
            Err(message)
        }
    }
}

#[tauri::command]
async fn get_library_stats(database: String) -> Result<LibraryStats, Message> {
    let started = Instant::now();
    let result = tauri::async_runtime::spawn_blocking(move || {
        library_stats(&PathBuf::from(database)).map_err(|error| error.to_message())
    })
    .await
    .map_err(|error| {
        Message::new("error.statsJoinFailed")
            .with("detail", &error)
            .es(format!("No se pudieron cargar las estadísticas: {error}"))
    })?;
    info!(
        elapsed_ms = started.elapsed().as_millis(),
        ok = result.is_ok(),
        "library stats loaded"
    );
    result
}

#[tauri::command]
async fn get_library_savings(
    database: String,
) -> Result<opusmate_core::compare::LibrarySavings, Message> {
    tauri::async_runtime::spawn_blocking(move || {
        library_conversion_savings(&PathBuf::from(database)).map_err(|error| error.to_message())
    })
    .await
    .map_err(|error| {
        Message::new("error.statsJoinFailed")
            .with("detail", &error)
            .es(format!("No se pudieron cargar los ahorros: {error}"))
    })?
}

#[tauri::command]
async fn export_library_report_command(
    database: String,
    output: String,
    format: String,
) -> Result<serde_json::Value, Message> {
    let report_format = match format.as_str() {
        "csv" => opusmate_core::reports::ReportFormat::Csv,
        "html" => opusmate_core::reports::ReportFormat::Html,
        _ => opusmate_core::reports::ReportFormat::Json,
    };
    tauri::async_runtime::spawn_blocking(move || {
        export_library_report(
            &PathBuf::from(database),
            &PathBuf::from(output),
            report_format,
            false,
        )
        .map(|report| serde_json::json!({"path": report.path, "records": report.records.saturating_sub(1)}))
        .map_err(|error| error.to_message())
    })
    .await
    .map_err(|error| {
        Message::new("error.statsJoinFailed")
            .with("detail", &error)
            .es(format!("Falló la exportación de Biblioteca: {error}"))
    })?
}

#[tauri::command]
fn start_watch_folder(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    watcher_id: String,
    folder: String,
) -> Result<(), Message> {
    let root = PathBuf::from(opusmate_core::paths::clean_path_string(&folder));
    if !root.is_dir() {
        return Err(Message::new("error.watchFolder")
            .with("path", root.display())
            .es(format!(
                "La carpeta de vigilancia no existe: {}",
                root.display()
            )));
    }
    let enabled_at = SystemTime::now();
    let (sender, receiver) = mpsc::channel();
    let mut watcher = notify::recommended_watcher(move |result| {
        let _ = sender.send(result);
    })
    .map_err(|error| {
        Message::new("error.watchStart")
            .with("detail", &error)
            .es(format!("No se pudo iniciar la vigilancia: {error}"))
    })?;
    watcher
        .watch(&root, RecursiveMode::Recursive)
        .map_err(|error| {
            Message::new("error.watchStart")
                .with("detail", &error)
                .es(format!("No se pudo vigilar {}: {error}", root.display()))
        })?;
    let selection =
        inspect_paths(std::slice::from_ref(&root)).map_err(|error| error.to_message())?;
    let seen = selection
        .paths
        .into_iter()
        .filter(|path| {
            std::fs::metadata(path)
                .and_then(|metadata| metadata.modified())
                .is_ok_and(|modified| modified <= enabled_at)
        })
        .map(|path| watch_path_key(&path))
        .collect::<HashSet<_>>();

    let stop = Arc::new(AtomicBool::new(false));
    {
        let mut watchers = state.watchers.lock().map_err(|_| {
            Message::new("error.stateLock").es("No se pudo acceder al estado de vigilancia.")
        })?;
        if watchers.contains_key(&watcher_id) {
            return Err(Message::new("error.watchExists").es("La carpeta ya se está vigilando."));
        }
        watchers.insert(watcher_id.clone(), Arc::clone(&stop));
    }
    let worker_id = watcher_id;
    std::thread::spawn(move || {
        let _watcher = watcher;
        let mut pending = HashMap::<PathBuf, (u64, Option<SystemTime>, u8)>::new();
        while !stop.load(Ordering::Relaxed) {
            match receiver.recv_timeout(Duration::from_secs(1)) {
                Ok(Ok(event)) => {
                    for path in event.paths {
                        if path.is_file()
                            && AudioFormat::from_path(&path).is_some()
                            && !seen.contains(&watch_path_key(&path))
                        {
                            pending.entry(path).or_insert((0, None, 0));
                        }
                    }
                }
                Ok(Err(error)) => {
                    let _ = app.emit(
                        "watch-error",
                        serde_json::json!({"watcherId": worker_id, "detail": error.to_string()}),
                    );
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    let mut ready = Vec::new();
                    pending.retain(|path, (previous_size, previous_modified, stable_rounds)| {
                        let Ok(metadata) = std::fs::metadata(path) else {
                            return false;
                        };
                        let modified = metadata.modified().ok();
                        if metadata.len() > 0
                            && metadata.len() == *previous_size
                            && modified == *previous_modified
                        {
                            *stable_rounds = stable_rounds.saturating_add(1);
                        } else {
                            *stable_rounds = 0;
                        }
                        *previous_size = metadata.len();
                        *previous_modified = modified;
                        if *stable_rounds >= 2 {
                            ready.push(path.clone());
                            false
                        } else {
                            true
                        }
                    });
                    for path in ready {
                        let _ = app.emit(
                            "watch-candidate",
                            serde_json::json!({
                                "watcherId": worker_id,
                                "path": opusmate_core::paths::to_display(&path),
                            }),
                        );
                    }
                }
            }
        }
    });
    Ok(())
}

fn watch_path_key(path: &Path) -> String {
    opusmate_core::paths::to_display(path)
        .replace('/', "\\")
        .to_lowercase()
}

#[tauri::command]
fn stop_watch_folder(state: State<'_, AppState>, watcher_id: String) {
    if let Ok(mut watchers) = state.watchers.lock()
        && let Some(stop) = watchers.remove(&watcher_id)
    {
        stop.store(true, Ordering::Relaxed);
    }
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
) -> Result<Vec<LibraryEntry>, Message> {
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
        .map_err(|error| error.to_message())
    })
    .await
    .map_err(|error| {
        Message::new("error.listJoinFailed")
            .with("detail", &error)
            .es(format!(
                "No se pudo cargar la lista de la biblioteca: {error}"
            ))
    })?
}

#[tauri::command]
async fn analyze_tool(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    job_id: String,
    operation: String,
    paths: Vec<String>,
    mut options: Value,
) -> Result<tools::ToolAnalysis, Message> {
    apply_ffmpeg_default(&app, &mut options)?;
    apply_storage_defaults(&app, &mut options)?;
    let token = register_job(&state, &job_id)?;
    let progress = TaskProgress::new(app, job_id.clone(), "task.analyze", token);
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
                progress.fail(error.to_message());
            }
            Err(error.to_message())
        }
        Err(error) => {
            warn!(job_id = %job_id, %operation, error = %error, "analysis task join failed");
            let message = Message::new("error.analyzeJoinFailed")
                .with("detail", &error)
                .es(format!("Falló el análisis: {error}"));
            progress.fail(message.clone());
            Err(message)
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
) -> Result<Value, Message> {
    let settings = load_app_settings(app.clone())?;
    if settings.simulate_only {
        return Ok(
            serde_json::json!({"simulated": true, "plannedChanges": changes.iter().filter(|change| change.selected).count()}),
        );
    }
    let history_app = app.clone();
    let history_operation = operation.clone();
    apply_ffmpeg_default(&app, &mut options)?;
    apply_storage_defaults(&app, &mut options)?;
    let selected_count = changes.iter().filter(|change| change.selected).count();
    let token = register_job(&state, &job_id)?;
    let progress = TaskProgress::new(app, job_id.clone(), "task.apply", token);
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
            let message = Message::new("error.applyJoinFailed")
                .with("detail", &error)
                .es(format!("Falló la tarea de aplicación: {error}"));
            progress.fail(message.clone());
            return Err(message);
        }
    };

    match task {
        Ok((result, undo)) => {
            record_undo(&history_app, &state, &history_operation, undo);
            progress.finish(
                Message::new("task.appliedSummary")
                    .with("count", selected_count)
                    .counted(selected_count as u64)
                    .es(format!("{selected_count} cambio(s) aplicados.")),
                true,
                "success",
            );
            Ok(result)
        }
        Err(failure) => {
            record_undo(&history_app, &state, &history_operation, failure.undo);
            if failure.message.key == "error.cancelled" {
                progress.cancel();
            } else {
                progress.fail(failure.message.as_ref().clone());
            }
            Err(*failure.message)
        }
    }
}

#[tauri::command]
async fn undo_last_operation(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<(), Message> {
    let record = state
        .undo
        .lock()
        .map_err(|_| Message::new("error.historyLock").es("No se pudo acceder al historial."))?
        .pop()
        .ok_or_else(|| {
            Message::new("error.nothingToUndo").es("No hay ninguna operación que deshacer.")
        })?;
    let failed_undo_record = record.clone();
    let task = tauri::async_runtime::spawn_blocking(move || {
        let result = tools::undo(&record.undo).map_err(|error| error.to_message());
        (record, result)
    })
    .await;
    let task = match task {
        Ok(task) => task,
        Err(error) => {
            state
                .undo
                .lock()
                .map_err(|_| {
                    Message::new("error.historyLock").es("No se pudo restaurar el historial.")
                })?
                .push(failed_undo_record);
            save_history(&app, &state);
            return Err(Message::new("error.undoJoinFailed")
                .with("detail", &error)
                .es(format!("Falló la tarea para deshacer: {error}")));
        }
    };
    let (record, result) = task;
    if let Err(error) = result {
        state
            .undo
            .lock()
            .map_err(|_| {
                Message::new("error.historyLock").es("No se pudo restaurar el historial.")
            })?
            .push(record);
        return Err(error);
    }
    save_history(&app, &state);
    Ok(())
}

#[tauri::command]
fn get_operation_history(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<Vec<tools::UndoHistoryItem>, Message> {
    prune_history(&app, &state);
    let history = state
        .undo
        .lock()
        .map_err(|_| Message::new("error.historyLock").es("No se pudo acceder al historial."))?;
    Ok(history
        .iter()
        .map(|record| tools::UndoHistoryItem {
            id: record.id,
            operation: record.operation.clone(),
            created_unix_ms: record.created_unix_ms,
            reversible: !record.undo.is_empty(),
            file_count: record.undo.file_count(),
            paths: record
                .undo
                .paths()
                .iter()
                .map(|path| path.to_string_lossy().into_owned())
                .collect(),
        })
        .collect())
}

#[tauri::command]
async fn undo_history_file(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    id: u64,
    path: String,
) -> Result<(), Message> {
    let path = PathBuf::from(opusmate_core::paths::clean_path_string(&path));
    let mut history = state
        .undo
        .lock()
        .map_err(|_| Message::new("error.historyLock").es("No se pudo acceder al historial."))?;
    let record = history
        .iter_mut()
        .find(|record| record.id == id)
        .ok_or_else(|| {
            Message::new("error.historyEntryMissing")
                .es("La entrada del historial ya no está disponible.")
        })?;
    record
        .undo
        .undo_paths(&[path])
        .map_err(|error| error.to_message())?;
    drop(history);
    save_history(&app, &state);
    Ok(())
}

#[tauri::command]
fn app_paths(app: tauri::AppHandle) -> Result<storage::AppPaths, Message> {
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
fn load_app_settings(app: tauri::AppHandle) -> Result<Config, Message> {
    let started = Instant::now();
    let paths = storage::resolve(&app)?;
    let config = load_config(Path::new(&paths.config)).map_err(|error| error.to_message())?;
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
) -> Result<PathBuf, Message> {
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
        .map_err(|error| {
            Message::new("error.bundledFfmpeg")
                .with("detail", &error)
                .es(format!("No se pudo localizar FFmpeg incluido: {error}"))
        })?
        .join("ffmpeg.exe");
    if bundled.is_file() {
        return Ok(bundled);
    }

    if let Some(path) = configured.filter(|path| !path.trim().is_empty()) {
        return Ok(PathBuf::from(path));
    }

    Ok(PathBuf::from("ffmpeg"))
}

fn apply_ffmpeg_default(app: &tauri::AppHandle, options: &mut Value) -> Result<(), Message> {
    if !options.is_object() {
        *options = Value::Object(Default::default());
    }
    let configured = options
        .get("ffmpeg")
        .and_then(Value::as_str)
        .filter(|path| !path.trim().is_empty());
    let path = default_ffmpeg_path(app, configured)?;
    let object = options.as_object_mut().ok_or_else(|| {
        Message::new("error.ffmpegOptions").es("No se pudieron preparar las opciones de FFmpeg.")
    })?;
    object.insert(
        "ffmpeg".to_owned(),
        Value::String(path.to_string_lossy().into_owned()),
    );
    Ok(())
}

fn apply_storage_defaults(app: &tauri::AppHandle, options: &mut Value) -> Result<(), Message> {
    let paths = storage::resolve(app)?;
    if !options.is_object() {
        *options = Value::Object(Default::default());
    }
    let object = options.as_object_mut().ok_or_else(|| {
        Message::new("error.storageOptions")
            .es("No se pudieron preparar las opciones de almacenamiento.")
    })?;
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
fn save_app_settings(app: tauri::AppHandle, config: Config) -> Result<(), Message> {
    let paths = storage::resolve(&app)?;
    save_config(&config, Path::new(&paths.config))
        .map(|_| ())
        .map_err(|error| error.to_message())
}

#[tauri::command]
async fn cover_preview(
    path: String,
    size: u32,
) -> Result<Option<opusmate_core::covers::CoverImage>, Message> {
    tauri::async_runtime::spawn_blocking(move || {
        let path = PathBuf::from(opusmate_core::paths::clean_path_string(&path));
        opusmate_core::covers::cover_preview(&path, size).map_err(|error| error.to_message())
    })
    .await
    .map_err(|error| {
        Message::new("error.coverPreview")
            .with("detail", &error)
            .es(format!("Falló la miniatura de carátula: {error}"))
    })?
}

#[tauri::command]
async fn audio_visuals(
    path: String,
    points: usize,
) -> Result<opusmate_core::visuals::AudioVisuals, Message> {
    tauri::async_runtime::spawn_blocking(move || {
        let path = PathBuf::from(opusmate_core::paths::clean_path_string(&path));
        opusmate_core::visuals::audio_visuals(&path, points).map_err(|error| error.to_message())
    })
    .await
    .map_err(|error| {
        Message::new("error.visuals")
            .with("detail", &error)
            .es(format!("Falló el análisis visual: {error}"))
    })?
}

#[tauri::command]
async fn inspect_selection(
    app: tauri::AppHandle,
    paths: Vec<String>,
) -> Result<SelectionSummary, Message> {
    let summary = tauri::async_runtime::spawn_blocking(move || {
        let paths = paths.into_iter().map(PathBuf::from).collect::<Vec<_>>();
        inspect_paths(&paths).map_err(|error| error.to_message())
    })
    .await
    .map_err(|error| {
        Message::new("error.selectionJoinFailed")
            .with("detail", &error)
            .es(format!("Falló el análisis de selección: {error}"))
    })??;
    for path in &summary.paths {
        app.asset_protocol_scope()
            .allow_file(path)
            .map_err(|error| {
                Message::new("error.audioPreview")
                    .with("detail", &error)
                    .es(format!(
                        "No se pudo habilitar la vista previa de audio: {error}"
                    ))
            })?;
    }
    Ok(summary)
}

#[tauri::command]
fn validate_manual_path(path: String) -> Result<PathValidation, Message> {
    validate_path(&PathBuf::from(opusmate_core::paths::clean_path_string(
        &path,
    )))
    .map_err(|error| error.to_message())
}

#[tauri::command]
fn open_release_page(url: String) -> Result<(), Message> {
    let url = url.trim();
    let expected = "https://github.com/MarioMunPeq/opusmate/releases/";
    if !url.starts_with(expected) {
        return Err(Message::new("error.releaseUrl")
            .es("Solo se puede abrir la página oficial de Releases de OpusMate."));
    }

    #[cfg(target_os = "windows")]
    let result = opusmate_core::process::new_command("explorer.exe")
        .arg(url)
        .spawn();

    #[cfg(target_os = "macos")]
    let result = std::process::Command::new("open").arg(url).spawn();

    #[cfg(all(unix, not(target_os = "macos")))]
    let result = std::process::Command::new("xdg-open").arg(url).spawn();

    result.map(|_| ()).map_err(|error| {
        Message::new("error.openRelease")
            .with("detail", &error)
            .es(format!("No se pudo abrir la página de descargas: {error}"))
    })
}

#[tauri::command]
fn show_in_explorer(path: String) -> Result<(), Message> {
    let path = PathBuf::from(opusmate_core::paths::clean_path_string(&path));
    if !path.exists() {
        return Err(Message::new("error.pathMissing")
            .with("path", path.display())
            .es(format!("No existe la ruta: {}", path.display())));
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

    result.map(|_| ()).map_err(|error| {
        Message::new("error.openExplorer")
            .with("detail", &error)
            .es(format!(
                "No se pudo abrir la ubicación en el explorador: {error}"
            ))
    })
}

fn conversion_destination(
    source: &Path,
    output_dir: &Path,
    format: OutputFormat,
    template: &str,
    clean_tags: bool,
    sync_only_new: bool,
    used: &mut HashSet<String>,
) -> Result<PathBuf, Message> {
    let tags = read_tags(source).unwrap_or_default();
    let metadata = metadata_from_tags(&tags);
    let mut stem =
        render_filename(template, &metadata, source).map_err(|error| error.to_message())?;
    if clean_tags {
        let cleaned =
            clean_text(&stem, &WatermarkRules::default()).map_err(|error| error.to_message())?;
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
        if sync_only_new && destination.exists() {
            return Ok(destination);
        }
        if !destination.exists() && used.insert(key) {
            return Ok(destination);
        }
        candidate = format!("{base} ({suffix})");
        suffix += 1;
    }
}

fn inferred_source_root(sources: &[PathBuf]) -> Option<PathBuf> {
    let mut common = opusmate_core::paths::canonical_or_original(sources.first()?.parent()?);
    for source in sources.iter().skip(1) {
        let parent = opusmate_core::paths::canonical_or_original(source.parent()?);
        while !parent.starts_with(&common) {
            if !common.pop() {
                return None;
            }
        }
    }
    Some(common)
}

fn conversion_output_directory(
    source: &Path,
    output_root: &Path,
    same_folder: bool,
    preserve_subfolders: bool,
    source_directories: &[PathBuf],
    inferred_root: Option<&Path>,
) -> PathBuf {
    if same_folder {
        return source
            .parent()
            .unwrap_or_else(|| std::path::Path::new("."))
            .join("opus");
    }
    if preserve_subfolders {
        let source = opusmate_core::paths::canonical_or_original(source);
        let selected_root = source_directories
            .iter()
            .map(|path| opusmate_core::paths::canonical_or_original(path))
            .filter(|root| source.starts_with(root))
            .max_by_key(|root| root.components().count())
            .or_else(|| {
                inferred_root
                    .filter(|root| source.starts_with(root))
                    .map(Path::to_path_buf)
            });
        if let Some(root) = selected_root
            && let Ok(relative) = source.strip_prefix(root)
        {
            return output_root.join(relative.parent().unwrap_or_else(|| Path::new("")));
        }
    }
    output_root.to_path_buf()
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
) -> Result<ConversionResult, Message> {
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
                .map_err(|_| {
                    Message::new("error.stateLock")
                        .es("No se pudo limpiar el estado de operaciones.")
                })?
                .remove(&job_id);
            return Err(Message::new("error.invalidFormat")
                .with("format", &format)
                .es(format!("Formato de salida no válido: {format}.")));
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
        .map_err(|_| {
            Message::new("error.stateLock").es("No se pudo limpiar el estado de operaciones.")
        })?
        .remove(&job_id);
    let result = task_result.map_err(|error| {
        Message::new("error.convertJoinFailed")
            .with("detail", &error)
            .es(format!("Falló la tarea de conversión: {error}"))
    })?;
    if let Ok(result) = &result {
        let _ = app.emit(
            "operation-progress",
            serde_json::json!({"jobId": job_id, "stage": "finished", "status": result.status}),
        );
    }
    result.map_err(|error| error.to_message())
}

fn parse_output_format(format: &str) -> Result<OutputFormat, Message> {
    match format {
        "opus" => Ok(OutputFormat::Opus),
        "mp3" => Ok(OutputFormat::Mp3),
        "aac" => Ok(OutputFormat::Aac),
        "flac" => Ok(OutputFormat::Flac),
        _ => Err(Message::new("error.invalidFormat")
            .with("format", format)
            .es(format!("Formato de salida no válido: {format}."))),
    }
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn preview_conversion_destination(
    source: String,
    source_paths: Vec<String>,
    source_directories: Vec<String>,
    output_directory: String,
    same_folder: bool,
    preserve_subfolders: bool,
    format: String,
    filename_template: String,
    clean_tags: bool,
    sync_only_new: bool,
) -> Result<String, Message> {
    let source = PathBuf::from(opusmate_core::paths::clean_path_string(&source));
    let source_paths = source_paths
        .into_iter()
        .map(|path| PathBuf::from(opusmate_core::paths::clean_path_string(&path)))
        .collect::<Vec<_>>();
    let source_directories = source_directories
        .into_iter()
        .map(|path| PathBuf::from(opusmate_core::paths::clean_path_string(&path)))
        .collect::<Vec<_>>();
    let inferred_root = inferred_source_root(&source_paths);
    let output_directory =
        PathBuf::from(opusmate_core::paths::clean_path_string(&output_directory));
    let output_format = parse_output_format(&format)?;
    let template = if filename_template.trim().is_empty() {
        DEFAULT_TEMPLATE.to_owned()
    } else {
        filename_template
    };
    let output_dir = conversion_output_directory(
        &source,
        &output_directory,
        same_folder,
        preserve_subfolders,
        &source_directories,
        inferred_root.as_deref(),
    );
    tauri::async_runtime::spawn_blocking(move || {
        conversion_destination(
            &source,
            &output_dir,
            output_format,
            &template,
            clean_tags,
            sync_only_new,
            &mut HashSet::new(),
        )
        .map(|destination| opusmate_core::paths::clean_path_string(&destination.to_string_lossy()))
    })
    .await
    .map_err(|error| {
        Message::new("error.convertJoinFailed")
            .with("detail", &error)
            .es(format!("Falló la vista previa de conversión: {error}"))
    })?
}

#[tauri::command]
async fn convert_queue(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    job_id: String,
    options: QueueConversionOptions,
) -> Result<serde_json::Value, Message> {
    if options.sources.is_empty() {
        return Err(Message::new("error.noSources").es("Añade al menos un archivo para convertir."));
    }
    let paths = storage::resolve(&app)?;
    let queue_path = PathBuf::from(paths.conversion_queue);
    let mut persisted_options = options.clone();
    persisted_options.completed_sources.sort();
    persisted_options.completed_sources.dedup();
    storage::save_json(&queue_path, &persisted_options).map_err(|detail| {
        Message::new("error.queueSave")
            .with("detail", &detail)
            .es(format!("No se pudo guardar la cola: {detail}"))
    })?;
    let history_app = app.clone();
    let QueueConversionOptions {
        sources,
        source_directories,
        output_directory,
        same_folder,
        preserve_subfolders,
        sync_only_new,
        format,
        quality,
        target_lufs,
        ffmpeg,
        normalize,
        clean_tags,
        copy_covers,
        filename_template,
        simulate_only,
        completed_sources,
    } = options;
    let completed_set = completed_sources.into_iter().collect::<HashSet<_>>();
    let sources = sources
        .into_iter()
        .filter(|source| !completed_set.contains(source))
        .collect::<Vec<_>>();
    let output_format = parse_output_format(&format)?;
    let bitrate_choice = if quality == "auto" {
        BitrateChoice::Auto
    } else {
        BitrateChoice::Custom(quality.parse::<u16>().map_err(|error| {
            Message::new("error.invalidBitrate")
                .with("detail", &error)
                .es(format!("Bitrate no válido: {error}"))
        })?)
    };
    opusmate_core::bitrate::resolve_bitrate(bitrate_choice).map_err(|error| error.to_message())?;
    if !same_folder && output_directory.trim().is_empty() {
        return Err(Message::new("error.outputRequired")
            .es("Elige una carpeta de salida o activa la subcarpeta /opus."));
    }

    let total_sources = sources.len();
    let token = register_job(&state, &job_id)?;
    let progress = TaskProgress::new(
        app.clone(),
        job_id.clone(),
        "task.convert",
        Arc::clone(&token),
    );
    progress.start(total_sources);

    let app_for_task = app.clone();
    let event_job_id = job_id.clone();
    let paused_operations = Arc::clone(&state.paused_operations);
    let task_progress = Arc::clone(&progress);
    let ffmpeg_path = default_ffmpeg_path(&app, ffmpeg.as_deref())?;
    let task_queue_path = queue_path.clone();
    let task = tauri::async_runtime::spawn_blocking(move || {
        let sources = sources
            .into_iter()
            .map(|path| PathBuf::from(opusmate_core::paths::clean_path_string(&path)))
            .collect::<Vec<_>>();
        let source_directories = source_directories
            .into_iter()
            .map(|path| PathBuf::from(opusmate_core::paths::clean_path_string(&path)))
            .collect::<Vec<_>>();
        let inferred_root = inferred_source_root(&sources);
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
        let mut persistence_options = persisted_options;

        for (index, source) in sources.iter().enumerate() {
            loop {
                if token.load(Ordering::Relaxed) {
                    break;
                }
                let paused = paused_operations
                    .lock()
                    .is_ok_and(|jobs| jobs.contains(&event_job_id));
                if !paused {
                    break;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            if token.load(Ordering::Relaxed) {
                cancelled = true;
                break;
            }
            let output_dir = conversion_output_directory(
                source,
                &output_root,
                same_folder,
                preserve_subfolders,
                &source_directories,
                inferred_root.as_deref(),
            );
            let destination = match conversion_destination(
                source,
                &output_dir,
                output_format,
                &template,
                clean_tags,
                sync_only_new,
                &mut destinations,
            ) {
                Ok(destination) => destination,
                Err(message) => {
                    items.push(serde_json::json!({
                        "source": source,
                        "destination": output_dir,
                        "status": "error",
                        "error": message
                    }));
                    persist_queue_source(&task_queue_path, &mut persistence_options, source, false);
                    continue;
                }
            };

            if sync_only_new && destination.exists() {
                items.push(serde_json::json!({
                    "source": source,
                    "destination": destination,
                    "status": "skipped",
                    "warning": Message::new("convert.sync.existing")
                        .es("El destino ya existe; se ha omitido.")
                }));
                persist_queue_source(&task_queue_path, &mut persistence_options, source, true);
                continue;
            }

            if simulate_only {
                items.push(serde_json::json!({
                    "source": source,
                    "destination": destination,
                    "status": "skipped",
                    "warning": Message::new("convert.simulated")
                        .es("Simulación: no se ha escrito ningún archivo.")
                }));
                persist_queue_source(&task_queue_path, &mut persistence_options, source, true);
                continue;
            }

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
                        "warnings": &result.warnings,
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
                    "error": error.to_message()
                }),
            };
            persist_queue_source(
                &task_queue_path,
                &mut persistence_options,
                source,
                item["status"] != "error",
            );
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
    .map_err(|error| {
        Message::new("error.convertQueueJoinFailed")
            .with("detail", &error)
            .es(format!("Falló la cola de conversión: {error}"))
    })?;
    unregister_job(&state, &job_id);
    if let Ok(mut paused) = state.paused_operations.lock() {
        paused.remove(&job_id);
    }
    let result = match task {
        Ok(result) => result,
        Err(error) => {
            let message = Message::new("error.detail")
                .with("detail", &error)
                .es(error);
            progress.fail(message.clone());
            return Err(message);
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
        record_undo(
            &history_app,
            &state,
            "convert",
            tools::ToolUndo::from_created(created),
        );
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
    if !cancelled && failed == 0 {
        let _ = std::fs::remove_file(&queue_path);
    }
    if cancelled {
        if let Ok(mut paused) = state.paused_operations.lock() {
            paused.remove(&job_id);
        }
        progress.cancel();
    } else {
        if let Ok(mut paused) = state.paused_operations.lock() {
            paused.remove(&job_id);
        }
        let notice = if converted > 0 { "success" } else { "info" };
        progress.finish(
            Message::new("task.convertSummary")
                .with("converted", converted)
                .with("skipped", skipped)
                .with("failed", failed)
                .with("total", total_sources)
                .counted(total_sources as u64)
                .es(format!(
                    "{converted} convertidos, {skipped} omitidos y {failed} con error de {total_sources} archivo(s)."
                )),
            undo_available,
            notice,
        );
    }
    Ok(result)
}

#[tauri::command]
fn get_pending_conversion_queue(
    app: tauri::AppHandle,
) -> Result<Option<QueueConversionOptions>, Message> {
    let paths = storage::resolve(&app)?;
    let path = PathBuf::from(paths.conversion_queue);
    Ok(storage::load_json(&path))
}

#[tauri::command]
fn discard_pending_conversion_queue(app: tauri::AppHandle) -> Result<(), Message> {
    let paths = storage::resolve(&app)?;
    let path = PathBuf::from(paths.conversion_queue);
    match std::fs::remove_file(&path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(Message::new("error.queueDiscard")
            .with("detail", &error)
            .es(format!("No se pudo descartar la cola pendiente: {error}"))),
    }
}

#[tauri::command]
async fn resume_pending_conversion(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    job_id: String,
) -> Result<serde_json::Value, Message> {
    let options = get_pending_conversion_queue(app.clone())?.ok_or_else(|| {
        Message::new("error.pendingQueueMissing").es("No hay ninguna cola pendiente para reanudar.")
    })?;
    convert_queue(app, state, job_id, options).await
}

#[tauri::command]
fn cancel_operation(state: State<'_, AppState>, job_id: String) -> Result<(), Message> {
    let operations = state.operations.lock().map_err(|_| {
        Message::new("error.stateLock").es("No se pudo acceder al estado de operaciones.")
    })?;
    let token = operations.get(&job_id).ok_or_else(|| {
        Message::new("error.jobNotFound")
            .es("No existe una operación activa con ese identificador.")
    })?;
    token.store(true, Ordering::Relaxed);
    if let Ok(mut paused) = state.paused_operations.lock() {
        paused.remove(&job_id);
    }
    info!(%job_id, "cancellation requested");
    Ok(())
}

#[tauri::command]
fn set_operation_paused(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    job_id: String,
    paused: bool,
) -> Result<(), Message> {
    let active = state
        .operations
        .lock()
        .map_err(|_| {
            Message::new("error.stateLock").es("No se pudo acceder al estado de operaciones.")
        })?
        .contains_key(&job_id);
    if !active {
        return Err(Message::new("error.jobNotFound")
            .es("No existe una operación activa con ese identificador."));
    }
    let mut paused_operations = state.paused_operations.lock().map_err(|_| {
        Message::new("error.stateLock").es("No se pudo acceder al estado de operaciones.")
    })?;
    if paused {
        paused_operations.insert(job_id.clone());
    } else {
        paused_operations.remove(&job_id);
    }
    drop(paused_operations);
    let _ = app.emit(
        "task-control",
        serde_json::json!({"jobId": job_id, "paused": paused}),
    );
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

fn existing_path_args(args: impl IntoIterator<Item = String>) -> Vec<String> {
    args.into_iter()
        .filter_map(|argument| {
            let trimmed = argument.trim();
            if trimmed.is_empty() || trimmed.starts_with('-') {
                return None;
            }
            Path::new(trimmed).exists().then(|| trimmed.to_owned())
        })
        .collect()
}

/// Rutas recibidas al abrir la app (por ejemplo, desde el menú contextual).
#[tauri::command]
fn startup_paths() -> Vec<String> {
    existing_path_args(std::env::args().skip(1))
}

const SHUTDOWN_DELAY_SECONDS: u64 = 60;

fn shutdown_args(delay_seconds: u64) -> Vec<String> {
    vec!["/s".to_owned(), "/t".to_owned(), delay_seconds.to_string()]
}

/// Programa el apagado del equipo con unos segundos de margen para cancelarlo.
#[tauri::command]
fn schedule_shutdown(delay_seconds: Option<u64>) -> Result<(), Message> {
    let delay = delay_seconds
        .unwrap_or(SHUTDOWN_DELAY_SECONDS)
        .clamp(1, 600);
    #[cfg(windows)]
    {
        let result = opusmate_core::process::new_command("shutdown.exe")
            .args(shutdown_args(delay))
            .status();
        match result {
            Ok(status) if status.success() => Ok(()),
            Ok(status) => Err(Message::new("error.shutdownFailed")
                .with("detail", status)
                .es(format!("No se pudo programar el apagado: {status}"))),
            Err(error) => Err(Message::new("error.shutdownFailed")
                .with("detail", &error)
                .es(format!("No se pudo programar el apagado: {error}"))),
        }
    }
    #[cfg(not(windows))]
    {
        let _ = delay;
        Err(Message::new("error.shutdownUnsupported")
            .es("El apagado automático solo está disponible en Windows."))
    }
}

/// Cancela un apagado programado previamente.
#[tauri::command]
fn cancel_shutdown() -> Result<(), Message> {
    #[cfg(windows)]
    {
        let result = opusmate_core::process::new_command("shutdown.exe")
            .arg("/a")
            .output();
        match result {
            Ok(output) if output.status.success() => Ok(()),
            Ok(output) => {
                let detail = String::from_utf8_lossy(&output.stderr).trim().to_owned();
                Err(Message::new("error.shutdownCancelFailed")
                    .with("detail", &detail)
                    .es(format!("No se pudo cancelar el apagado: {detail}")))
            }
            Err(error) => Err(Message::new("error.shutdownCancelFailed")
                .with("detail", &error)
                .es(format!("No se pudo cancelar el apagado: {error}"))),
        }
    }
    #[cfg(not(windows))]
    {
        Err(Message::new("error.shutdownUnsupported")
            .es("El apagado automático solo está disponible en Windows."))
    }
}

#[tauri::command]
fn context_menu_status() -> bool {
    context_menu::status()
}

#[tauri::command]
fn set_context_menu(enabled: bool) -> Result<bool, Message> {
    context_menu::set_enabled(enabled)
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
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.show();
                let _ = window.set_focus();
            }
            let paths = existing_path_args(argv.into_iter().skip(1));
            if !paths.is_empty() {
                let _ = app.emit("open-paths", paths);
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(AppState::default())
        .setup(move |app| {
            info!(elapsed_ms = elapsed_since_start(), "tauri setup started");
            if let Ok(paths) = storage::resolve(app.handle())
                && let Some(history) = storage::load_operation_history::<tools::UndoHistoryRecord>(
                    Path::new(&paths.operation_history),
                )
                && let Ok(mut state_history) = app.state::<AppState>().undo.lock()
            {
                *state_history = history;
            }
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
            get_library_savings,
            export_library_report_command,
            start_watch_folder,
            stop_watch_folder,
            list_library_tracks,
            analyze_tool,
            apply_tool,
            undo_last_operation,
            get_operation_history,
            undo_history_file,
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
            get_pending_conversion_queue,
            discard_pending_conversion_queue,
            resume_pending_conversion,
            preview_conversion_destination,
            cancel_operation,
            set_operation_paused,
            frontend_ready,
            startup_paths,
            schedule_shutdown,
            cancel_shutdown,
            context_menu_status,
            set_context_menu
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

    #[test]
    fn watch_path_keys_ignore_windows_case_and_slash_style() {
        assert_eq!(
            watch_path_key(Path::new("C:/Music/Album/Track.MP3")),
            watch_path_key(Path::new("c:\\music\\album\\track.mp3"))
        );
    }

    #[test]
    fn native_watcher_reports_a_new_file_in_the_folder() {
        let temp = tempfile::tempdir().unwrap();
        let (sender, receiver) = mpsc::channel();
        let mut watcher = notify::recommended_watcher(move |result| {
            let _ = sender.send(result);
        })
        .unwrap();
        watcher
            .watch(temp.path(), RecursiveMode::Recursive)
            .unwrap();
        let audio = temp.path().join("new-track.mp3");
        make_mp3(&audio);

        let deadline = Instant::now() + Duration::from_secs(5);
        let mut found = false;
        while Instant::now() < deadline {
            let timeout = deadline.saturating_duration_since(Instant::now());
            let Ok(Ok(event)) = receiver.recv_timeout(timeout) else {
                break;
            };
            if event.paths.iter().any(|path| path == &audio) {
                found = true;
                break;
            }
        }
        assert!(found, "watcher should report the created audio file");
    }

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
    fn keeps_only_existing_path_arguments() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("song.mp3");
        std::fs::write(&file, b"x").unwrap();
        let missing = temp.path().join("missing.mp3");
        let args = vec![
            "--flag".to_owned(),
            file.to_string_lossy().into_owned(),
            missing.to_string_lossy().into_owned(),
            "   ".to_owned(),
        ];
        assert_eq!(
            existing_path_args(args),
            vec![file.to_string_lossy().into_owned()]
        );
    }

    #[test]
    fn builds_windows_shutdown_arguments() {
        assert_eq!(shutdown_args(60), vec!["/s", "/t", "60"]);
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
            false,
            &mut used,
        )
        .unwrap();
        let second_destination = conversion_destination(
            &second,
            &output,
            OutputFormat::Opus,
            DEFAULT_TEMPLATE,
            true,
            false,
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
            false,
            &mut HashSet::new(),
        )
        .unwrap();
        let name = destination.file_name().unwrap().to_string_lossy();
        assert!(!name.contains("spotdown"));
        assert!(name.contains("Flames of Fortune.opus"));
    }

    #[test]
    fn conversion_destination_can_keep_original_stem() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("03 - Mi canción_spotdown.org.mp3");
        make_mp3(&source);
        let destination = conversion_destination(
            &source,
            temp.path(),
            OutputFormat::Opus,
            "{original}",
            false,
            false,
            &mut HashSet::new(),
        )
        .unwrap();
        assert_eq!(
            destination.file_name().unwrap().to_string_lossy(),
            "03 - Mi canción_spotdown.org.opus"
        );
    }

    #[test]
    fn sync_only_new_keeps_an_existing_output_destination() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("Track.mp3");
        let destination = temp.path().join("Track.opus");
        make_mp3(&source);
        std::fs::write(&destination, b"existing device copy").unwrap();
        let planned = conversion_destination(
            &source,
            temp.path(),
            OutputFormat::Opus,
            "{original}",
            false,
            true,
            &mut HashSet::new(),
        )
        .unwrap();
        assert_eq!(planned, destination);
        assert_eq!(std::fs::read(destination).unwrap(), b"existing device copy");
    }

    #[test]
    fn output_structure_is_preserved_only_when_enabled() {
        let temp = tempfile::tempdir().unwrap();
        let source_root = temp.path().join("source");
        let source = source_root.join("album").join("disc 1").join("song.flac");
        let output_root = temp.path().join("output");
        let sources = vec![
            source.clone(),
            source_root
                .join("album")
                .join("disc 1")
                .join("another.flac"),
        ];
        let inferred = inferred_source_root(&sources);
        let flat = conversion_output_directory(
            &source,
            &output_root,
            false,
            false,
            &[],
            inferred.as_deref(),
        );
        assert_eq!(flat, output_root);
        let preserved = conversion_output_directory(
            &source,
            &output_root,
            false,
            true,
            &[],
            inferred.as_deref(),
        );
        assert_eq!(preserved, output_root);
    }

    #[test]
    fn selected_source_directory_defines_preserved_structure_root() {
        let temp = tempfile::tempdir().unwrap();
        let source_root = temp.path().join("library");
        let selected_root = source_root.join("artist");
        let source = selected_root.join("album").join("track.flac");
        let output_root = temp.path().join("output");
        let preserved = conversion_output_directory(
            &source,
            &output_root,
            false,
            true,
            std::slice::from_ref(&selected_root),
            Some(&source_root),
        );
        assert_eq!(preserved, output_root.join("album"));
    }
}
