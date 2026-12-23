use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::{CoreError, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReportFormat {
    Json,
    Csv,
    Html,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReportResult {
    pub path: PathBuf,
    pub records: usize,
    pub planned: bool,
}

pub fn write_report<T: Serialize>(
    path: &Path,
    rows: &[T],
    format: ReportFormat,
    dry_run: bool,
) -> Result<ReportResult> {
    let content = match format {
        ReportFormat::Json => serde_json::to_string_pretty(rows).map_err(|error| {
            CoreError::InvalidInput(format!("No se pudo serializar el informe: {error}"))
        })?,
        ReportFormat::Csv => to_csv(rows)?,
        ReportFormat::Html => to_html(rows)?,
    };
    if !dry_run {
        if let Some(parent) = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            std::fs::create_dir_all(parent).map_err(|error| {
                CoreError::InvalidInput(format!(
                    "No se pudo crear la carpeta del informe {}: {error}",
                    parent.display()
                ))
            })?;
        }
        std::fs::write(path, content).map_err(|error| {
            CoreError::InvalidInput(format!(
                "No se pudo escribir el informe {}: {error}",
                path.display()
            ))
        })?;
    }
    Ok(ReportResult {
        path: path.to_path_buf(),
        records: rows.len(),
        planned: dry_run,
    })
}

fn to_html<T: Serialize>(rows: &[T]) -> Result<String> {
    let value = serde_json::to_value(rows).map_err(|error| {
        CoreError::InvalidInput(format!("No se pudo serializar el informe: {error}"))
    })?;
    let rows = value.as_array().ok_or_else(|| {
        CoreError::InvalidInput("El informe HTML debe ser una lista de objetos.".to_owned())
    })?;
    let mut headers = Vec::<String>::new();
    for row in rows {
        let object = row.as_object().ok_or_else(|| {
            CoreError::InvalidInput("Cada fila HTML debe ser un objeto.".to_owned())
        })?;
        for key in object.keys() {
            if !headers.contains(key) {
                headers.push(key.clone());
            }
        }
    }
    let total_bytes = rows
        .iter()
        .filter_map(|row| row.get("after")?.as_str()?.parse::<u64>().ok())
        .sum::<u64>();
    let library_summary = rows
        .iter()
        .find(|row| row.get("record_type").and_then(serde_json::Value::as_str) == Some("summary"));
    let record_count = library_summary
        .and_then(|row| row.get("track_count"))
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(rows.len() as u64);
    let saved_bytes = library_summary
        .and_then(|row| row.get("saved_bytes"))
        .and_then(serde_json::Value::as_i64);
    let mut output = String::from(
        "<!doctype html><html lang=\"es\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>Informe de OpusMate</title><style>body{margin:0;padding:32px;background:#f4f1ec;color:#26211e;font:14px/1.5 system-ui,sans-serif}main{max-width:1200px;margin:auto}h1{font-size:28px}p{color:#625a52}.table-wrap{overflow:auto;background:white;border:1px solid #ddd6cf;border-radius:12px}table{width:100%;border-collapse:collapse}th,td{text-align:left;padding:10px 12px;border-bottom:1px solid #eee;vertical-align:top}th{position:sticky;top:0;background:#f8f5f0;color:#625a52}td{overflow-wrap:anywhere}code{font:12px ui-monospace,monospace}</style></head><body><main><h1>Informe de OpusMate</h1><p>",
    );
    if library_summary.is_some() {
        output.push_str(&format!("{record_count} pistas"));
        if let Some(saved) = saved_bytes {
            output.push_str(&format!(" · {} bytes netos ahorrados", saved.max(0)));
        }
    } else {
        output.push_str(&format!("{} archivos", rows.len()));
    }
    if library_summary.is_none() && total_bytes > 0 {
        output.push_str(&format!(" · {} bytes registrados", total_bytes));
    }
    output.push_str("</p><div class=\"table-wrap\"><table><thead><tr>");
    for header in &headers {
        output.push_str("<th>");
        output.push_str(&html_escape(header));
        output.push_str("</th>");
    }
    output.push_str("</tr></thead><tbody>");
    for row in rows {
        output.push_str("<tr>");
        for header in &headers {
            output.push_str("<td>");
            if let Some(value) = row.get(header) {
                let text = match value {
                    serde_json::Value::String(text) => text.clone(),
                    serde_json::Value::Null => String::new(),
                    _ => value.to_string(),
                };
                output.push_str(&html_escape(&text));
            }
            output.push_str("</td>");
        }
        output.push_str("</tr>");
    }
    output.push_str("</tbody></table></div></main></body></html>");
    Ok(output)
}

fn html_escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn to_csv<T: Serialize>(rows: &[T]) -> Result<String> {
    let value = serde_json::to_value(rows).map_err(|error| {
        CoreError::InvalidInput(format!("No se pudo serializar el informe: {error}"))
    })?;
    let Some(rows) = value.as_array() else {
        return Err(CoreError::InvalidInput(
            "El informe CSV debe ser una lista de objetos.".to_owned(),
        ));
    };
    let Some(first) = rows.first() else {
        return Ok(String::new());
    };
    let Some(first) = first.as_object() else {
        return Err(CoreError::InvalidInput(
            "Cada fila CSV debe ser un objeto.".to_owned(),
        ));
    };
    let headers: Vec<_> = first.keys().collect();
    let mut output = headers
        .iter()
        .map(|header| csv_cell(header))
        .collect::<Vec<_>>()
        .join(",");
    output.push('\n');
    for row in rows {
        let Some(object) = row.as_object() else {
            return Err(CoreError::InvalidInput(
                "Cada fila CSV debe ser un objeto.".to_owned(),
            ));
        };
        output.push_str(
            &headers
                .iter()
                .map(|header| {
                    let value = object.get(*header).unwrap_or(&serde_json::Value::Null);
                    csv_cell(&csv_value(value))
                })
                .collect::<Vec<_>>()
                .join(","),
        );
        output.push('\n');
    }
    Ok(output)
}

fn csv_value(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::Null => String::new(),
        serde_json::Value::String(value) => value.clone(),
        _ => value.to_string(),
    }
}

