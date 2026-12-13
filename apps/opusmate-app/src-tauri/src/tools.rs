use std::path::{Path, PathBuf};
use std::time::Duration;

use opusmate_core::audio_analysis::{analyze_audio, compare_audio_files, detect_fake_lossless};
use opusmate_core::backup::{Backup, create_backup_with_progress, restore_backup};
use opusmate_core::bitrate::{BitrateChoice, resolve_bitrate};
use opusmate_core::compare::Comparison;
use opusmate_core::convert::{ConversionOptions, convert_file};
use opusmate_core::covers::{
    embed_cover, extract_cover, fetch_cover, find_missing_covers_with_progress, remove_covers,
    resize_cover,
};
use opusmate_core::cue::{CueSplitOptions, load_cue, split_cue};
use opusmate_core::duplicates::{DuplicateMode, find_duplicates_with_progress, move_duplicate};
use opusmate_core::formats::{AudioFormat, OutputFormat};
use opusmate_core::metadata::{
    TextRules, find_incomplete_with_progress, normalize_tags_with_progress, parse_filename,
    rename_from_tags_with_progress,
};
use opusmate_core::metatags::{TagUpdates, first_value, read_tag_snapshot, read_tags, write_tags};
use opusmate_core::naming::sanitize_filename;
use opusmate_core::organize::{OrganizeOptions, organize_files_with_progress};
use opusmate_core::playlist::{build_m3u, write_m3u};
use opusmate_core::r128::{apply_opus_gain, gain_for_target_lufs};
use opusmate_core::reports::{ReportFormat, write_report};
use opusmate_core::watermarks::{WatermarkRules, clean_text, detect_watermarks_with_progress};
use opusmate_core::{CoreError, Result};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolChange {
    pub id: String,
    pub path: String,
    pub field: String,
    pub before: String,
    pub after: String,
    pub detail: String,
    pub selected: bool,
    /// Ruta absoluta de destino cuando `after` solo muestra el nombre.
    #[serde(default)]
    pub target: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ToolAnalysis {
    pub operation: String,
    pub summary: String,
    pub rows: Vec<ToolChange>,
    pub detail: Value,
}

#[derive(Default)]
pub struct ToolUndo {
    backup: Option<Backup>,
    created: Vec<PathBuf>,
}

impl ToolUndo {
    pub fn is_empty(&self) -> bool {
        self.backup.is_none() && self.created.is_empty()
    }

    pub fn from_created(paths: Vec<PathBuf>) -> Self {
        Self {
            backup: None,
            created: paths,
        }
    }
}

pub struct ToolApplyFailure {
    pub message: String,
    pub undo: ToolUndo,
}

pub fn analyze_with_progress(
    operation: &str,
    paths: &[PathBuf],
    options: &Value,
    progress: &dyn opusmate_core::progress::ProgressSink,
) -> Result<ToolAnalysis> {
    progress.stage("Preparando análisis…");
    match operation {
        "compare" => analyze_compare(paths, options),
        "watermarks" => analyze_watermarks(paths, options, progress),
        "metadata-normalize" => analyze_metadata_normalize(paths, options, progress),
        "metadata-incomplete" => analyze_metadata_incomplete(paths, options, progress),
        "metadata-prune" => analyze_metadata_prune(paths, options, progress),
        "metadata-autofill" => analyze_metadata_autofill(paths, options, progress),
        "metadata-rename" => analyze_metadata_rename(paths, options, progress),
        "metadata-edit" => analyze_metadata_edit(paths, options, progress),
        "duplicates" => analyze_duplicates(paths, options, progress),
        "covers-missing" => analyze_missing_covers(paths, progress),
        "covers-remove" | "covers-extract" | "covers-fetch" | "covers-embed" => {
            analyze_cover_operation(operation, paths, progress)
        }
        "covers-resize" => analyze_cover_resize(options),
        "organize" => analyze_organize(paths, options, progress),
        "playlist" => analyze_playlist(paths, options),
        "cue" => analyze_cue(options),
        "corrupt" => analyze_corrupt(paths, options, progress),
        "fake-lossless" => analyze_fake_lossless(paths, options, progress),
        "normalize-r128" => analyze_r128(paths, options, progress),
        "convert" => analyze_convert(paths, options),
        "report" => analyze_report(paths, options, progress),
        _ => Err(CoreError::InvalidInput(format!(
            "Herramienta no compatible: {operation}."
        ))),
    }
}

pub fn apply_with_progress(
    operation: &str,
    accepted: &[ToolChange],
    options: &Value,
    progress: &dyn opusmate_core::progress::ProgressSink,
) -> std::result::Result<(Value, ToolUndo), ToolApplyFailure> {
    let selected = accepted
        .iter()
        .filter(|change| change.selected)
        .cloned()
        .collect::<Vec<_>>();
    if selected.is_empty() {
        return Err(ToolApplyFailure {
            message: "Selecciona al menos un elemento para aplicar.".to_owned(),
            undo: ToolUndo::default(),
        });
    }

    let mut undo = ToolUndo::default();
    if operation_needs_backup(operation) {
        let paths = unique_paths(&selected);
        let destination = option_path(options, "backupDirectory");
        progress.stage("Creando copia de seguridad…");
        match create_backup_with_progress(&paths, destination.as_deref(), operation, progress) {
            Ok(backup) => undo.backup = Some(backup),
            Err(error) => {
                return Err(ToolApplyFailure {
                    message: error.to_string(),
                    undo,
                });
            }
        }
    }

    match apply_inner(operation, &selected, options, &mut undo, progress) {
        Ok(result) => Ok((result, undo)),
        Err(error) => Err(ToolApplyFailure {
            message: error.to_string(),
            undo,
        }),
    }
}

fn ensure_not_cancelled(progress: &dyn opusmate_core::progress::ProgressSink) -> Result<()> {
    if progress.is_cancelled() {
        Err(CoreError::Cancelled)
    } else {
        Ok(())
    }
}

pub fn undo(record: &ToolUndo) -> Result<()> {
    for path in record.created.iter().rev() {
        match std::fs::remove_file(path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                return Err(CoreError::InvalidInput(format!(
                    "No se pudo retirar el resultado {}: {error}",
                    path.display()
                )));
            }
        }
    }
    if let Some(backup) = &record.backup {
        restore_backup(backup, false)?;
    }
    Ok(())
}

fn apply_inner(
    operation: &str,
    changes: &[ToolChange],
    options: &Value,
    undo: &mut ToolUndo,
    progress: &dyn opusmate_core::progress::ProgressSink,
) -> Result<Value> {
    match operation {
        "watermarks" | "metadata-normalize" | "metadata-prune" | "metadata-autofill"
        | "metadata-edit" => apply_tag_changes(changes, undo, progress),
        "metadata-rename" => apply_renames(changes, undo, progress),
        "duplicates" => apply_duplicates(changes, options, undo, progress),
        "covers-remove" => apply_remove_covers(changes, progress),
        "covers-extract" => apply_extract_covers(changes, options, undo, progress),
        "covers-fetch" | "covers-missing" => apply_fetch_covers(changes, options, progress),
        "covers-embed" => apply_embed_covers(changes, options, progress),
        "covers-resize" => apply_resize_cover(options, undo),
        "organize" => apply_organize(changes, options, undo, progress),
        "playlist" => apply_playlist(changes, options, undo),
        "cue" => apply_cue(options, undo),
        "normalize-r128" => apply_r128(changes, progress),
        "convert" => apply_convert(changes, options, undo, progress),
        "report" | "corrupt" => apply_report(changes, options, undo),
        _ => Err(CoreError::InvalidInput(format!(
            "La herramienta «{operation}» no tiene acciones para aplicar."
        ))),
    }
}

