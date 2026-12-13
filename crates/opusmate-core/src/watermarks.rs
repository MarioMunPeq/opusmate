use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

use regex::{Regex, RegexBuilder};
use serde::Deserialize;

use crate::metatags::{TagUpdates, read_tags, write_tags};
use crate::naming::sanitize_filename;
use crate::progress::{NoProgress, ProgressSink};
use crate::{CoreError, Result};

const DEFAULT_PATTERNS: &[&str] = &[
    r"https?://\S*",
    r"\bwww\.\S+",
    // Los nombres descargados suelen unir la marca con «_» o un punto. `\b`
    // no basta porque «_» también es un carácter de palabra.
    r"(?i)(?:^|[^a-z0-9])(?:[a-z0-9-]+\.)+(?:com|net|org|io|me|co|xyz|info|biz|tv|fm|to|cc|link|site|online|app|dev|ru|es|mx|ar|cl|pe|us|uk|de|fr|it|nl|pl|br|pt)\b(?:/\S*)?",
    r"(?i)(?:spotdown(?:loader)?|y2mate|ytmp3|mp3juice|ssyoutube|savefrom|convert2mp3|onlinevideoconverter|yt1s|9convert|320ytmp3|flvto|onlymp3|mp3download|youtube-mp3|yt5s)(?:\.[a-z0-9-]+)*",
    r"\bdownloaded\s+(?:from|at|via|by)\b[^.;\n]*",
    r"\bripped\s+by\b[^.;\n]*",
    r"\bfree\s+download\b[^.;\n]*",
    r"\b(?:mp3|music)\s+download\b[^.;\n]*",
    r"\b(?:converted|encoded)\s+(?:by|with|using)\b[^.;\n]*",
    r"\bsuscr[ií]bete\b[^.;\n]*",
];
// Solo campos libres: nunca artista, álbum, título, género, año ni pista.
// Un álbum repetido es legítimo y no debe marcarse como marca de agua.
// `encoder`, `grouping` y `lyrics` siguen permitidos si un TOML los activa,
// pero no se incluyen por defecto para no marcar valores técnicos o letras
// compartidas legítimamente.
const DEFAULT_FREQUENCY_FIELDS: &[&str] = &[
    "comment",
    "comments",
    "description",
    "copyright",
    "website",
    "url",
    "copyright_url",
    "publisher_url",
];
const DEFAULT_CLEANUP_PATTERNS: &[&str] = &[
    r"(?i)https?://\S*spotdown\S*(?:\s*\(\d+\))?",
    r"(?i)\[?\s*spotdownloader\.com\s*\]?(?:\s*\(\d+\))?",
    r"(?i)_?spotdown\.(?:org|com)(?:\s*\(\d+\))?",
    r"(?i)\[?\s*y2mate[^\]\s]*(?:\s*\(\d+\))?",
    r"(?i)[\s._\-\[\(]*(?:spotdown(?:loader)?|y2mate|ytmp3|mp3juice|ssyoutube|savefrom|convert2mp3|onlinevideoconverter|yt1s|9convert|320ytmp3|flvto|onlymp3|mp3download|youtube-mp3|yt5s)(?:\.[a-z0-9-]+)*(?:/[^\s]*)?\s*(?:\(\d+\))?",
];
const DEFAULT_CLEANUP_FIELDS: &[&str] = &[
    "comment",
    "comments",
    "description",
    "copyright",
    "url",
    "copyright_url",
    "publisher_url",
    "website",
    "www",
    "purl",
    "encoder",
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
                if is_frequency_field(field, rules) {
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
            if !is_frequency_field(&field, rules) {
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
    let mut had_watermark = false;
    // Primero las reglas específicas para poder retirar también el sufijo de
    // descarga («(1)», «(2)»…) que suele acompañar al dominio. Después, los
    // patrones generales eliminan URLs y restos.
    for pattern in rules.cleanup_patterns.iter().chain(rules.patterns.iter()) {
        let regex = RegexBuilder::new(pattern)
            .case_insensitive(true)
            .build()
            .map_err(|error| CoreError::InvalidInput(error.to_string()))?;
        if regex.is_match(&cleaned) {
            had_watermark = true;
            cleaned = regex.replace_all(&cleaned, "").into_owned();
        }
    }
    cleaned = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    let empty_pairs = Regex::new(r"[\(\[\{]\s*[\)\]\}]").expect("static regex compiles");
    cleaned = empty_pairs.replace_all(&cleaned, "").into_owned();
    // Si hubo una marca, el «(1)» final era parte del nombre descargado.
    if had_watermark {
        let download_suffix = Regex::new(r"(?i)\s*\(\d+\)\s*$").expect("static regex compiles");
        cleaned = download_suffix.replace_all(&cleaned, "").into_owned();
    }
    Ok(cleaned
        .trim_matches(|character| rules.cleanup_trim_chars.contains(character))
        .to_owned())
}

/// Campos libres donde sí tiene sentido buscar textos idénticos repetidos.
/// Los campos identificativos (artista, álbum, título, género, año o pista)
/// quedan excluidos aunque un TOML antiguo los incluya.
pub fn is_frequency_field(field: &str, rules: &WatermarkRules) -> bool {
    const FREE_FIELDS: &[&str] = &[
        "comment",
        "comments",
        "description",
        "copyright",
        "grouping",
        "website",
        "url",
        "www",
        "purl",
        "copyright_url",
        "publisher_url",
        "encoder",
        "encodedby",
        "lyrics",
    ];
    FREE_FIELDS
        .iter()
        .any(|name| name.eq_ignore_ascii_case(field))
        && rules
            .frequency_fields
            .iter()
            .any(|name| name.eq_ignore_ascii_case(field))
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
    use crate::metatags::first_value;

    fn make_mp3(path: &Path) {
        let frame_size = 417;
        let mut bytes = Vec::new();
        for _ in 0..4 {
            bytes.extend_from_slice(&[0xff, 0xfb, 0x90, 0x00]);
            bytes.extend(std::iter::repeat_n(0, frame_size - 4));
        }
        std::fs::write(path, bytes).unwrap();
    }

    const REAL_DOWNLOAD_NAMES: &[(&str, &str)] = &[
        (
            "A Horse With No Name_spotdown.org (1)",
            "A Horse With No Name",
        ),
        ("A Horse with No Name_spotdown.org", "A Horse with No Name"),
        ("Eventually_spotdown.org", "Eventually"),
        ("Flames of Fortune_spotdown.org", "Flames of Fortune"),
        ("Hold Me Now_spotdown.org", "Hold Me Now"),
        (
            "I Lied to You (Radio Edit)_spotdown.org",
            "I Lied to You (Radio Edit)",
        ),
        ("Lost In Yesterday_spotdown.org", "Lost In Yesterday"),
        (
            "New Person, Same Old Mistakes_spotdown.org",
            "New Person, Same Old Mistakes",
        ),
        ("Piece Of Heaven_spotdown.org", "Piece Of Heaven"),
        ("Rocky Road to Dublin_spotdown.org", "Rocky Road to Dublin"),
        ("Sixteen Tons_spotdown.org", "Sixteen Tons"),
        (
            "The Course Of True Love_spotdown.org",
            "The Course Of True Love",
        ),
        (
            "Troubled Waters _ Homesick_spotdown.org",
            "Troubled Waters _ Homesick",
        ),
    ];

    #[test]
    fn cleans_the_thirteen_real_download_names() {
        let rules = WatermarkRules::default();
        for (original, expected) in REAL_DOWNLOAD_NAMES {
            assert_eq!(
                clean_text(original, &rules).unwrap(),
                *expected,
                "{original}"
            );
        }
    }

    #[test]
    fn cleans_other_known_sites_and_download_suffixes() {
        let rules = WatermarkRules::default();
        for (original, expected) in [
            ("Tema_spotdown.com", "Tema"),
            ("Tema_spotdown.org (2)", "Tema"),
            ("Tema spotdown.org (1)", "Tema"),
            ("Tema_y2mate.com (3)", "Tema"),
            ("Tema_y2mate", "Tema"),
            ("Tema - ytmp3.cc", "Tema"),
            ("Tema_https://spotdown.org/audio", "Tema"),
        ] {
            assert_eq!(
                clean_text(original, &rules).unwrap(),
                expected,
                "{original}"
            );
        }
    }

    #[test]
    fn detects_all_thirteen_filenames_but_not_a_repeated_album() {
        let temp = tempfile::tempdir().unwrap();
        let mut paths = Vec::new();
        for (index, (name, _)) in REAL_DOWNLOAD_NAMES.iter().enumerate() {
            let path = temp.path().join(format!("{name}.mp3"));
            make_mp3(&path);
            let album = if index < 4 {
                "Sinners (Original Motion Picture Soundtrack)"
            } else {
                "Otro álbum"
            };
            write_tags(
                &path,
                &TagUpdates::from([
                    (
                        "title".to_owned(),
                        Some(name.split('_').next().unwrap().to_owned()),
                    ),
                    ("album".to_owned(), Some(album.to_owned())),
                    (
                        "comment".to_owned(),
                        Some("Descargado de spotdown.org".to_owned()),
                    ),
                ]),
                false,
            )
            .unwrap();
            paths.push(path);
        }

        let rules = WatermarkRules::default();
        let hits = detect_watermarks(&paths, &rules, true).unwrap();
        let filename_hits = hits
            .iter()
            .filter(|hit| hit.field == "nombre de archivo")
            .collect::<Vec<_>>();
        assert_eq!(filename_hits.len(), REAL_DOWNLOAD_NAMES.len());
        assert!(
            hits.iter()
                .all(|hit| !(hit.field == "album" && hit.reason.starts_with("repetido"))),
            "un álbum repetido no debe marcarse: {hits:?}"
        );
        let comment_hits = hits
            .iter()
            .filter(|hit| hit.field == "comment" && hit.reason.starts_with("repetido"))
            .count();
        assert_eq!(comment_hits, REAL_DOWNLOAD_NAMES.len());
    }

    #[test]
    fn protected_identity_fields_are_never_flagged_as_repeated() {
        let temp = tempfile::tempdir().unwrap();
        let mut paths = Vec::new();
        for index in 0..3 {
            let path = temp.path().join(format!("tema-{index}.mp3"));
            make_mp3(&path);
            write_tags(
                &path,
                &TagUpdates::from([
                    (
                        "album".to_owned(),
                        Some("Sinners (Original Motion Picture Soundtrack)".to_owned()),
                    ),
                    ("title".to_owned(), Some("Tema compartido".to_owned())),
                    ("genre".to_owned(), Some("Soundtrack".to_owned())),
                    (
                        "comment".to_owned(),
                        Some("Descargado de spotdown.org".to_owned()),
                    ),
                ]),
                false,
            )
            .unwrap();
            paths.push(path);
        }
        let rules = WatermarkRules {
            frequency_fields: vec![
                "album".to_owned(),
                "title".to_owned(),
                "genre".to_owned(),
                "comment".to_owned(),
            ],
            min_repeats: 3,
            ..WatermarkRules::default()
        };
        let hits = detect_watermarks(&paths, &rules, false).unwrap();
        assert!(
            hits.iter()
                .all(|hit| !matches!(hit.field.as_str(), "album" | "title" | "genre")),
            "los campos identificativos no deben marcarse por repetición: {hits:?}"
        );
        assert_eq!(
            hits.iter()
                .filter(|hit| hit.field == "comment" && hit.reason.starts_with("repetido"))
                .count(),
            3
        );
    }

    #[test]
    fn clears_free_tag_fields_that_only_contain_a_watermark() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("tema.mp3");
        make_mp3(&path);
        write_tags(
            &path,
            &TagUpdates::from([
                ("artist".to_owned(), Some("Artista".to_owned())),
                (
                    "comment".to_owned(),
                    Some("https://spotdown.org/audio".to_owned()),
                ),
                (
                    "url".to_owned(),
                    Some("https://spotdown.org/audio".to_owned()),
                ),
                ("encoder".to_owned(), Some("spotdown.org".to_owned())),
            ]),
            false,
        )
        .unwrap();
        let results = apply_watermarks(
            std::slice::from_ref(&path),
            &WatermarkRules::default(),
            false,
            false,
        )
        .unwrap();
        assert_eq!(results.len(), 1);
        let tags = read_tags(&path).unwrap();
        assert!(!tags.contains_key("comment"));
        assert!(!tags.contains_key("url"));
        assert!(!tags.contains_key("encoder"));
        assert_eq!(first_value(&tags, "artist"), "Artista");
    }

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
                .any(|pattern| pattern.contains("spotdown"))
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
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("Flames of Fortune_spotdown.org (1).mp3");
        make_mp3(&source);
        let hits = detect_watermarks(&[source], &rules, true).unwrap();
        assert!(
            hits.iter()
                .any(|hit| hit.field == "nombre de archivo" && hit.reason == "patrón"),
            "el TOML de ejemplo debe detectar _spotdown.org: {hits:?}"
        );
    }
}
