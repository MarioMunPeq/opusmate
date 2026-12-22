use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use regex::Regex;

use crate::{CoreError, Result};

pub const DEFAULT_TEMPLATE: &str = "{artist} - {title}";
pub const MAX_NAME_LENGTH: usize = 150;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TrackMetadata {
    pub artist: String,
    pub artist_full: String,
    pub album_artist: String,
    pub title: String,
    pub album: String,
    pub track: String,
    pub disc: String,
    pub year: String,
    pub genre: String,
}

pub fn split_artist_names(value: &str) -> Vec<String> {
    let Ok(separator) = Regex::new(r"(?i)\s*(?:;|,\s+|\s+(?:feat\.?|ft\.?|featuring|with)\s+)\s*")
    else {
        return vec![value.trim().to_owned()];
    };
    separator
        .split(value)
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .collect()
}

pub fn primary_artist(value: &str) -> String {
    split_artist_names(value)
        .into_iter()
        .next()
        .unwrap_or_default()
}

pub fn featuring_artists(value: &str) -> String {
    split_artist_names(value)
        .into_iter()
        .skip(1)
        .collect::<Vec<_>>()
        .join(", ")
}

pub fn sanitize_filename(value: &str) -> String {
    let mut safe = String::with_capacity(value.len());
    for character in value.chars() {
        if character.is_control() {
            continue;
        }
        match character {
            '/' | '\\' | ':' => safe.push('-'),
            '*' | '?' | '"' | '<' | '>' | '|' => {}
            _ => safe.push(character),
        }
    }
    let safe = safe.split_whitespace().collect::<Vec<_>>().join(" ");
    let safe = safe.trim().trim_end_matches(['.', ' ']).to_owned();
    if safe.is_empty() {
        return safe;
    }
    let stem = safe
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (["COM", "LPT"].iter().any(|prefix| {
            stem.strip_prefix(prefix).is_some_and(|number| {
                matches!(number, "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9")
            })
        }));
    if reserved { format!("_{safe}") } else { safe }
}

pub fn render_filename(template: &str, metadata: &TrackMetadata, source: &Path) -> Result<String> {
    if template == DEFAULT_TEMPLATE && metadata.title.trim().is_empty() {
        let fallback = sanitize_filename(&source.file_stem().unwrap_or_default().to_string_lossy());
        let leading_number =
            Regex::new(r"^\d+\s*[-_.]\s*").expect("static track prefix regex must compile");
        let fallback = leading_number.replace(&fallback, "");
        return Ok(truncate_name(&fallback));
    }

    let rendered = render_template(template, metadata, source)?;
    let safe = sanitize_filename(&rendered);
    let safe = if safe.is_empty() {
        sanitize_filename(&source.file_stem().unwrap_or_default().to_string_lossy())
    } else {
        safe
    };
    Ok(truncate_name(&safe))
}

pub fn render_template(template: &str, metadata: &TrackMetadata, source: &Path) -> Result<String> {
    let mut values = BTreeMap::new();
    values.insert("artist", metadata.artist.clone());
    values.insert(
        "artist_full",
        if metadata.artist_full.is_empty() {
            metadata.artist.clone()
        } else {
            metadata.artist_full.clone()
        },
    );
    values.insert("albumartist", metadata.album_artist.clone());
    values.insert("title", metadata.title.clone());
    values.insert("album", metadata.album.clone());
    values.insert("track", metadata.track.clone());
    values.insert("disc", metadata.disc.clone());
    values.insert("year", metadata.year.clone());
    values.insert("genre", metadata.genre.clone());
    values.insert(
        "original",
        source
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
    );

    let artist_parts = split_artist_names(values["artist_full"].as_str());
    let primary = artist_parts.first().cloned().unwrap_or_default();
    let featuring = artist_parts
        .iter()
        .skip(1)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    values.insert("primary_artist", primary);
    values.insert("featuring", featuring);

    let placeholder =
        Regex::new(r"\{([a-z_]+)(?::([^{}]+))?\}").expect("static template regex must compile");
    let mut rendered = String::new();
    let mut previous_end = 0;
    for captures in placeholder.captures_iter(template) {
        let whole = captures.get(0).expect("regex always captures full match");
        rendered.push_str(&template[previous_end..whole.start()]);
        let field = captures.get(1).expect("field capture exists").as_str();
        let value = values.get(field).ok_or_else(|| {
            let available = values.keys().copied().collect::<Vec<_>>().join(", ");
            CoreError::InvalidInput(format!(
                "Campo desconocido en la plantilla: {field}. Campos disponibles: {available}"
            ))
        })?;
        if let Some(spec) = captures.get(2) {
            rendered.push_str(&format_track_number(value, spec.as_str()));
        } else {
            rendered.push_str(value);
        }
        previous_end = whole.end();
    }
    rendered.push_str(&template[previous_end..]);
    if rendered.contains('{') || rendered.contains('}') {
        return Err(CoreError::InvalidInput(format!(
            "Plantilla inválida: {template}"
        )));
    }
    Ok(rendered)
}