fn apply_tag_changes(
    changes: &[ToolChange],
    undo: &mut ToolUndo,
    progress: &dyn opusmate_core::progress::ProgressSink,
) -> Result<Value> {
    let mut updates_by_path = std::collections::BTreeMap::<PathBuf, TagUpdates>::new();
    let mut filename_changes = Vec::new();
    for change in changes {
        if change.field == "nombre de archivo" {
            filename_changes.push(change);
            continue;
        }
        let mut updates = TagUpdates::new();
        updates.insert(
            change.field.clone(),
            (!change.after.is_empty()).then(|| change.after.clone()),
        );
        updates_by_path
            .entry(PathBuf::from(&change.path))
            .or_default()
            .extend(updates);
    }

    let total = updates_by_path.len() + filename_changes.len();
    let mut done = 0;
    let mut updated_files = 0;
    for (path, updates) in updates_by_path {
        ensure_not_cancelled(progress)?;
        progress.update(done, total, &path);
        write_tags(&path, &updates, false)?;
        updated_files += 1;
        done += 1;
    }
    let mut renamed = Vec::new();
    for change in filename_changes {
        let source = PathBuf::from(&change.path);
        ensure_not_cancelled(progress)?;
        progress.update(done, total, &source);
        done += 1;
        let destination = if let Some(target) = &change.target {
            PathBuf::from(target)
        } else {
            let cleaned_name = sanitize_filename(&change.after);
            if cleaned_name.is_empty() {
                continue;
            }
            let filename = match source.extension().and_then(|extension| extension.to_str()) {
                Some(extension) => format!("{cleaned_name}.{extension}"),
                None => cleaned_name,
            };
            source.with_file_name(filename)
        };
        if source == destination {
            continue;
        }
        rename_without_overwrite(&source, &destination)?;
        undo.created.push(destination.clone());
        renamed.push(destination);
    }
    Ok(json!({
        "updatedFiles": updated_files,
        "renamedFiles": renamed.len(),
        "renamed": renamed
    }))
}

fn apply_renames(
    changes: &[ToolChange],
    undo: &mut ToolUndo,
    progress: &dyn opusmate_core::progress::ProgressSink,
) -> Result<Value> {
    let mut renamed = Vec::new();
    let total = changes.len();
    for (done, change) in changes.iter().enumerate() {
        let source = PathBuf::from(&change.path);
        ensure_not_cancelled(progress)?;
        progress.update(done, total, &source);
        let destination = change
            .target
            .as_deref()
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(&change.after));
        if source == destination {
            continue;
        }
        rename_without_overwrite(&source, &destination)?;
        undo.created.push(destination.clone());
        renamed.push(destination);
    }
    Ok(json!({ "renamed": renamed }))
}

fn apply_duplicates(
    changes: &[ToolChange],
    options: &Value,
    undo: &mut ToolUndo,
    progress: &dyn opusmate_core::progress::ProgressSink,
) -> Result<Value> {
    let destination = option_path(options, "destination").ok_or_else(|| {
        CoreError::InvalidInput("Elige la carpeta para los duplicados recuperables.".to_owned())
    })?;
    let mut moved = Vec::new();
    let total = changes.len();
    for (done, change) in changes.iter().enumerate() {
        ensure_not_cancelled(progress)?;
        progress.update(done, total, Path::new(&change.path));
        let result = move_duplicate(Path::new(&change.path), &destination, false, false)?;
        if let Some(path) = result.destination {
            undo.created.push(path.clone());
            moved.push(path);
        }
    }
    Ok(json!({ "moved": moved }))
}

fn apply_remove_covers(
    changes: &[ToolChange],
    progress: &dyn opusmate_core::progress::ProgressSink,
) -> Result<Value> {
    let mut changed = Vec::new();
    let total = changes.len();
    for (done, change) in changes.iter().enumerate() {
        ensure_not_cancelled(progress)?;
        progress.update(done, total, Path::new(&change.path));
        let result = remove_covers(Path::new(&change.path), false)?;
        if result.changed {
            changed.push(result.audio);
        }
    }
    Ok(json!({ "changed": changed }))
}

fn apply_extract_covers(
    changes: &[ToolChange],
    options: &Value,
    undo: &mut ToolUndo,
    progress: &dyn opusmate_core::progress::ProgressSink,
) -> Result<Value> {
    let output = option_path(options, "outputDirectory").ok_or_else(|| {
        CoreError::InvalidInput("Elige la carpeta donde guardar las carátulas.".to_owned())
    })?;
    let mut extracted = Vec::new();
    let total = changes.len();
    for (done, change) in changes.iter().enumerate() {
        let source = PathBuf::from(&change.path);
        ensure_not_cancelled(progress)?;
        progress.update(done, total, &source);
        let name = source
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let destination = output.join(format!("{}.jpg", sanitize_filename(&name)));
        if let Some(result) = extract_cover(&source, &destination, false)? {
            undo.created
                .push(result.image.clone().unwrap_or(destination.clone()));
            extracted.push(result.image.unwrap_or(destination));
        }
    }
    Ok(json!({ "extracted": extracted }))
}

fn apply_fetch_covers(
    changes: &[ToolChange],
    options: &Value,
    progress: &dyn opusmate_core::progress::ProgressSink,
) -> Result<Value> {
    let cache = option_path(options, "cacheDatabase")
        .unwrap_or_else(|| std::env::temp_dir().join("opusmate-cover-cache.sqlite3"));
    let mut fetched = 0;
    let total = changes.len();
    for (done, change) in changes.iter().enumerate() {
        ensure_not_cancelled(progress)?;
        progress.update(done, total, Path::new(&change.path));
        let result = fetch_cover(
            Path::new(&change.path),
            &cache,
            Duration::from_secs(15),
            false,
        )?;
        fetched += usize::from(result.changed);
    }
    Ok(json!({ "fetched": fetched }))
}

fn apply_embed_covers(
    changes: &[ToolChange],
    options: &Value,
    progress: &dyn opusmate_core::progress::ProgressSink,
) -> Result<Value> {
    let image = option_path(options, "image").ok_or_else(|| {
        CoreError::InvalidInput("Elige la imagen que quieres insertar como carátula.".to_owned())
    })?;
    let mut changed = 0;
    let total = changes.len();
    for (done, change) in changes.iter().enumerate() {
        ensure_not_cancelled(progress)?;
        progress.update(done, total, Path::new(&change.path));
        changed += usize::from(embed_cover(Path::new(&change.path), &image, false)?.changed);
    }
    Ok(json!({ "changed": changed }))
}

