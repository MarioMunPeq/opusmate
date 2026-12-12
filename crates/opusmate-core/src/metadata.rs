use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

use regex::{Regex, RegexBuilder};
use serde::Deserialize;

use crate::metatags::canonical_field;
use crate::metatags::{TagUpdates, first_value, metadata_from_tags, read_tags, write_tags};
use crate::naming::render_filename;
use crate::progress::{NoProgress, ProgressSink};
use crate::{CoreError, Result};

pub const DEFAULT_UNWANTED_FIELDS: &[&str] = &[
    "comment",
    "description",
    "encoder",
    "encodedby",
    "website",
    "url",
    "www",
    "purl",
];
const PARSE_FIELDS: &[&str] = &[
    "artist",
    "albumartist",
    "title",
    "album",
    "genre",
    "year",
    "track",
    "disc",
];
const SMALL_WORDS: &[&str] = &[
    "a", "al", "and", "de", "del", "e", "el", "en", "for", "in", "la", "las", "los", "o", "of",
    "on", "para", "por", "the", "to", "u", "y",
];
const DEFAULT_NOISE_PATTERNS: &[&str] = &[
    r"\(\s*(?:official\s+)?(?:music\s+)?(?:video|audio)\s*\)",
    r"\[\s*(?:official\s+)?(?:music\s+)?(?:video|audio)\s*\]",
    r"\(\s*(?:official\s+)?(?:lyrics?|letra)\s*(?:video)?\s*\)",
    r"\[\s*(?:official\s+)?(?:lyrics?|letra)\s*(?:video)?\s*\]",
    r"\(\s*(?:full\s*hd|hd|hq|4k|1080p|720p)\s*\)",
    r"\[\s*(?:full\s*hd|hd|hq|4k|1080p|720p)\s*\]",
    r"\b(?:full\s*hd|hd|hq|4k|1080p|720p)\b",
    r"\s*[-–—]\s*(?:official\s+)?(?:music\s+)?(?:video|audio|lyric\s+video|letra)\s*$",
    r"\(\s*(?:audio|video)\s+oficial\s*\)",
    r"\[\s*(?:audio|video)\s+oficial\s*\]",
];

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct TextRules {
    pub noise_patterns: Vec<String>,
    pub casing: String,
    pub trim_chars: String,
    pub small_words: Vec<String>,
}

impl Default for TextRules {
    fn default() -> Self {
        Self {
            noise_patterns: DEFAULT_NOISE_PATTERNS
                .iter()
                .map(|pattern| (*pattern).to_owned())
                .collect(),
            casing: "title".to_owned(),
            trim_chars: " ._-–—".to_owned(),
            small_words: SMALL_WORDS.iter().map(|word| (*word).to_owned()).collect(),
        }
    }
}

impl TextRules {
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
        let rules = data.text.unwrap_or_default();
        rules.validate()?;
        Ok(rules)
    }

    fn validate(&self) -> Result<()> {
        if !matches!(
            self.casing.as_str(),
            "title" | "sentence" | "lower" | "upper" | "none"
        ) {
            return Err(CoreError::InvalidInput(
                "El estilo debe ser title, sentence, lower, upper o none.".to_owned(),
            ));
        }
        for pattern in &self.noise_patterns {
            Regex::new(pattern).map_err(|error| {
                CoreError::InvalidInput(format!("Expresión regular no válida «{pattern}»: {error}"))
            })?;
        }
        Ok(())
    }
}

