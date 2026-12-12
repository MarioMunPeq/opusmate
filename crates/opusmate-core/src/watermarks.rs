use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

use regex::{Regex, RegexBuilder};
use serde::Deserialize;

use crate::metatags::{TagUpdates, read_tags, write_tags};
use crate::naming::sanitize_filename;
use crate::progress::{NoProgress, ProgressSink};
use crate::{CoreError, Result};

const DEFAULT_PATTERNS: &[&str] = &[
    r"https?://\S+",
    r"\bwww\.\S+",
    r"\b(?:[a-z0-9-]+\.)+(?:com|net|org|io|me|co|xyz|info|biz|tv|fm|to|cc|link|site|online|app|dev|ru|es|mx|ar|cl|pe|us|uk|de|fr|it|nl|pl|br|pt)\b(?:/\S*)?",
    r"\bdownloaded\s+(?:from|at|via|by)\b[^.;\n]*",
    r"\bripped\s+by\b[^.;\n]*",
    r"\bfree\s+download\b[^.;\n]*",
    r"\b(?:mp3|music)\s+download\b[^.;\n]*",
    r"\b(?:converted|encoded)\s+(?:by|with|using)\b[^.;\n]*",
    r"\b(?:spotdown|spotdownloader|y2mate|ytmp3|mp3juice|ssyoutube|savefrom|convert2mp3|onlinevideoconverter|yt1s|9convert|320ytmp3|flvto|onlymp3|mp3download|youtube-mp3|yt5s)\b[^\s]*",
    r"\bsuscr[ií]bete\b[^.;\n]*",
];
const DEFAULT_FREQUENCY_FIELDS: &[&str] = &[
    "comment",
    "description",
    "album",
    "genre",
    "copyright",
    "grouping",
    "website",
];
const DEFAULT_CLEANUP_PATTERNS: &[&str] = &[
    r"https?://\S*spotdown\S*",
    r"\[?\s*spotdownloader\.com\s*\]?",
    r"_?spotdown\.org",
    r"\[?\s*y2mate[^\]\s]*\]?",
];
const DEFAULT_CLEANUP_FIELDS: &[&str] = &[
    "comment",
    "comments",
    "description",
    "url",
    "website",
    "www",
    "purl",
];
const DEFAULT_CLEANUP_TRIM_CHARS: &str = " \t\r\n.-_–—|/\\";

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct WatermarkRules {
    pub patterns: Vec<String>,
    pub whitelist: Vec<String>,
    pub frequency_fields: Vec<String>,
    pub min_repeats: usize,
    pub cleanup_patterns: Vec<String>,
    pub cleanup_free_fields: Vec<String>,
    pub cleanup_trim_chars: String,
}

impl Default for WatermarkRules {
    fn default() -> Self {
        Self {
            patterns: DEFAULT_PATTERNS
                .iter()
                .map(|value| (*value).to_owned())
                .collect(),
            whitelist: Vec::new(),
            frequency_fields: DEFAULT_FREQUENCY_FIELDS
                .iter()
                .map(|value| (*value).to_owned())
                .collect(),
            min_repeats: 3,
            cleanup_patterns: DEFAULT_CLEANUP_PATTERNS
                .iter()
                .map(|value| (*value).to_owned())
                .collect(),
            cleanup_free_fields: DEFAULT_CLEANUP_FIELDS
                .iter()
                .map(|value| (*value).to_owned())
                .collect(),
            cleanup_trim_chars: DEFAULT_CLEANUP_TRIM_CHARS.to_owned(),
        }
    }
}