fn apply_resize_cover(options: &Value, undo: &mut ToolUndo) -> Result<Value> {
    let source = option_path(options, "image")
        .ok_or_else(|| CoreError::InvalidInput("Elige una imagen de carátula.".to_owned()))?;
    let destination = option_path(options, "output").ok_or_else(|| {
        CoreError::InvalidInput("Elige la ruta de salida de la carátula.".to_owned())
    })?;
    let max_dimension = options
        .get("maxDimension")
        .and_then(Value::as_u64)
        .unwrap_or(1000) as u32;
    let quality = options.get("quality").and_then(Value::as_u64).unwrap_or(90) as u8;
    if destination.exists() {
        return Err(CoreError::InvalidInput(format!(
            "Ya existe la imagen de salida: {}",
            destination.display()
        )));
    }
    resize_cover(
        &source,
        &destination,
        max_dimension,
        max_dimension,
        quality,
        false,
    )?;
    undo.created.push(destination.clone());
    Ok(json!({ "output": destination }))
}

fn apply_organize(
    changes: &[ToolChange],
    options: &Value,
    undo: &mut ToolUndo,
    progress: &dyn opusmate_core::progress::ProgressSink,
) -> Result<Value> {
    let paths = changes
        .iter()
        .map(|change| PathBuf::from(&change.path))
        .collect();
    let destination = option_path(options, "destination").ok_or_else(|| {
        CoreError::InvalidInput("Elige la carpeta de destino para organizar.".to_owned())
    })?;
    progress.stage("Organizando archivos…");
    let results = organize_files_with_progress(
        &OrganizeOptions {
            paths,
            destination,
            template: option_text(options, "template", "{artist}/{album}/{track} - {title}"),
            move_files: option_bool(options, "moveFiles", false),
            dry_run: false,
        },
        progress,
    );
    ensure_not_cancelled(progress)?;
    for result in &results {
        if result.error.is_none()
            && let Some(path) = &result.destination
            && path.exists()
        {
            undo.created.push(path.clone());
        }
    }
    Ok(json!({
        "results": results.iter().map(|result| json!({
            "source": result.source,
            "destination": result.destination,
            "moved": result.moved,
            "error": result.error
        })).collect::<Vec<_>>()
    }))
}

fn apply_playlist(changes: &[ToolChange], options: &Value, undo: &mut ToolUndo) -> Result<Value> {
    let output = option_path(options, "output")
        .ok_or_else(|| CoreError::InvalidInput("Indica dónde guardar la lista M3U.".to_owned()))?;
    let paths = changes
        .iter()
        .map(|change| PathBuf::from(&change.path))
        .collect::<Vec<_>>();
    if output.exists() {
        return Err(CoreError::InvalidInput(format!(
            "Ya existe una lista en {}. Cambia la ruta para no sobrescribirla.",
            output.display()
        )));
    }
    let result = write_m3u(
        &paths,
        &output,
        option_path(options, "baseDirectory").as_deref(),
        false,
    )?;
    undo.created.push(result.clone());
    Ok(json!({ "output": result }))
}

fn apply_cue(options: &Value, undo: &mut ToolUndo) -> Result<Value> {
    let cue_path = option_path(options, "cuePath")
        .ok_or_else(|| CoreError::InvalidInput("Elige un archivo CUE.".to_owned()))?;
    let bitrate = options
        .get("bitrate")
        .and_then(Value::as_u64)
        .unwrap_or(128) as u16;
    let results = split_cue(&CueSplitOptions {
        cue_path,
        output_dir: option_path(options, "outputDirectory"),
        image_path: option_path(options, "image"),
        cover_path: None,
        template: option_text(options, "template", "{track:02} - {title}"),
        bitrate_kbps: bitrate,
        ffmpeg: option_path(options, "ffmpeg").unwrap_or_else(|| PathBuf::from("ffmpeg")),
        dry_run: false,
    })?;
    undo.created.extend(
        results
            .iter()
            .filter(|result| result.status == opusmate_core::cue::CueSplitStatus::Split)
            .map(|result| result.destination.clone()),
    );
    to_value(results)
}

fn apply_r128(
    changes: &[ToolChange],
    progress: &dyn opusmate_core::progress::ProgressSink,
) -> Result<Value> {
    let mut updated = 0;
    let total = changes.len();
    for (done, change) in changes.iter().enumerate() {
        ensure_not_cancelled(progress)?;
        progress.update(done, total, Path::new(&change.path));
        let gain = change
            .after
            .trim_end_matches(" dB")
            .parse::<f64>()
            .map_err(|error| {
                CoreError::InvalidInput(format!("Ganancia R128 no válida: {error}"))
            })?;
        let result = apply_opus_gain(Path::new(&change.path), gain, false)?;
        updated += usize::from(result.previous_gain_db != result.gain_db);
    }
    Ok(json!({ "updated": updated }))
}

fn apply_convert(
    changes: &[ToolChange],
    options: &Value,
    undo: &mut ToolUndo,
    progress: &dyn opusmate_core::progress::ProgressSink,
) -> Result<Value> {
    let format = output_format(&option_text(options, "format", "opus"))?;
    let quality = bitrate_choice(options)?;
    resolve_bitrate(quality)?;
    let ffmpeg = option_path(options, "ffmpeg").unwrap_or_else(|| PathBuf::from("ffmpeg"));
    let mut results = Vec::new();
    let total = changes.len();
    for (done, change) in changes.iter().enumerate() {
        let source = PathBuf::from(&change.path);
        ensure_not_cancelled(progress)?;
        progress.update(done, total, &source);
        let destination = change
            .target
            .as_deref()
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(&change.after));
        if destination.exists() {
            return Err(CoreError::InvalidInput(format!(
                "Ya existe el archivo de salida: {}",
                destination.display()
            )));
        }
        let result = convert_file(&ConversionOptions {
            source: source.clone(),
            destination: destination.clone(),
            format,
            quality,
            source_kbps: None,
            source_is_lossless: AudioFormat::from_path(&source)
                .is_some_and(AudioFormat::is_lossless),
            copy_covers: true,
            clean_tags: true,
            normalize: format == OutputFormat::Opus,
            target_lufs: options
                .get("targetLufs")
                .and_then(Value::as_f64)
                .unwrap_or(-18.0) as f32,
            ffmpeg: ffmpeg.clone(),
            dry_run: false,
        })?;
        if result.destination.exists() {
            undo.created.push(result.destination.clone());
        }
        results.push(result);
    }
    to_value(results)
}

fn apply_report(changes: &[ToolChange], options: &Value, undo: &mut ToolUndo) -> Result<Value> {
    let output = option_path(options, "output")
        .ok_or_else(|| CoreError::InvalidInput("Indica la ruta del informe.".to_owned()))?;
    let format = match option_text(options, "format", "json").as_str() {
        "csv" => ReportFormat::Csv,
        _ => ReportFormat::Json,
    };
    if output.exists() {
        return Err(CoreError::InvalidInput(format!(
            "Ya existe un informe en {}. Cambia la ruta para no sobrescribirlo.",
            output.display()
        )));
    }
    let result = write_report(&output, changes, format, false)?;
    undo.created.push(result.path.clone());
    Ok(json!({ "output": result.path, "records": result.records }))
}