#[derive(Debug, Deserialize, Default)]
struct RulesFile {
    text: Option<TextRules>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MetadataChange {
    pub path: PathBuf,
    pub field: String,
    pub before: String,
    pub after: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutofillResult {
    pub path: PathBuf,
    pub fields: Vec<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IncompleteEntry {
    pub path: PathBuf,
    pub missing_fields: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenameResult {
    pub source: PathBuf,
    pub destination: PathBuf,
    pub changed: bool,
    pub error: Option<String>,
}

pub fn normalize_text(input: &str, rules: &TextRules) -> Result<String> {
    rules.validate()?;
    let mut value = input.to_owned();
    for pattern in &rules.noise_patterns {
        let regex = RegexBuilder::new(pattern)
            .case_insensitive(true)
            .build()
            .map_err(|error| CoreError::InvalidInput(error.to_string()))?;
        value = regex.replace_all(&value, "").into_owned();
    }
    value = compact_spaces(&value);
    let empty_pairs = Regex::new(r"[\(\[\{]\s*[\)\]\}]").expect("static regex compiles");
    value = empty_pairs.replace_all(&value, "").into_owned();
    value = compact_spaces(&value);
    value = value
        .trim_matches(|character| rules.trim_chars.contains(character))
        .to_owned();

    value = match rules.casing.as_str() {
        "lower" => value.to_lowercase(),
        "upper" => value.to_uppercase(),
        "sentence" => sentence_case(&value),
        "title" => title_case(&value, &rules.small_words),
        _ => value,
    };
    Ok(value
        .trim_matches(|character| rules.trim_chars.contains(character))
        .to_owned())
}

fn compact_spaces(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn sentence_case(value: &str) -> String {
    let mut characters = value.chars();
    let Some(first) = characters.next() else {
        return String::new();
    };
    first.to_uppercase().collect::<String>() + &characters.as_str().to_lowercase()
}

fn title_case(value: &str, small_words: &[String]) -> String {
    let words: Vec<_> = value.split(' ').collect();
    let word_count = words.len();
    words
        .into_iter()
        .enumerate()
        .map(|(index, word)| {
            if word.len() > 1 && word.chars().all(char::is_uppercase) {
                return word.to_owned();
            }
            if index > 0
                && index + 1 < word_count
                && small_words
                    .iter()
                    .any(|small| small.eq_ignore_ascii_case(word))
            {
                return word.to_lowercase();
            }
            let mut chars = word.chars();
            chars
                .next()
                .map(|first| first.to_uppercase().collect::<String>() + chars.as_str())
                .unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn normalize_tags(
    paths: &[PathBuf],
    fields: &[String],
    rules: &TextRules,
    dry_run: bool,
) -> Result<Vec<MetadataChange>> {
    normalize_tags_with_progress(paths, fields, rules, dry_run, &NoProgress)
}

pub fn normalize_tags_with_progress(
    paths: &[PathBuf],
    fields: &[String],
    rules: &TextRules,
    dry_run: bool,
    progress: &dyn ProgressSink,
) -> Result<Vec<MetadataChange>> {
    let mut changes = Vec::new();
    for (index, path) in paths.iter().enumerate() {
        if progress.is_cancelled() {
            return Err(CoreError::Cancelled);
        }
        progress.update(index, paths.len(), path);
        let tags = read_tags(path)?;
        let mut updates = TagUpdates::new();
        for field in fields {
            let before = first_value(&tags, field);
            if before.is_empty() {
                continue;
            }
            let after = normalize_text(before, rules)?;
            if after != before && !after.is_empty() {
                updates.insert(field.clone(), Some(after.clone()));
                changes.push(MetadataChange {
                    path: path.clone(),
                    field: field.clone(),
                    before: before.to_owned(),
                    after,
                });
            }
        }
        if !updates.is_empty() {
            write_tags(path, &updates, dry_run)?;
        }
    }
    progress.update(paths.len(), paths.len(), Path::new(""));
    Ok(changes)
}

pub fn parse_filename(stem: &str, pattern: &str) -> Result<BTreeMap<String, String>> {
    let placeholder =
        Regex::new(r"\{(\w+)(?::([^{}]+))?\}").expect("static capture regex compiles");
    let unmatched_braces = placeholder.replace_all(pattern, "");
    if unmatched_braces.contains(['{', '}']) {
        return Err(CoreError::InvalidInput(
            "El patrón contiene llaves sin cerrar.".to_owned(),
        ));
    }
    let mut regex = String::from("^");
    let mut fields = Vec::new();
    let mut end = 0;
    for capture in placeholder.captures_iter(pattern) {
        let whole = capture.get(0).expect("capture has a whole match");
        let name = capture
            .get(1)
            .expect("capture has a field")
            .as_str()
            .to_ascii_lowercase();
        if !PARSE_FIELDS.contains(&name.as_str()) {
            return Err(CoreError::InvalidInput(format!(
                "Campo desconocido en el patrón: {name}."
            )));
        }
        if let Some(spec) = capture.get(2) {
            let width = spec.as_str().trim_end_matches('d');
            if !matches!(name.as_str(), "track" | "disc")
                || width.is_empty()
                || width.parse::<usize>().is_err()
            {
                return Err(CoreError::InvalidInput(format!(
                    "Formato no válido para el campo {name}."
                )));
            }
        }
        if fields.contains(&name) {
            return Err(CoreError::InvalidInput(format!(
                "El campo {name} aparece dos veces en el patrón."
            )));
        }
        regex.push_str(&regex::escape(&pattern[end..whole.start()]));
        regex.push_str(&format!("(?P<{name}>.+?)"));
        fields.push(name);
        end = whole.end();
    }
    regex.push_str(&regex::escape(&pattern[end..]));
    regex.push('$');
    let matcher = RegexBuilder::new(&regex)
        .case_insensitive(true)
        .build()
        .map_err(|error| CoreError::InvalidInput(format!("Patrón no válido: {error}")))?;
    let Some(captures) = matcher.captures(stem) else {
        return Ok(BTreeMap::new());
    };
    Ok(fields
        .into_iter()
        .filter_map(|field| {
            captures
                .name(&field)
                .map(|value| (field, value.as_str().trim().to_owned()))
        })
        .filter(|(_, value)| !value.is_empty())
        .collect())
}

pub fn autofill_from_filename(
    paths: &[PathBuf],
    pattern: &str,
    overwrite: bool,
    dry_run: bool,
) -> Result<Vec<AutofillResult>> {
    let mut results = Vec::new();
    for path in paths {
        let parsed = parse_filename(
            &path.file_stem().unwrap_or_default().to_string_lossy(),
            pattern,
        )?;
        if parsed.is_empty() {
            results.push(AutofillResult {
                path: path.clone(),
                fields: Vec::new(),
                error: Some("El nombre no coincide con el patrón.".to_owned()),
            });
            continue;
        }
        let current = read_tags(path)?;
        let updates: TagUpdates = parsed
            .iter()
            .filter(|(field, _)| overwrite || first_value(&current, field).is_empty())
            .map(|(field, value)| (field.clone(), Some(value.clone())))
            .collect();
        let fields = updates.keys().cloned().collect();
        if !updates.is_empty() {
            write_tags(path, &updates, dry_run)?;
        }
        results.push(AutofillResult {
            path: path.clone(),
            fields,
            error: None,
        });
    }
    Ok(results)
}

pub fn find_incomplete(paths: &[PathBuf], required: &[String]) -> Result<Vec<IncompleteEntry>> {
    find_incomplete_with_progress(paths, required, &NoProgress)
}

pub fn find_incomplete_with_progress(
    paths: &[PathBuf],
    required: &[String],
    progress: &dyn ProgressSink,
) -> Result<Vec<IncompleteEntry>> {
    let mut entries = Vec::new();
    for (index, path) in paths.iter().enumerate() {
        if progress.is_cancelled() {
            return Err(CoreError::Cancelled);
        }
        progress.update(index, paths.len(), path);
        let tags = read_tags(path)?;
        let missing_fields: Vec<String> = required
            .iter()
            .filter(|field| first_value(&tags, field).is_empty())
            .cloned()
            .collect();
        if !missing_fields.is_empty() {
            entries.push(IncompleteEntry {
                path: path.clone(),
                missing_fields,
            });
        }
    }
    progress.update(paths.len(), paths.len(), Path::new(""));
    Ok(entries)
}

pub fn prune_tags(
    paths: &[PathBuf],
    remove_fields: Option<&[String]>,
    dry_run: bool,
) -> Result<Vec<(PathBuf, Vec<String>)>> {
    let fields = remove_fields.map_or_else(
        || {
            DEFAULT_UNWANTED_FIELDS
                .iter()
                .map(|field| (*field).to_owned())
                .collect()
        },
        <[String]>::to_vec,
    );
    let mut results = Vec::new();
    for path in paths {
        let tags = read_tags(path)?;
        let updates: TagUpdates = fields
            .iter()
            .filter_map(|field| {
                let canonical = canonical_field(field)?;
                tags.contains_key(canonical)
                    .then(|| (canonical.to_owned(), None))
            })
            .collect();
        if !updates.is_empty() {
            write_tags(path, &updates, dry_run)?;
        }
        results.push((path.clone(), updates.keys().cloned().collect()));
    }
    Ok(results)
}

pub fn rename_from_tags(
    paths: &[PathBuf],
    template: &str,
    dry_run: bool,
) -> Result<Vec<RenameResult>> {
    rename_from_tags_with_progress(paths, template, dry_run, &NoProgress)
}

pub fn rename_from_tags_with_progress(
    paths: &[PathBuf],
    template: &str,
    dry_run: bool,
    progress: &dyn ProgressSink,
) -> Result<Vec<RenameResult>> {
    let mut results = Vec::new();
    let mut used = HashSet::new();
    for (index, source) in paths.iter().enumerate() {
        if progress.is_cancelled() {
            return Err(CoreError::Cancelled);
        }
        progress.update(index, paths.len(), source);
        let tags = read_tags(source)?;
        let metadata = metadata_from_tags(&tags);
        let rendered = match render_filename(template, &metadata, source) {
            Ok(value) if !value.is_empty() => value,
            Ok(_) => {
                results.push(RenameResult {
                    source: source.clone(),
                    destination: source.clone(),
                    changed: false,
                    error: Some("El nombre quedaría vacío.".to_owned()),
                });
                continue;
            }
            Err(error) => {
                results.push(RenameResult {
                    source: source.clone(),
                    destination: source.clone(),
                    changed: false,
                    error: Some(error.to_string()),
                });
                continue;
            }
        };
        let mut destination = source.with_file_name(format!(
            "{rendered}{}",
            source
                .extension()
                .map(|ext| format!(".{}", ext.to_string_lossy()))
                .unwrap_or_default()
        ));
        if destination == *source {
            used.insert(path_key(&destination));
            results.push(RenameResult {
                source: source.clone(),
                destination,
                changed: false,
                error: None,
            });
            continue;
        }
        destination = unique_destination(&destination, &mut used);
        if !dry_run {
            std::fs::rename(source, &destination).map_err(|error| {
                CoreError::InvalidInput(format!(
                    "No se pudo renombrar {} a {}: {error}",
                    source.display(),
                    destination.display()
                ))
            })?;
        }
        results.push(RenameResult {
            source: source.clone(),
            destination,
            changed: true,
            error: None,
        });
    }
    progress.update(paths.len(), paths.len(), Path::new(""));
    Ok(results)
}

fn path_key(path: &Path) -> String {
    path.to_string_lossy().to_lowercase()
}

fn unique_destination(destination: &Path, used: &mut HashSet<String>) -> PathBuf {
    let mut counter = 1_u32;
    loop {
        let candidate = if counter == 1 {
            destination.to_path_buf()
        } else {
            destination.with_file_name(format!(
                "{} ({counter}){}",
                destination
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy(),
                destination
                    .extension()
                    .map(|extension| format!(".{}", extension.to_string_lossy()))
                    .unwrap_or_default()
            ))
        };
        if !candidate.exists() && used.insert(path_key(&candidate)) {
            return candidate;
        }
        counter += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_noise_spacing_and_case() {
        assert_eq!(
            normalize_text("  tema  [Official Video]  ", &TextRules::default()).unwrap(),
            "Tema"
        );
        let lower = TextRules {
            casing: "lower".to_owned(),
            ..TextRules::default()
        };
        assert_eq!(normalize_text("HOLA Mundo", &lower).unwrap(), "hola mundo");
        let sentence = TextRules {
            casing: "sentence".to_owned(),
            ..TextRules::default()
        };
        assert_eq!(
            normalize_text("hola MUNDO", &sentence).unwrap(),
            "Hola mundo"
        );
        assert_eq!(
            normalize_text("Tema (Remix)", &TextRules::default()).unwrap(),
            "Tema (Remix)"
        );
    }

    #[test]
    fn example_rules_file_loads_text_normalization_settings() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../rules.example.toml");
        let rules = TextRules::from_file(&path).unwrap();
        assert_eq!(rules.casing, "title");
        assert!(
            normalize_text("Tema [Official Video]", &rules)
                .unwrap()
                .contains("Tema")
        );
    }

    #[test]
    fn parses_filename_patterns_and_rejects_unknown_fields() {
        let parsed =
            parse_filename("03. Artista - Tema", "{track:02}. {artist} - {title}").unwrap();
        assert_eq!(parsed["track"], "03");
        assert_eq!(parsed["artist"], "Artista");
        assert_eq!(parsed["title"], "Tema");
        assert!(
            parse_filename("x", "{artista}")
                .unwrap_err()
                .to_string()
                .contains("desconocido")
        );
    }

    #[test]
    fn detects_missing_pattern_matches_as_empty() {
        assert!(
            parse_filename("Tema sin artista", "{artist} - {title}")
                .unwrap()
                .is_empty()
        );
    }

    fn make_mp3(path: &Path) {
        let mut bytes = Vec::new();
        for _ in 0..4 {
            bytes.extend_from_slice(&[0xff, 0xfb, 0x90, 0x00]);
            bytes.extend(std::iter::repeat_n(0, 413));
        }
        std::fs::write(path, bytes).unwrap();
    }

    #[test]
    fn autofills_only_empty_fields_and_finds_incomplete_metadata() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("03 - Artista - Tema.mp3");
        make_mp3(&path);
        let autofilled = autofill_from_filename(
            std::slice::from_ref(&path),
            "{track:02} - {artist} - {title}",
            false,
            false,
        )
        .unwrap();
        assert_eq!(autofilled[0].fields, ["artist", "title", "track"]);
        assert_eq!(
            find_incomplete(
                std::slice::from_ref(&path),
                &["artist".to_owned(), "album".to_owned()]
            )
            .unwrap()[0]
                .missing_fields,
            ["album"]
        );
    }

    #[test]
    fn prune_removes_canonicalized_aliases() {
        use crate::metatags::{TagUpdates, read_tags, write_tags};

        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("tagged.mp3");
        make_mp3(&path);
        write_tags(
            &path,
            &TagUpdates::from([("comment".to_owned(), Some("example.test".to_owned()))]),
            false,
        )
        .unwrap();
        let result = prune_tags(
            std::slice::from_ref(&path),
            Some(&["comments".to_owned()]),
            false,
        )
        .unwrap();
        assert_eq!(result[0].1, ["comment"]);
        assert!(!read_tags(&path).unwrap().contains_key("comment"));
    }

    #[test]
    fn tag_rename_resolves_existing_name_collisions() {
        use crate::metatags::{TagUpdates, write_tags};

        let temp = tempfile::tempdir().unwrap();
        let first = temp.path().join("first.mp3");
        let second = temp.path().join("second.mp3");
        for path in [&first, &second] {
            make_mp3(path);
            write_tags(
                path,
                &TagUpdates::from([
                    ("artist".to_owned(), Some("Artista".to_owned())),
                    ("title".to_owned(), Some("Tema".to_owned())),
                ]),
                false,
            )
            .unwrap();
        }
        let results = rename_from_tags(&[first, second], "{artist} - {title}", false).unwrap();
        assert_eq!(
            results
                .iter()
                .map(|result| result.destination.file_name().unwrap().to_string_lossy())
                .collect::<Vec<_>>(),
            ["Artista - Tema.mp3", "Artista - Tema (2).mp3"]
        );
    }
}
