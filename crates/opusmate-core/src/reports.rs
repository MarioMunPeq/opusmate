use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::{CoreError, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReportFormat {
    Json,
    Csv,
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
}