fn bitrate_choice(options: &Value) -> Result<BitrateChoice> {
    if option_text(options, "quality", "128") == "auto" {
        return Ok(BitrateChoice::Auto);
    }
    let bitrate = option_text(options, "quality", "128")
        .parse::<u16>()
        .map_err(|error| CoreError::InvalidInput(format!("Bitrate no válido: {error}")))?;
    Ok(BitrateChoice::Custom(bitrate))
}

fn operation_needs_backup(operation: &str) -> bool {
    matches!(
        operation,
        "watermarks"
            | "metadata-normalize"
            | "metadata-prune"
            | "metadata-autofill"
            | "metadata-edit"
            | "metadata-rename"
            | "duplicates"
            | "covers-remove"
            | "covers-fetch"
            | "covers-missing"
            | "covers-embed"
            | "organize"
            | "normalize-r128"
    )
}

fn unique_paths(changes: &[ToolChange]) -> Vec<PathBuf> {
    let mut paths = changes
        .iter()
        .map(|change| PathBuf::from(&change.path))
        .collect::<Vec<_>>();
    paths.sort();
    paths.dedup();
    paths
}

fn rename_without_overwrite(source: &Path, destination: &Path) -> Result<()> {
    if destination.exists() {
        return Err(CoreError::InvalidInput(format!(
            "Ya existe el destino {}. Elige otra plantilla o resuelve la colisión.",
            destination.display()
        )));
    }
    std::fs::rename(source, destination).map_err(|error| {
        CoreError::InvalidInput(format!(
            "No se pudo renombrar {} a {}: {error}",
            source.display(),
            destination.display()
        ))
    })
}

fn analyze_compare(paths: &[PathBuf], options: &Value) -> Result<ToolAnalysis> {
    let original = option_path(options, "original").or_else(|| paths.first().cloned());
    let converted = option_path(options, "converted").or_else(|| paths.get(1).cloned());
    let (Some(original), Some(converted)) = (original, converted) else {
        return Err(CoreError::InvalidInput(
            "Selecciona un original y su conversión para comparar.".to_owned(),
        ));
    };
    let ffmpeg = option_path(options, "ffmpeg");
    let comparison = compare_audio_files(&original, &converted, ffmpeg.as_deref())?;
    let summary = comparison_summary(&comparison);
    Ok(ToolAnalysis {
        operation: "compare".to_owned(),
        summary,
        rows: vec![
            change(
                "original",
                &original,
                "archivo",
                "",
                &format_size(comparison.original_bytes),
                "Archivo original",
                false,
            ),
            change(
                "converted",
                &converted,
                "archivo",
                "",
                &format_size(comparison.converted_bytes),
                "Archivo convertido",
                false,
            ),
        ],
        detail: to_value(comparison)?,
    })
}

fn analyze_watermarks(
    paths: &[PathBuf],
    options: &Value,
    progress: &dyn opusmate_core::progress::ProgressSink,
) -> Result<ToolAnalysis> {
    let rules = option_path(options, "rules")
        .map(|path| WatermarkRules::from_file(&path))
        .transpose()?
        .unwrap_or_default();
    let include_filenames = option_bool(options, "includeFilenames", true);
    progress.stage("Leyendo etiquetas…");
    let hits = detect_watermarks_with_progress(paths, &rules, include_filenames, progress)?;
    let mut used = std::collections::HashSet::new();
    let mut rows = Vec::with_capacity(hits.len());
    let mut renamed = 0;
    let mut suffixed = 0;
    for (index, hit) in hits.into_iter().enumerate() {
        if hit.field == "nombre de archivo" {
            let before = hit
                .path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            let cleaned = clean_text(&hit.text, &rules)?;
            let (destination, collision) = planned_filename(&hit.path, &cleaned, &mut used);
            let after = destination
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            if after != before {
                renamed += 1;
                if collision {
                    suffixed += 1;
                }
            }
            let detail = if collision {
                "Ya existe ese nombre: se añadirá un sufijo seguro para no sobrescribir."
            } else {
                "Se renombrará el archivo con el nombre limpio."
            };
            let mut row = change(
                &index.to_string(),
                &hit.path,
                &hit.field,
                &before,
                &after,
                detail,
                true,
            );
            row.target = Some(opusmate_core::paths::to_display(&destination));
            rows.push(row);
        } else {
            let repeated = hit.reason.starts_with("repetido");
            let after = if repeated {
                String::new()
            } else {
                clean_text(&hit.text, &rules)?
            };
            let detail = if repeated {
                "Se eliminará el texto repetido en este campo libre."
            } else {
                hit.reason.as_str()
            };
            rows.push(change(
                &index.to_string(),
                &hit.path,
                &hit.field,
                &hit.text,
                &after,
                detail,
                true,
            ));
        }
    }
    let summary = if suffixed > 0 {
        format!(
            "{} marca(s) detectada(s); {renamed} nombre(s) se limpiarán y {suffixed} recibirán un sufijo para evitar colisiones.",
            rows.len()
        )
    } else {
        format!(
            "{} marca(s) detectada(s); {renamed} nombre(s) de archivo se limpiarán.",
            rows.len()
        )
    };
    Ok(ToolAnalysis {
        operation: "watermarks".to_owned(),
        summary,
        rows,
        detail: Value::Null,
    })
}

/// Calcula un destino de renombrado sin sobrescribir ni repetir nombres ya
/// reservados en la misma vista previa. Devuelve si fue necesario añadir sufijo.
fn planned_filename(
    source: &Path,
    cleaned_stem: &str,
    used: &mut std::collections::HashSet<String>,
) -> (PathBuf, bool) {
    let extension = source
        .extension()
        .map(|extension| extension.to_string_lossy().into_owned())
        .unwrap_or_default();
    let base = sanitize_filename(cleaned_stem);
    let base = if base.is_empty() {
        source
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    } else {
        base
    };
    let mut suffix = 2;
    let mut candidate = base.clone();
    loop {
        let filename = if extension.is_empty() {
            candidate.clone()
        } else {
            format!("{candidate}.{extension}")
        };
        let destination = source.with_file_name(&filename);
        let key = destination.to_string_lossy().to_lowercase();
        if !destination.exists() && used.insert(key) {
            return (destination, suffix > 2);
        }
        candidate = format!("{base} ({suffix})");
        suffix += 1;
    }
}

fn analyze_metadata_normalize(
    paths: &[PathBuf],
    options: &Value,
    progress: &dyn opusmate_core::progress::ProgressSink,
) -> Result<ToolAnalysis> {
    let rules = text_rules(options)?;
    let fields = option_strings(options, "fields", &["title", "artist", "album", "genre"]);
    progress.stage("Leyendo etiquetas…");
    let changes = normalize_tags_with_progress(paths, &fields, &rules, true, progress)?;
    let rows = changes
        .into_iter()
        .enumerate()
        .map(|(index, item)| {
            change(
                &index.to_string(),
                &item.path,
                &item.field,
                &item.before,
                &item.after,
                "Normalizar texto",
                true,
            )
        })
        .collect::<Vec<_>>();
    Ok(ToolAnalysis {
        operation: "metadata-normalize".to_owned(),
        summary: format!("{} cambio(s) de metadatos.", rows.len()),
        rows,
        detail: Value::Null,
    })
}