fn csv_cell(value: &str) -> String {
    if value.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Serialize;

    #[derive(Serialize)]
    struct Row {
        name: String,
        count: usize,
    }

    #[test]
    fn writes_escaped_csv_and_json_reports() {
        let temp = tempfile::tempdir().unwrap();
        let rows = [Row {
            name: "Artist, \"A\"".to_owned(),
            count: 2,
        }];
        let csv = temp.path().join("report.csv");
        write_report(&csv, &rows, ReportFormat::Csv, false).unwrap();
        assert_eq!(
            std::fs::read_to_string(csv).unwrap(),
            "count,name\n2,\"Artist, \"\"A\"\"\"\n"
        );
        let json = temp.path().join("report.json");
        write_report(&json, &rows, ReportFormat::Json, false).unwrap();
        assert!(
            std::fs::read_to_string(json)
                .unwrap()
                .contains("\"count\": 2")
        );
    }

    #[test]
    fn dry_run_does_not_create_report_or_parent_folder() {
        let temp = tempfile::tempdir().unwrap();
        let output = temp.path().join("not-created").join("report.csv");
        let result = write_report::<u8>(&output, &[], ReportFormat::Csv, true).unwrap();
        assert!(result.planned);
        assert!(!output.parent().unwrap().exists());
    }

    #[test]
    fn writes_a_self_contained_html_report_with_escaped_cells_and_summary() {
        let temp = tempfile::tempdir().unwrap();
        let rows = [Row {
            name: "<script>alert('x')</script>".to_owned(),
            count: 2048,
        }];
        let output = temp.path().join("report.html");
        write_report(&output, &rows, ReportFormat::Html, false).unwrap();
        let html = std::fs::read_to_string(output).unwrap();
        assert!(html.contains("1 archivos"));
        assert!(html.contains("&lt;script&gt;"));
        assert!(!html.contains("<script>"));
        assert!(html.contains("2048"));
    }
}