impl WatermarkRules {
    pub fn from_file(path: &Path) -> Result<Self> {
        let contents = std::fs::read_to_string(path).map_err(|error| {
            CoreError::InvalidInput(format!(
                "No se pudieron leer las reglas {}: {error}",
                path.display()
            ))
        })?;
        let data: RulesFile = toml::from_str(&contents).map_err(|error| {
            CoreError::InvalidInput(format!("Archivo TOML de reglas no válido: {error}"))
        })?;
        let mut rules = data.watermarks.unwrap_or_default();
        if let Some(cleanup) = data.cleanup {
            if let Some(patterns) = cleanup.patterns {
                rules.cleanup_patterns = patterns;
            }
            if let Some(fields) = cleanup.free_fields {
                rules.cleanup_free_fields = fields;
            }
            if let Some(trim_chars) = cleanup.trim_chars {
                rules.cleanup_trim_chars = trim_chars;
            }
        }
        rules.validate()?;
        Ok(rules)
    }

    fn validate(&self) -> Result<()> {
        if self.patterns.is_empty() {
            return Err(CoreError::InvalidInput(
                "La lista de patrones de marcas no puede estar vacía.".to_owned(),
            ));
        }
        if self.min_repeats < 2 {
            return Err(CoreError::InvalidInput(
                "El mínimo de repeticiones debe ser al menos 2.".to_owned(),
            ));
        }
        for pattern in self
            .patterns
            .iter()
            .chain(self.whitelist.iter())
            .chain(self.cleanup_patterns.iter())
        {
            RegexBuilder::new(pattern)
                .case_insensitive(true)
                .build()
                .map_err(|error| {
                    CoreError::InvalidInput(format!(
                        "Expresión regular no válida «{pattern}»: {error}"
                    ))
                })?;
        }
        Ok(())
    }
}

#[derive(Debug, Deserialize, Default)]
struct RulesFile {
    watermarks: Option<WatermarkRules>,
    cleanup: Option<CleanupRules>,
}