fn analyze_metadata_incomplete(
    paths: &[PathBuf],
    options: &Value,
    progress: &dyn opusmate_core::progress::ProgressSink,
) -> Result<ToolAnalysis> {
    let required = option_strings(options, "fields", &["artist", "title", "album"]);
    progress.stage("Leyendo etiquetas…");
    let incomplete = find_incomplete_with_progress(paths, &required, progress)?;
    let rows = incomplete
        .into_iter()
        .flat_map(|entry| {
            entry
                .missing_fields
                .into_iter()
                .enumerate()
                .map(move |(index, field)| {
                    change(
                        &format!("{}-{index}", entry.path.display()),
                        &entry.path,
                        &field,
                        "",
                        "",
                        "Falta este campo",
                        false,
                    )
                })
        })
        .collect::<Vec<_>>();
    Ok(ToolAnalysis {
        operation: "metadata-incomplete".to_owned(),
        summary: format!("{} campo(s) incompleto(s).", rows.len()),
        rows,
        detail: Value::Null,
    })
}

fn analyze_metadata_prune(
    paths: &[PathBuf],
    options: &Value,
    progress: &dyn opusmate_core::progress::ProgressSink,
) -> Result<ToolAnalysis> {
    let fields = option_strings(options, "fields", &[]);
    let removable = if fields.is_empty() {
        opusmate_core::metadata::DEFAULT_UNWANTED_FIELDS
            .iter()
            .map(|field| (*field).to_owned())
            .collect::<Vec<_>>()
    } else {
        fields
    };
    progress.stage("Leyendo etiquetas…");
    let mut rows = Vec::new();
    for (path_index, path) in paths.iter().enumerate() {
        ensure_not_cancelled(progress)?;
        progress.update(path_index, paths.len(), path);
        let tags = read_tags(path)?;
        for field in &removable {
            let before = first_value(&tags, field);
            if !before.is_empty() {
                rows.push(change(
                    &format!("{path_index}-{field}"),
                    path,
                    field,
                    before,
                    "",
                    "Eliminar campo no deseado",
                    true,
                ));
            }
        }
    }
    Ok(ToolAnalysis {
        operation: "metadata-prune".to_owned(),
        summary: format!("{} campo(s) se podrían eliminar.", rows.len()),
        rows,
        detail: Value::Null,
    })
}

fn analyze_metadata_autofill(
    paths: &[PathBuf],
    options: &Value,
    progress: &dyn opusmate_core::progress::ProgressSink,
) -> Result<ToolAnalysis> {
    let template = option_text(options, "template", "{track:02} - {artist} - {title}");
    let overwrite = option_bool(options, "overwrite", false);
    progress.stage("Leyendo etiquetas…");
    let mut rows = Vec::new();
    for (path_index, path) in paths.iter().enumerate() {
        ensure_not_cancelled(progress)?;
        progress.update(path_index, paths.len(), path);
        let stem = path.file_stem().unwrap_or_default().to_string_lossy();
        let parsed = parse_filename(&stem, &template)?;
        let tags = read_tags(path)?;
        for (field, after) in parsed {
            let before = first_value(&tags, &field);
            if (overwrite || before.is_empty()) && before != after {
                rows.push(change(
                    &format!("{path_index}-{field}"),
                    path,
                    &field,
                    before,
                    &after,
                    "Completar desde el nombre",
                    true,
                ));
            }
        }
    }
    Ok(ToolAnalysis {
        operation: "metadata-autofill".to_owned(),
        summary: format!("{} campo(s) se pueden completar.", rows.len()),
        rows,
        detail: Value::Null,
    })
}

fn analyze_metadata_rename(
    paths: &[PathBuf],
    options: &Value,
    progress: &dyn opusmate_core::progress::ProgressSink,
) -> Result<ToolAnalysis> {
    let template = option_text(options, "template", "{artist} - {title}");
    progress.stage("Leyendo etiquetas…");
    let results = rename_from_tags_with_progress(paths, &template, true, progress)?;
    let rows = results
        .into_iter()
        .enumerate()
        .filter(|(_, result)| result.changed || result.error.is_some())
        .map(|(index, result)| {
            let mut row = change(
                &index.to_string(),
                &result.source,
                "nombre",
                &result
                    .source
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy(),
                &result
                    .destination
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy(),
                result
                    .error
                    .as_deref()
                    .unwrap_or("Renombrar según plantilla"),
                result.changed,
            );
            row.target = Some(opusmate_core::paths::to_display(&result.destination));
            row
        })
        .collect::<Vec<_>>();
    Ok(ToolAnalysis {
        operation: "metadata-rename".to_owned(),
        summary: format!(
            "{} archivo(s) cambiarían de nombre.",
            rows.iter().filter(|row| row.selected).count()
        ),
        rows,
        detail: Value::Null,
    })
}

fn analyze_metadata_edit(
    paths: &[PathBuf],
    options: &Value,
    progress: &dyn opusmate_core::progress::ProgressSink,
) -> Result<ToolAnalysis> {
    let field = option_text(options, "field", "artist");
    let after = option_text(options, "value", "");
    if after.is_empty() {
        return Err(CoreError::InvalidInput(
            "Escribe el valor que quieres aplicar al campo.".to_owned(),
        ));
    }
    progress.stage("Leyendo etiquetas…");
    let mut rows = Vec::new();
    for (index, path) in paths.iter().enumerate() {
        ensure_not_cancelled(progress)?;
        progress.update(index, paths.len(), path);
        let tags = read_tags(path)?;
        let before = first_value(&tags, &field);
        if before != after {
            rows.push(change(
                &format!("{index}-{field}"),
                path,
                &field,
                before,
                &after,
                "Editar metadatos",
                true,
            ));
        }
    }
    Ok(ToolAnalysis {
        operation: "metadata-edit".to_owned(),
        summary: format!("{} archivo(s) cambiarían.", rows.len()),
        rows,
        detail: Value::Null,
    })
}

fn analyze_duplicates(
    paths: &[PathBuf],
    options: &Value,
    progress: &dyn opusmate_core::progress::ProgressSink,
) -> Result<ToolAnalysis> {
    let mode = duplicate_mode(&option_text(options, "mode", "hash"))?;
    let tolerance = options
        .get("durationTolerance")
        .and_then(Value::as_f64)
        .unwrap_or(2.0);
    let fpcalc = option_path(options, "fpcalc");
    progress.stage(match mode {
        DuplicateMode::Hash => "Calculando hashes…",
        DuplicateMode::Tags => "Leyendo etiquetas…",
        DuplicateMode::Duration | DuplicateMode::Fingerprint => "Analizando audio…",
        DuplicateMode::Name => "Comparando nombres…",
    });
    let groups =
        find_duplicates_with_progress(paths, mode, tolerance, fpcalc.as_deref(), progress)?;
    let mut rows = Vec::new();
    for (group_index, group) in groups.iter().enumerate() {
        for (path_index, path) in group.paths.iter().enumerate() {
            rows.push(change(
                &format!("{group_index}-{path_index}"),
                path,
                "duplicado",
                &group.key,
                if path_index == 0 {
                    "Conservar"
                } else {
                    "Mover a recuperables"
                },
                "Grupo duplicado",
                path_index > 0,
            ));
        }
    }
    Ok(ToolAnalysis {
        operation: "duplicates".to_owned(),
        summary: format!("{} grupo(s) duplicados.", groups.len()),
        rows,
        detail: json!({ "groups": groups }),
    })
}

