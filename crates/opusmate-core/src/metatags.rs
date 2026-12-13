use std::collections::BTreeMap;
use std::path::Path;

use lofty::config::WriteOptions;
use lofty::file::TaggedFileExt;
use lofty::tag::{ItemKey, ItemValue, Tag, TagExt};

use crate::{CoreError, Result};

pub type TagMap = BTreeMap<String, Vec<String>>;
pub type TagUpdates = BTreeMap<String, Option<String>>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagSnapshot {
    pub tags: TagMap,
    pub has_cover: bool,
}

const COMMON_FIELDS: [(&str, ItemKey); 23] = [
    ("artist", ItemKey::TrackArtist),
    ("albumartist", ItemKey::AlbumArtist),
    ("title", ItemKey::TrackTitle),
    ("album", ItemKey::AlbumTitle),
    ("genre", ItemKey::Genre),
    ("year", ItemKey::RecordingDate),
    ("date", ItemKey::RecordingDate),
    ("track", ItemKey::TrackNumber),
    ("tracknumber", ItemKey::TrackNumber),
    ("disc", ItemKey::DiscNumber),
    ("discnumber", ItemKey::DiscNumber),
    ("comment", ItemKey::Comment),
    ("description", ItemKey::Description),
    ("copyright", ItemKey::CopyrightMessage),
    ("encoder", ItemKey::EncoderSoftware),
    ("grouping", ItemKey::ContentGroup),
    ("lyrics", ItemKey::Lyrics),
    ("bpm", ItemKey::Bpm),
    ("isrc", ItemKey::Isrc),
    ("website", ItemKey::TrackArtistUrl),
    ("url", ItemKey::AudioFileUrl),
    ("copyright_url", ItemKey::CopyrightUrl),
    ("publisher_url", ItemKey::PublisherUrl),
];

pub fn read_tags(path: &Path) -> Result<TagMap> {
    Ok(read_tag_snapshot(path)?.tags)
}

pub fn read_tag_snapshot(path: &Path) -> Result<TagSnapshot> {
    let tagged_file = lofty::read_from_path(path)
        .map_err(|error| CoreError::Metadata(format!("{}: {error}", path.display())))?;
    let Some(tag) = tagged_file
        .primary_tag()
        .or_else(|| tagged_file.first_tag())
    else {
        return Ok(TagSnapshot {
            tags: TagMap::new(),
            has_cover: false,
        });
    };
    let mut result = TagMap::new();
    for (name, key) in COMMON_FIELDS {
        let values: Vec<String> = tag
            .get_items(key)
            .filter_map(|item| match item.value() {
                ItemValue::Text(value) | ItemValue::Locator(value) => Some(value.clone()),
                _ => None,
            })
            .collect();
        if !values.is_empty() {
            result.insert(name.to_owned(), values);
        }
    }
    Ok(TagSnapshot {
        tags: result,
        has_cover: !tag.pictures().is_empty(),
    })
}

pub fn first_value<'a>(tags: &'a TagMap, name: &str) -> &'a str {
    canonical_field(name)
        .and_then(|field| tags.get(field))
        .and_then(|values| values.first())
        .map(String::as_str)
        .unwrap_or_default()
}

pub fn canonical_field(name: &str) -> Option<&'static str> {
    match name.trim().to_ascii_lowercase().as_str() {
        "artist" | "trackartist" => Some("artist"),
        "albumartist" | "album_artist" => Some("albumartist"),
        "title" | "tracktitle" => Some("title"),
        "album" | "albumtitle" => Some("album"),
        "genre" => Some("genre"),
        "year" | "date" | "originaldate" => Some("year"),
        "track" | "tracknumber" => Some("track"),
        "disc" | "discnumber" => Some("disc"),
        "comment" | "comments" => Some("comment"),
        "description" => Some("description"),
        "copyright" => Some("copyright"),
        "website" | "www" | "purl" => Some("website"),
        "url" | "audiofileurl" => Some("url"),
        "copyright_url" | "copyrighturl" => Some("copyright_url"),
        "publisher_url" | "publisherurl" => Some("publisher_url"),
        "encoder" | "encodedby" => Some("encoder"),
        "grouping" => Some("grouping"),
        "lyrics" => Some("lyrics"),
        "bpm" => Some("bpm"),
        "isrc" => Some("isrc"),
        _ => None,
    }
}