#[derive(Debug, Deserialize, Default)]
struct CleanupRules {
    patterns: Option<Vec<String>>,
    free_fields: Option<Vec<String>>,
    trim_chars: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatermarkHit {
    pub path: PathBuf,
    pub field: String,
    pub text: String,
    pub reason: String,
    pub pattern: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatermarkApplyResult {
    pub path: PathBuf,
    pub fields: Vec<String>,
    pub renamed_to: Option<PathBuf>,
    pub error: Option<String>,
}

pub fn detect_watermarks(
    paths: &[PathBuf],
    rules: &WatermarkRules,
    include_filenames: bool,
) -> Result<Vec<WatermarkHit>> {
    detect_watermarks_with_progress(paths, rules, include_filenames, &NoProgress)
}

pub fn detect_watermarks_with_progress(
    paths: &[PathBuf],
    rules: &WatermarkRules,
    include_filenames: bool,
    progress: &dyn ProgressSink,
) -> Result<Vec<WatermarkHit>> {
    rules.validate()?;
    let mut hits = Vec::new();
    let mut counts: HashMap<(String, String), usize> = HashMap::new();
    let mut tags_by_path = BTreeMap::new();
    for (index, path) in paths.iter().enumerate() {
        if progress.is_cancelled() {
            return Err(CoreError::Cancelled);
        }
        progress.update(index, paths.len(), path);
        let tags = read_tags(path)?;
        for (field, values) in &tags {
            for value in values {
                if value.trim().is_empty() || is_whitelisted(value, rules)? {
                    continue;
                }
                if let Some(pattern) = find_pattern(value, rules)? {
                    hits.push(WatermarkHit {
                        path: path.clone(),
                        field: field.clone(),
                        text: value.clone(),
                        reason: "patrón".to_owned(),
                        pattern: Some(pattern),
                    });
                }
                if rules.frequency_fields.iter().any(|name| name == field) {
                    *counts
                        .entry((field.clone(), normalize_for_count(value)))
                        .or_default() += 1;
                }
            }
        }
        if include_filenames {
            if let Some(pattern) = find_pattern(
                &path.file_stem().unwrap_or_default().to_string_lossy(),
                rules,
            )? {
                hits.push(WatermarkHit {
                    path: path.clone(),
                    field: "nombre de archivo".to_owned(),
                    text: path
                        .file_stem()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned(),
                    reason: "patrón".to_owned(),
                    pattern: Some(pattern),
                });
            }
        }
        tags_by_path.insert(path.clone(), tags);
    }

    for (path, tags) in tags_by_path {
        if progress.is_cancelled() {
            return Err(CoreError::Cancelled);
        }
        for (field, values) in tags {
            if !rules.frequency_fields.iter().any(|name| name == &field) {
                continue;
            }
            for value in values {
                if is_whitelisted(&value, rules)? {
                    continue;
                }
                let key = (field.clone(), normalize_for_count(&value));
                let count = counts.get(&key).copied().unwrap_or_default();
                if count >= rules.min_repeats {
                    hits.push(WatermarkHit {
                        path: path.clone(),
                        field: field.clone(),
                        text: value,
                        reason: format!("repetido en {count} archivos"),
                        pattern: None,
                    });
                }
            }
        }
    }
    hits.sort_by(|left, right| {
        (
            left.path.to_string_lossy().to_lowercase(),
            &left.field,
            &left.text,
        )
            .cmp(&(
                right.path.to_string_lossy().to_lowercase(),
                &right.field,
                &right.text,
            ))
    });
    progress.update(paths.len(), paths.len(), Path::new(""));
    Ok(hits)
}

pub fn clean_text(value: &str, rules: &WatermarkRules) -> Result<String> {
    rules.validate()?;
    let mut cleaned = value.to_owned();
    for pattern in rules.patterns.iter().chain(rules.cleanup_patterns.iter()) {
        let regex = RegexBuilder::new(pattern)
            .case_insensitive(true)
            .build()
            .map_err(|error| CoreError::InvalidInput(error.to_string()))?;
        cleaned = regex.replace_all(&cleaned, "").into_owned();
    }
    cleaned = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    let empty_pairs = Regex::new(r"[\(\[\{]\s*[\)\]\}]").expect("static regex compiles");
    cleaned = empty_pairs.replace_all(&cleaned, "").into_owned();
    Ok(cleaned
        .trim_matches(|character| rules.cleanup_trim_chars.contains(character))
        .to_owned())
}

pub fn apply_watermarks(
    paths: &[PathBuf],
    rules: &WatermarkRules,
    clean_filenames: bool,
    dry_run: bool,
) -> Result<Vec<WatermarkApplyResult>> {
    let hits = detect_watermarks(paths, rules, false)?;
    let repeated: HashSet<(PathBuf, String, String)> = hits
        .iter()
        .filter(|hit| hit.reason.starts_with("repetido"))
        .map(|hit| (hit.path.clone(), hit.field.clone(), hit.text.clone()))
        .collect();
    let mut results = Vec::new();
    let mut used_destinations = HashSet::new();
    for path in paths {
        let tags = read_tags(path)?;
        let mut updates = TagUpdates::new();
        let mut fields = Vec::new();
        for (field, values) in tags {
            let Some(value) = values.first() else {
                continue;
            };
            if is_whitelisted(value, rules)? {
                continue;
            }
            if repeated.contains(&(path.clone(), field.clone(), value.clone())) {
                updates.insert(field.clone(), None);
                fields.push(field);
                continue;
            }
            let cleaned = clean_text(value, rules)?;
            if cleaned != *value {
                let free_field = rules
                    .cleanup_free_fields
                    .iter()
                    .any(|candidate| candidate.eq_ignore_ascii_case(&field));
                updates.insert(
                    field.clone(),
                    (!cleaned.is_empty() || !free_field).then_some(if cleaned.is_empty() {
                        value.clone()
                    } else {
                        cleaned
                    }),
                );
                fields.push(field);
            }
        }
        if !updates.is_empty() {
            write_tags(path, &updates, dry_run)?;
        }

        let mut result = WatermarkApplyResult {
            path: path.clone(),
            fields,
            renamed_to: None,
            error: None,
        };
        if clean_filenames {
            let stem = path.file_stem().unwrap_or_default().to_string_lossy();
            let cleaned = clean_text(&stem, rules)?;
            if !cleaned.is_empty() && cleaned != stem {
                let name = sanitize_filename(&cleaned);
                let mut destination = path.with_file_name(format!(
                    "{name}{}",
                    path.extension()
                        .map(|extension| format!(".{}", extension.to_string_lossy()))
                        .unwrap_or_default()
                ));
                let mut suffix = 2;
                while destination.exists()
                    || !used_destinations.insert(destination.to_string_lossy().to_lowercase())
                {
                    destination = path.with_file_name(format!(
                        "{name} ({suffix}){}",
                        path.extension()
                            .map(|extension| format!(".{}", extension.to_string_lossy()))
                            .unwrap_or_default()
                    ));
                    suffix += 1;
                }
                if !dry_run {
                    std::fs::rename(path, &destination).map_err(|error| {
                        CoreError::InvalidInput(format!(
                            "No se pudo renombrar {}: {error}",
                            path.display()
                        ))
                    })?;
                }
                result.renamed_to = Some(destination);
            }
        }
        results.push(result);
    }
    Ok(results)
}

fn find_pattern(value: &str, rules: &WatermarkRules) -> Result<Option<String>> {
    if value.is_empty() || is_whitelisted(value, rules)? {
        return Ok(None);
    }
    for pattern in &rules.patterns {
        let regex = RegexBuilder::new(pattern)
            .case_insensitive(true)
            .build()
            .map_err(|error| CoreError::InvalidInput(error.to_string()))?;
        if regex.is_match(value) {
            return Ok(Some(pattern.clone()));
        }
    }
    Ok(None)
}

fn is_whitelisted(value: &str, rules: &WatermarkRules) -> Result<bool> {
    for pattern in &rules.whitelist {
        let regex = RegexBuilder::new(pattern)
            .case_insensitive(true)
            .build()
            .map_err(|error| CoreError::InvalidInput(error.to_string()))?;
        if regex.is_match(value) {
            return Ok(true);
        }
    }
    Ok(false)
}

fn normalize_for_count(value: &str) -> String {
    value
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_known_watermark_text_and_preserves_whitelisted_values() {
        let rules = WatermarkRules {
            patterns: vec![r"spotdown".to_owned()],
            whitelist: vec![r"official spotdown records".to_owned()],
            ..WatermarkRules::default()
        };
        assert_eq!(clean_text("Tema spotdown", &rules).unwrap(), "Tema");
        assert!(is_whitelisted("Official Spotdown Records", &rules).unwrap());
        assert_eq!(
            find_pattern("official spotdown records", &rules).unwrap(),
            None
        );
    }

    #[test]
    fn rejects_invalid_regex_and_repeat_threshold() {
        let invalid = WatermarkRules {
            patterns: vec!["(".to_owned()],
            ..WatermarkRules::default()
        };
        assert!(invalid.validate().is_err());
        let invalid_count = WatermarkRules {
            min_repeats: 1,
            ..WatermarkRules::default()
        };
        assert!(invalid_count.validate().is_err());
    }

    #[test]
    fn example_rules_file_loads_watermark_and_cleanup_patterns() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../rules.example.toml");
        let rules = WatermarkRules::from_file(&path).unwrap();
        assert!(
            rules
                .patterns
                .iter()
                .any(|pattern| pattern.contains("spotdownloader"))
        );
        assert!(rules.min_repeats >= 2);
        assert!(
            rules
                .cleanup_free_fields
                .iter()
                .any(|field| field == "comment")
        );
        assert_eq!(
            clean_text("Tema https://spotdownloader.com/audio", &rules).unwrap(),
            "Tema"
        );
    }
}