fn analyze_missing_covers(
    paths: &[PathBuf],
    progress: &dyn opusmate_core::progress::ProgressSink,
) -> Result<ToolAnalysis> {
    progress.stage("Leyendo carátulas…");
    let missing = find_missing_covers_with_progress(paths, progress)?;
    let rows = missing
        .into_iter()
        .enumerate()
        .map(|(index, item)| {
            change(
                &index.to_string(),
                &item.audio,
                "carátula",
                "Ausente",
                "Buscar en MusicBrainz",
                "No hay carátula embebida",
                true,
            )
        })
        .collect::<Vec<_>>();
    Ok(ToolAnalysis {
        operation: "covers-missing".to_owned(),
        summary: format!("{} pista(s) sin carátula.", rows.len()),
        rows,
        detail: Value::Null,
    })
}

fn analyze_cover_operation(
    operation: &str,
    paths: &[PathBuf],
    progress: &dyn opusmate_core::progress::ProgressSink,
) -> Result<ToolAnalysis> {
    progress.stage("Leyendo carátulas…");
    let mut rows = Vec::new();
    for (index, path) in paths.iter().enumerate() {
        ensure_not_cancelled(progress)?;
        progress.update(index, paths.len(), path);
        let snapshot = read_tag_snapshot(path)?;
        let (before, after, detail) = match operation {
            "covers-remove" if snapshot.has_cover => ("Presente", "Quitar", "Eliminar carátula"),
            "covers-extract" if snapshot.has_cover => {
                ("Presente", "Extraer imagen", "Guardar junto al archivo")
            }
            "covers-fetch" if !snapshot.has_cover => (
                "Ausente",
                "Buscar online",
                "MusicBrainz + Cover Art Archive",
            ),
            "covers-embed" => (
                if snapshot.has_cover {
                    "Carátula presente"
                } else {
                    "Sin carátula"
                },
                "Insertar imagen",
                "Reemplazar o añadir la imagen seleccionada",
            ),
            _ => continue,
        };
        rows.push(change(
            &index.to_string(),
            path,
            "carátula",
            before,
            after,
            detail,
            true,
        ));
    }
    Ok(ToolAnalysis {
        operation: operation.to_owned(),
        summary: format!("{} pista(s) seleccionada(s).", rows.len()),
        rows,
        detail: Value::Null,
    })
}

fn analyze_cover_resize(options: &Value) -> Result<ToolAnalysis> {
    let source = option_path(options, "image")
        .ok_or_else(|| CoreError::InvalidInput("Elige una imagen de carátula.".to_owned()))?;
    let destination = option_path(options, "output")
        .ok_or_else(|| CoreError::InvalidInput("Elige la ruta de salida.".to_owned()))?;
    let dimension = options
        .get("maxDimension")
        .and_then(Value::as_u64)
        .unwrap_or(1000) as u32;
    let quality = options.get("quality").and_then(Value::as_u64).unwrap_or(90) as u8;
    let result = resize_cover(&source, &destination, dimension, dimension, quality, true)?;
    let row = change(
        "resize",
        &source,
        "imagen",
        &format!(
            "{} × {}",
            result.original_dimensions.0, result.original_dimensions.1
        ),
        &format!(
            "{} × {}",
            result.output_dimensions.0, result.output_dimensions.1
        ),
        &format!("Guardar en {}", result.destination.display()),
        true,
    );
    Ok(ToolAnalysis {
        operation: "covers-resize".to_owned(),
        summary: "Redimensionado listo para aplicar.".to_owned(),
        rows: vec![row],
        detail: Value::Null,
    })
}

fn analyze_organize(
    paths: &[PathBuf],
    options: &Value,
    progress: &dyn opusmate_core::progress::ProgressSink,
) -> Result<ToolAnalysis> {
    let destination = option_path(options, "destination").ok_or_else(|| {
        CoreError::InvalidInput("Elige la carpeta de destino para organizar.".to_owned())
    })?;
    let template = option_text(options, "template", "{artist}/{album}/{track} - {title}");
    progress.stage("Leyendo etiquetas…");
    let results = organize_files_with_progress(
        &OrganizeOptions {
            paths: paths.to_vec(),
            destination,
            template,
            move_files: false,
            dry_run: true,
        },
        progress,
    );
    ensure_not_cancelled(progress)?;
    let rows = results
        .into_iter()
        .enumerate()
        .map(|(index, result)| {
            let mut row = change(
                &index.to_string(),
                &result.source,
                "nombre",
                &result
                    .source
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy(),
                &result
                    .destination
                    .as_deref()
                    .and_then(Path::file_name)
                    .unwrap_or_default()
                    .to_string_lossy(),
                result
                    .error
                    .as_deref()
                    .unwrap_or("Organizar por artista y álbum"),
                result.error.is_none(),
            );
            row.target = result
                .destination
                .as_deref()
                .map(opusmate_core::paths::to_display);
            row
        })
        .collect::<Vec<_>>();
    Ok(ToolAnalysis {
        operation: "organize".to_owned(),
        summary: format!("{} destino(s) propuesto(s).", rows.len()),
        rows,
        detail: Value::Null,
    })
}

fn analyze_playlist(paths: &[PathBuf], options: &Value) -> Result<ToolAnalysis> {
    let base = option_path(options, "baseDirectory");
    let content = build_m3u(paths, base.as_deref())?;
    let output = option_path(options, "output").unwrap_or_default();
    Ok(ToolAnalysis {
        operation: "playlist".to_owned(),
        summary: format!("Lista M3U con {} pista(s) lista para guardar.", paths.len()),
        rows: paths
            .iter()
            .enumerate()
            .map(|(index, path)| {
                change(
                    &index.to_string(),
                    path,
                    "playlist",
                    "",
                    &path.file_name().unwrap_or_default().to_string_lossy(),
                    "Pista de la lista",
                    true,
                )
            })
            .collect(),
        detail: json!({ "content": content, "output": output }),
    })
}

fn analyze_cue(options: &Value) -> Result<ToolAnalysis> {
    let path = option_path(options, "cuePath")
        .ok_or_else(|| CoreError::InvalidInput("Elige un archivo CUE.".to_owned()))?;
    let sheet = load_cue(&path)?;
    let rows = sheet
        .tracks
        .iter()
        .map(|track| {
            change(
                &track.number.to_string(),
                &path,
                &format!("Pista {:02}", track.number),
                "",
                &track.title,
                &format!("{} · {:.2} s", track.performer, track.start_seconds()),
                true,
            )
        })
        .collect::<Vec<_>>();
    let track_count = rows.len();
    Ok(ToolAnalysis {
        operation: "cue".to_owned(),
        summary: format!(
            "Álbum «{}»: {track_count} pista(s) detectada(s).",
            sheet.album
        ),
        rows,
        detail: json!({
            "cuePath": path,
            "album": sheet.album,
            "performer": sheet.performer,
            "tracks": track_count
        }),
    })
}