pub fn write_tags(path: &Path, updates: &TagUpdates, dry_run: bool) -> Result<TagEditResult> {
    let current = read_tags(path)?;
    let mut result = TagEditResult::default();
    for (name, value) in updates {
        let field = canonical_field(name).ok_or_else(|| {
            CoreError::InvalidInput(format!("Campo de metadatos no compatible: {name}"))
        })?;
        let before = current.get(field).and_then(|values| values.first());
        match value {
            Some(after) if before != Some(after) => result.updated.push(field.to_owned()),
            None if before.is_some() => result.removed.push(field.to_owned()),
            _ => {}
        }
    }
    result.changed = !result.updated.is_empty() || !result.removed.is_empty();
    if dry_run || !result.changed {
        return Ok(result);
    }

    let mut tagged_file = lofty::read_from_path(path)
        .map_err(|error| CoreError::Metadata(format!("{}: {error}", path.display())))?;
    let tag_type = tagged_file.primary_tag_type();
    if !tagged_file.tag_support(tag_type).is_writable() {
        return Err(CoreError::Metadata(format!(
            "El formato de {} no permite escribir metadatos.",
            path.display()
        )));
    }
    if tagged_file.primary_tag().is_none() {
        tagged_file.insert_tag(Tag::new(tag_type));
    }
    let tag = tagged_file.primary_tag_mut().ok_or_else(|| {
        CoreError::Metadata("No se pudo crear el bloque de metadatos.".to_owned())
    })?;
    for (name, value) in updates {
        let field = canonical_field(name).expect("fields were validated before writing");
        let key = item_key(field);
        tag.remove_key(key);
        if let Some(value) = value {
            if !tag.insert_text(key, value.clone()) {
                return Err(CoreError::Metadata(format!(
                    "El formato no admite el campo «{field}»."
                )));
            }
        }
    }
    tag.save_to_path(path, WriteOptions::default())
        .map_err(|error| CoreError::Metadata(format!("{}: {error}", path.display())))?;
    Ok(result)
}

fn item_key(field: &str) -> ItemKey {
    COMMON_FIELDS
        .iter()
        .find_map(|(name, key)| (*name == field).then_some(*key))
        .unwrap_or(ItemKey::TrackTitle)
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TagEditResult {
    pub changed: bool,
    pub updated: Vec<String>,
    pub removed: Vec<String>,
}

pub fn metadata_from_tags(tags: &TagMap) -> crate::naming::TrackMetadata {
    let artist = first_value(tags, "artist").to_owned();
    crate::naming::TrackMetadata {
        artist: artist.clone(),
        artist_full: artist,
        album_artist: first_value(tags, "albumartist").to_owned(),
        title: first_value(tags, "title").to_owned(),
        album: first_value(tags, "album").to_owned(),
        track: first_value(tags, "track").to_owned(),
        disc: first_value(tags, "disc").to_owned(),
        year: first_value(tags, "year").to_owned(),
        genre: first_value(tags, "genre").to_owned(),
    }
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
    fn reads_writes_and_removes_common_tags_without_ffmpeg() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("track.mp3");
        make_mp3(&path);
        let updates = TagUpdates::from([
            ("artist".to_owned(), Some("Artista".to_owned())),
            ("title".to_owned(), Some("Tema".to_owned())),
            ("album".to_owned(), Some("Álbum".to_owned())),
            (
                "url".to_owned(),
                Some("https://spotdown.org/audio".to_owned()),
            ),
            (
                "copyright_url".to_owned(),
                Some("https://example.com/copyright".to_owned()),
            ),
            (
                "publisher_url".to_owned(),
                Some("https://example.com/publisher".to_owned()),
            ),
        ]);
        assert!(write_tags(&path, &updates, false).unwrap().changed);
        let tags = read_tags(&path).unwrap();
        assert_eq!(first_value(&tags, "artist"), "Artista");
        assert_eq!(first_value(&tags, "title"), "Tema");
        assert_eq!(metadata_from_tags(&tags).album, "Álbum");
        assert_eq!(first_value(&tags, "url"), "https://spotdown.org/audio");
        assert_eq!(
            first_value(&tags, "copyright_url"),
            "https://example.com/copyright"
        );
        assert_eq!(
            first_value(&tags, "publisher_url"),
            "https://example.com/publisher"
        );

        write_tags(
            &path,
            &TagUpdates::from([("album".to_owned(), None)]),
            false,
        )
        .unwrap();
        assert!(!read_tags(&path).unwrap().contains_key("album"));
    }

    #[test]
    fn dry_run_does_not_change_tags() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("track.mp3");
        make_mp3(&path);
        let before = std::fs::read(&path).unwrap();
        write_tags(
            &path,
            &TagUpdates::from([("artist".to_owned(), Some("Artista".to_owned()))]),
            true,
        )
        .unwrap();
        assert_eq!(std::fs::read(path).unwrap(), before);
    }
}