fn format_track_number(value: &str, spec: &str) -> String {
    let digits = value.trim().split('/').next().unwrap_or_default();
    let Ok(number) = digits.parse::<u64>() else {
        return value.to_owned();
    };
    let width = spec
        .trim_end_matches('d')
        .parse::<usize>()
        .unwrap_or_default()
        .min(MAX_NAME_LENGTH);
    if width == 0 {
        number.to_string()
    } else {
        format!("{number:0width$}")
    }
}

fn truncate_name(value: &str) -> String {
    value
        .chars()
        .take(MAX_NAME_LENGTH)
        .collect::<String>()
        .trim_end()
        .to_owned()
}

pub fn build_destination(
    source: &Path,
    input_root: &Path,
    output_root: &Path,
    template: &str,
    metadata: &TrackMetadata,
    extension: &str,
) -> Result<PathBuf> {
    let relative = source.strip_prefix(input_root).map_err(|_| {
        CoreError::InvalidInput(format!(
            "El archivo {} no pertenece a la carpeta {}.",
            source.display(),
            input_root.display()
        ))
    })?;
    let filename = render_filename(template, metadata, source)?;
    let extension = extension.trim_start_matches('.');
    Ok(output_root
        .join(relative.parent().unwrap_or_else(|| Path::new("")))
        .join(format!("{filename}.{extension}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitizes_windows_names_and_path_characters() {
        assert_eq!(sanitize_filename("AC/DC: Back?"), "AC-DC- Back");
        assert_eq!(sanitize_filename("CON.txt"), "_CON.txt");
        assert_eq!(sanitize_filename("Tema... "), "Tema");
    }

    #[test]
    fn renders_artist_feature_and_formatted_track_fields() {
        let metadata = TrackMetadata {
            artist: "A feat. B, C".to_owned(),
            title: "Tema".to_owned(),
            album: "Álbum".to_owned(),
            track: "3/12".to_owned(),
            ..TrackMetadata::default()
        };
        let result = render_filename(
            "{primary_artist} - {track:02} - {title} (con {featuring})",
            &metadata,
            Path::new("source.mp3"),
        )
        .unwrap();
        assert_eq!(result, "A - 03 - Tema (con B, C)");
    }

    #[test]
    fn uses_filename_when_default_template_has_no_title() {
        let result = render_filename(
            DEFAULT_TEMPLATE,
            &TrackMetadata::default(),
            Path::new("01 - Mi canción.mp3"),
        )
        .unwrap();
        assert_eq!(result, "Mi canción");
    }

    #[test]
    fn original_name_template_keeps_the_source_stem() {
        let result = render_filename(
            "{original}",
            &TrackMetadata::default(),
            Path::new("03 - Mi canción_spotdown.org.mp3"),
        )
        .unwrap();
        assert_eq!(result, "03 - Mi canción_spotdown.org");
    }

    #[test]
    fn rejects_unknown_template_fields() {
        let error = render_filename(
            "{unknown}",
            &TrackMetadata::default(),
            Path::new("source.mp3"),
        )
        .unwrap_err();
        assert!(error.to_string().contains("desconocido"));
    }

    #[test]
    fn preserves_input_subfolders_when_building_destination() {
        let destination = build_destination(
            Path::new("music/Artist/Album/01 - Track.flac"),
            Path::new("music"),
            Path::new("output"),
            DEFAULT_TEMPLATE,
            &TrackMetadata {
                artist: "Artist".to_owned(),
                title: "Track".to_owned(),
                ..TrackMetadata::default()
            },
            "opus",
        )
        .unwrap();
        assert_eq!(
            destination,
            PathBuf::from("output/Artist/Album/Artist - Track.opus")
        );
    }
}