fn analyze_corrupt(
    paths: &[PathBuf],
    options: &Value,
    progress: &dyn opusmate_core::progress::ProgressSink,
) -> Result<ToolAnalysis> {
    let ffmpeg = option_path(options, "ffmpeg");
    progress.stage("Analizando audio…");
    let mut rows = Vec::new();
    for (index, path) in paths.iter().enumerate() {
        ensure_not_cancelled(progress)?;
        progress.update(index, paths.len(), path);
        match analyze_audio(path, ffmpeg.as_deref()) {
            Ok(analysis) => rows.push(change(
                &index.to_string(),
                path,
                "estado",
                "",
                "Legible",
                &format!(
                    "{} s · {} Hz",
                    analysis.duration_seconds, analysis.sample_rate
                ),
                false,
            )),
            Err(error) => rows.push(change(
                &index.to_string(),
                path,
                "estado",
                "",
                "Posible archivo dañado",
                &error.to_string(),
                true,
            )),
        }
    }
    let corrupt = rows.iter().filter(|row| row.selected).count();
    Ok(ToolAnalysis {
        operation: "corrupt".to_owned(),
        summary: format!("{corrupt} archivo(s) no pudieron analizarse."),
        rows,
        detail: Value::Null,
    })
}

fn analyze_fake_lossless(
    paths: &[PathBuf],
    options: &Value,
    progress: &dyn opusmate_core::progress::ProgressSink,
) -> Result<ToolAnalysis> {
    let threshold = options
        .get("thresholdHz")
        .and_then(Value::as_u64)
        .unwrap_or(16_000) as u32;
    let ffmpeg = option_path(options, "ffmpeg");
    progress.stage("Analizando espectro…");
    let mut rows = Vec::new();
    for (index, path) in paths.iter().enumerate() {
        ensure_not_cancelled(progress)?;
        progress.update(index, paths.len(), path);
        let result = detect_fake_lossless(path, threshold, ffmpeg.as_deref())?;
        rows.push(change(
            &index.to_string(),
            path,
            "espectro",
            "",
            if result.suspected {
                "Posible falso lossless"
            } else {
                "Sin indicios"
            },
            &format!(
                "Frecuencia significativa: {:.0} Hz · umbral: {} Hz",
                result.highest_significant_frequency_hz, result.threshold_hz
            ),
            result.suspected,
        ));
    }
    let suspected = rows.iter().filter(|row| row.selected).count();
    Ok(ToolAnalysis {
        operation: "fake-lossless".to_owned(),
        summary: format!("{suspected} posible(s) falso(s) lossless."),
        rows,
        detail: Value::Null,
    })
}

fn analyze_r128(
    paths: &[PathBuf],
    options: &Value,
    progress: &dyn opusmate_core::progress::ProgressSink,
) -> Result<ToolAnalysis> {
    let target = options
        .get("targetLufs")
        .and_then(Value::as_f64)
        .unwrap_or(-18.0);
    progress.stage("Midiendo loudness…");
    let mut rows = Vec::new();
    for (index, path) in paths.iter().enumerate() {
        ensure_not_cancelled(progress)?;
        progress.update(index, paths.len(), path);
        let analysis = analyze_audio(path, option_path(options, "ffmpeg").as_deref())?;
        if let Some(measured) = analysis.integrated_lufs {
            let gain = gain_for_target_lufs(measured, target)?;
            rows.push(change(
                &index.to_string(),
                path,
                "ganancia R128",
                &format!("{measured:.1} LUFS"),
                &format!("{gain:+.1} dB"),
                &format!("Objetivo {target:.1} LUFS"),
                AudioFormat::from_path(path).is_some_and(|format| format == AudioFormat::Opus),
            ));
        }
    }
    Ok(ToolAnalysis {
        operation: "normalize-r128".to_owned(),
        summary: format!("{} archivo(s) con medición LUFS disponible.", rows.len()),
        rows,
        detail: Value::Null,
    })
}

fn analyze_convert(paths: &[PathBuf], options: &Value) -> Result<ToolAnalysis> {
    let format = output_format(&option_text(options, "format", "opus"))?;
    let output = option_path(options, "outputDirectory").unwrap_or_default();
    let quality = option_text(options, "quality", "128");
    let quality = if quality == "auto" {
        BitrateChoice::Auto
    } else {
        BitrateChoice::Custom(quality.parse().map_err(|_| {
            CoreError::InvalidInput("La calidad debe ser un bitrate válido o auto.".to_owned())
        })?)
    };
    let bitrate = resolve_bitrate(quality)?;
    let rows = paths
        .iter()
        .enumerate()
        .map(|(index, path)| {
            let destination = output
                .join(path.file_name().unwrap_or_default())
                .with_extension(format.extension());
            let mut row = change(
                &index.to_string(),
                path,
                "conversión",
                "",
                &destination
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy(),
                &format!("{format:?} · {bitrate} kbps"),
                true,
            );
            row.target = Some(opusmate_core::paths::to_display(&destination));
            row
        })
        .collect::<Vec<_>>();
    Ok(ToolAnalysis {
        operation: "convert".to_owned(),
        summary: format!("{} conversión(es) preparadas.", rows.len()),
        rows,
        detail: json!({ "format": format }),
    })
}

fn analyze_report(
    paths: &[PathBuf],
    options: &Value,
    progress: &dyn opusmate_core::progress::ProgressSink,
) -> Result<ToolAnalysis> {
    progress.stage("Recopilando datos…");
    let rows = paths
        .iter()
        .enumerate()
        .map(|(index, path)| -> Result<ToolChange> {
            ensure_not_cancelled(progress)?;
            progress.update(index, paths.len(), path);
            let metadata = std::fs::metadata(path).map_err(|error| {
                CoreError::InvalidInput(format!(
                    "No se pudo leer el archivo {} para el informe: {error}",
                    path.display()
                ))
            })?;
            Ok(change(
                &index.to_string(),
                path,
                "informe",
                "",
                &metadata.len().to_string(),
                "Metadatos básicos del archivo",
                true,
            ))
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(ToolAnalysis {
        operation: "report".to_owned(),
        summary: format!("Informe preparado para {} archivo(s).", rows.len()),
        rows,
        detail: json!({
            "output": option_text(options, "output", ""),
            "format": option_text(options, "format", "json")
        }),
    })
}

fn text_rules(options: &Value) -> Result<TextRules> {
    option_path(options, "rules")
        .map(|path| TextRules::from_file(&path))
        .transpose()
        .map(|rules| rules.unwrap_or_default())
}

fn duplicate_mode(mode: &str) -> Result<DuplicateMode> {
    match mode {
        "hash" => Ok(DuplicateMode::Hash),
        "name" => Ok(DuplicateMode::Name),
        "tags" => Ok(DuplicateMode::Tags),
        "duration" => Ok(DuplicateMode::Duration),
        "fingerprint" => Ok(DuplicateMode::Fingerprint),
        _ => Err(CoreError::InvalidInput(format!(
            "Modo de duplicados no compatible: {mode}."
        ))),
    }
}

fn output_format(format: &str) -> Result<OutputFormat> {
    match format {
        "opus" => Ok(OutputFormat::Opus),
        "mp3" => Ok(OutputFormat::Mp3),
        "aac" => Ok(OutputFormat::Aac),
        "flac" => Ok(OutputFormat::Flac),
        _ => Err(CoreError::InvalidInput(format!(
            "Formato de salida no válido: {format}."
        ))),
    }
}

fn option_text(options: &Value, key: &str, default: &str) -> String {
    options
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or(default)
        .to_owned()
}

fn option_bool(options: &Value, key: &str, default: bool) -> bool {
    options.get(key).and_then(Value::as_bool).unwrap_or(default)
}

fn option_strings(options: &Value, key: &str, default: &[&str]) -> Vec<String> {
    options
        .get(key)
        .and_then(Value::as_array)
        .map(|values| {
            values
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_else(|| default.iter().map(|value| (*value).to_owned()).collect())
}

fn option_path(options: &Value, key: &str) -> Option<PathBuf> {
    options
        .get(key)
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

fn change(
    id: &str,
    path: &Path,
    field: &str,
    before: &str,
    after: &str,
    detail: &str,
    selected: bool,
) -> ToolChange {
    ToolChange {
        id: id.to_owned(),
        path: opusmate_core::paths::to_display(path),
        field: field.to_owned(),
        before: before.to_owned(),
        after: after.to_owned(),
        detail: detail.to_owned(),
        selected,
        target: None,
    }
}

fn comparison_summary(comparison: &Comparison) -> String {
    match comparison.reduction_percent {
        Some(percent) => format!(
            "{} menos ({percent:.1} %)",
            format_size(comparison.saved_bytes.unsigned_abs())
        ),
        None => "No se pudo calcular el porcentaje de ahorro.".to_owned(),
    }
}

fn format_size(bytes: u64) -> String {
    if bytes < 1000 {
        format!("{bytes} B")
    } else {
        let units = ["kB", "MB", "GB", "TB"];
        let mut size = bytes as f64 / 1000.0;
        let mut unit = 0;
        while size >= 1000.0 && unit < units.len() - 1 {
            size /= 1000.0;
            unit += 1;
        }
        format!("{size:.1} {}", units[unit])
    }
}

fn to_value<T: Serialize>(value: T) -> Result<Value> {
    serde_json::to_value(value).map_err(|error| {
        CoreError::InvalidInput(format!("No se pudo preparar la respuesta: {error}"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    struct TestDirectory(PathBuf);

    impl TestDirectory {
        fn new() -> Self {
            let unique = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let path = std::env::temp_dir().join(format!(
                "opusmate-app-tools-{}-{unique}",
                std::process::id()
            ));
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TestDirectory {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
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
    fn watermark_preview_and_apply_rename_real_download_names() {
        const NAMES: &[&str] = &[
            "A Horse With No Name_spotdown.org (1).mp3",
            "A Horse with No Name_spotdown.org.mp3",
            "Eventually_spotdown.org.mp3",
            "Flames of Fortune_spotdown.org.mp3",
            "Hold Me Now_spotdown.org.mp3",
            "I Lied to You (Radio Edit)_spotdown.org.mp3",
            "Lost In Yesterday_spotdown.org.mp3",
            "New Person, Same Old Mistakes_spotdown.org.mp3",
            "Piece Of Heaven_spotdown.org.mp3",
            "Rocky Road to Dublin_spotdown.org.mp3",
            "Sixteen Tons_spotdown.org.mp3",
            "The Course Of True Love_spotdown.org.mp3",
            "Troubled Waters _ Homesick_spotdown.org.mp3",
        ];
        let directory = TestDirectory::new();
        let mut paths = Vec::new();
        for name in NAMES {
            let path = directory.path().join(name);
            make_mp3(&path);
            paths.push(path);
        }
        let no_progress = opusmate_core::progress::NoProgress;
        let analysis = analyze_with_progress(
            "watermarks",
            &paths,
            &json!({ "includeFilenames": true }),
            &no_progress,
        )
        .unwrap();
        let filename_rows = analysis
            .rows
            .iter()
            .filter(|row| row.field == "nombre de archivo")
            .collect::<Vec<_>>();
        assert_eq!(filename_rows.len(), NAMES.len());
        assert!(
            analysis
                .rows
                .iter()
                .all(|row| !(row.field == "album" && row.detail.starts_with("repetido")))
        );
        assert!(
            filename_rows
                .iter()
                .all(|row| !row.after.is_empty() && !row.before.is_empty())
        );
        assert!(
            filename_rows
                .iter()
                .any(|row| row.after == "Flames of Fortune.mp3")
        );
        assert!(
            filename_rows
                .iter()
                .any(|row| row.after == "A Horse With No Name.mp3")
        );
        // Los dos nombres que limpian a la misma base reciben sufijo seguro.
        assert!(
            filename_rows
                .iter()
                .any(|row| row.after.contains("(2).mp3"))
        );

        let (result, undo_record) = apply_with_progress(
            "watermarks",
            &analysis.rows,
            &json!({ "backupDirectory": directory.path().join("backups") }),
            &no_progress,
        )
        .unwrap_or_else(|failure| panic!("{}", failure.message));
        assert_eq!(result["renamedFiles"], NAMES.len());
        for path in &paths {
            assert!(
                !path.exists(),
                "el nombre con marca no debe quedar: {}",
                path.display()
            );
        }
        assert!(directory.path().join("Flames of Fortune.mp3").exists());
        assert!(directory.path().join("A Horse With No Name.mp3").exists());
        assert!(
            directory
                .path()
                .join("A Horse with No Name (2).mp3")
                .exists()
        );
        undo(&undo_record).unwrap();
    }

    #[test]
    fn playlist_tool_creates_an_output_that_can_be_undone() {
        let directory = TestDirectory::new();
        let audio = directory.path().join("tema.flac");
        let output = directory.path().join("lista.m3u");
        std::fs::write(&audio, b"fixture").unwrap();
        let change = ToolChange {
            id: "track-1".to_owned(),
            path: audio.to_string_lossy().into_owned(),
            field: "playlist".to_owned(),
            before: String::new(),
            after: audio.to_string_lossy().into_owned(),
            detail: "Pista de la lista".to_owned(),
            selected: true,
            target: None,
        };

        let no_progress = opusmate_core::progress::NoProgress;
        let (result, undo_record) = apply_with_progress(
            "playlist",
            &[change],
            &json!({ "output": output }),
            &no_progress,
        )
        .unwrap_or_else(|failure| panic!("{}", failure.message));
        assert!(output.is_file());
        assert_eq!(result["output"], output.to_string_lossy().as_ref());

        undo(&undo_record).unwrap();
        assert!(!output.exists());
        assert!(audio.exists());
    }

    #[test]
    fn report_analysis_surfaces_unreadable_paths() {
        let directory = TestDirectory::new();
        let missing = directory.path().join("missing.flac");
        let error = analyze_with_progress(
            "report",
            &[missing],
            &Value::Null,
            &opusmate_core::progress::NoProgress,
        )
        .unwrap_err();
        assert!(error.to_string().contains("No se pudo leer el archivo"));
    }
}
