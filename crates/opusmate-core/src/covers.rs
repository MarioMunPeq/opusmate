use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use image::{DynamicImage, ImageFormat};
use lofty::config::WriteOptions;
use lofty::file::TaggedFileExt;
use lofty::picture::{MimeType, Picture, PictureType};
use lofty::tag::{Tag, TagExt};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};

use crate::metatags::{first_value, read_tag_snapshot};
use crate::progress::{NoProgress, ProgressSink};
use crate::{CoreError, Result};

const MUSICBRAINZ_API: &str = "https://musicbrainz.org/ws/2/release/";
const COVER_ART_API: &str = "https://coverartarchive.org/release/";
const HTTP_USER_AGENT: &str = "opusmate/0.10.0 (https://github.com/MarioMunPeq/opusmate)";
const MAX_COVER_BYTES: u64 = 20 * 1024 * 1024;
const MUSICBRAINZ_INTERVAL: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CoverImage {
    pub data: Vec<u8>,
    pub mime_type: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CoverFetchResult {
    pub found: bool,
    pub changed: bool,
    pub dry_run: bool,
    pub already_present: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoverResult {
    pub audio: PathBuf,
    pub image: Option<PathBuf>,
    pub changed: bool,
    pub dry_run: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissingCover {
    pub audio: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResizeResult {
    pub source: PathBuf,
    pub destination: PathBuf,
    pub original_dimensions: (u32, u32),
    pub output_dimensions: (u32, u32),
    pub dry_run: bool,
}

pub fn extract_cover(
    audio: &Path,
    destination: &Path,
    dry_run: bool,
) -> Result<Option<CoverResult>> {
    let tagged_file = read_tagged_file(audio)?;
    let picture = tagged_file
        .primary_tag()
        .or_else(|| tagged_file.first_tag())
        .and_then(|tag| {
            tag.pictures()
                .iter()
                .find(|picture| picture.pic_type() == PictureType::CoverFront)
                .or_else(|| tag.pictures().first())
        });
    let Some(picture) = picture else {
        return Ok(None);
    };
    if !dry_run {
        if let Some(parent) = destination
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            std::fs::create_dir_all(parent).map_err(|error| {
                CoreError::InvalidInput(format!(
                    "No se pudo crear la carpeta de carátulas {}: {error}",
                    parent.display()
                ))
            })?;
        }
        std::fs::write(destination, picture.data()).map_err(|error| {
            CoreError::InvalidInput(format!(
                "No se pudo extraer la carátula a {}: {error}",
                destination.display()
            ))
        })?;
    }
    Ok(Some(CoverResult {
        audio: audio.to_path_buf(),
        image: Some(destination.to_path_buf()),
        changed: true,
        dry_run,
    }))
}

/// Miniatura PNG de la carátula embebida, para la vista previa de la interfaz.
pub fn cover_preview(audio: &Path, max_pixels: u32) -> Result<Option<CoverImage>> {
    let tagged_file = read_tagged_file(audio)?;
    let picture = tagged_file
        .primary_tag()
        .or_else(|| tagged_file.first_tag())
        .and_then(|tag| {
            tag.pictures()
                .iter()
                .find(|picture| picture.pic_type() == PictureType::CoverFront)
                .or_else(|| tag.pictures().first())
        });
    let Some(picture) = picture else {
        return Ok(None);
    };
    let image = match image::load_from_memory(picture.data()) {
        Ok(image) => image,
        Err(_) => return Ok(None),
    };
    let max_pixels = max_pixels.clamp(48, 512);
    let thumbnail = image.thumbnail(max_pixels, max_pixels);
    let mut output = Cursor::new(Vec::new());
    thumbnail
        .write_to(&mut output, ImageFormat::Png)
        .map_err(|error| {
            CoreError::InvalidInput(format!("No se pudo crear la miniatura: {error}"))
        })?;
    Ok(Some(CoverImage {
        data: output.into_inner(),
        mime_type: "image/png".to_owned(),
    }))
}

pub fn cover_extension(audio: &Path) -> Result<Option<&'static str>> {
    let tagged_file = read_tagged_file(audio)?;
    let picture = tagged_file
        .primary_tag()
        .or_else(|| tagged_file.first_tag())
        .and_then(|tag| {
            tag.pictures()
                .iter()
                .find(|picture| picture.pic_type() == PictureType::CoverFront)
                .or_else(|| tag.pictures().first())
        });
    Ok(picture.map(|picture| match picture.mime_type() {
        Some(MimeType::Png) => "png",
        Some(MimeType::Jpeg) => "jpg",
        Some(MimeType::Tiff) => "tif",
        Some(MimeType::Bmp) => "bmp",
        Some(MimeType::Gif) => "gif",
        Some(MimeType::Unknown(_)) | None => match image::guess_format(picture.data()) {
            Ok(ImageFormat::Png) => "png",
            Ok(ImageFormat::Jpeg) => "jpg",
            Ok(ImageFormat::WebP) => "webp",
            _ => "img",
        },
        _ => "img",
    }))
}

pub fn copy_cover(source: &Path, destination: &Path) -> Result<bool> {
    let source_file = read_tagged_file(source)?;
    let picture = source_file
        .primary_tag()
        .or_else(|| source_file.first_tag())
        .and_then(|tag| {
            tag.pictures()
                .iter()
                .find(|picture| picture.pic_type() == PictureType::CoverFront)
                .or_else(|| tag.pictures().first())
        })
        .cloned();
    let Some(picture) = picture else {
        return Ok(false);
    };

    let mut destination_file = read_tagged_file(destination)?;
    let tag_type = destination_file.primary_tag_type();
    if !destination_file.tag_support(tag_type).is_writable() {
        return Err(CoreError::Metadata(format!(
            "El formato de {} no permite guardar carátulas.",
            destination.display()
        )));
    }
    if destination_file.primary_tag().is_none() {
        destination_file.insert_tag(Tag::new(tag_type));
    }
    let tag = destination_file.primary_tag_mut().ok_or_else(|| {
        CoreError::Metadata("No se pudo crear el bloque de metadatos de la salida.".to_owned())
    })?;
    if tag.pictures().iter().any(|existing| {
        existing.pic_type() == PictureType::CoverFront && existing.data() == picture.data()
    }) {
        return Ok(false);
    }
    tag.remove_picture_type(PictureType::CoverFront);
    tag.push_picture(picture);
    tag.save_to_path(destination, WriteOptions::default())
        .map_err(|error| CoreError::Metadata(format!("{}: {error}", destination.display())))?;
    Ok(true)
}

pub fn embed_cover(audio: &Path, image_path: &Path, dry_run: bool) -> Result<CoverResult> {
    let image_bytes = std::fs::read(image_path).map_err(|error| {
        CoreError::InvalidInput(format!(
            "No se pudo leer la carátula {}: {error}",
            image_path.display()
        ))
    })?;
    embed_cover_data(audio, image_bytes, Some(image_path), dry_run)
}

fn embed_cover_data(
    audio: &Path,
    image_bytes: Vec<u8>,
    image_path: Option<&Path>,
    dry_run: bool,
) -> Result<CoverResult> {
    let image = image::load_from_memory(&image_bytes)
        .map_err(|error| CoreError::InvalidInput(format!("La imagen no es válida: {error}")))?;
    let (image_bytes, mime_type) = picture_data(image, image_bytes)?;
    let mut tagged_file = read_tagged_file(audio)?;
    let tag_type = tagged_file.primary_tag_type();
    if !tagged_file.tag_support(tag_type).is_writable() {
        return Err(CoreError::Metadata(format!(
            "El formato de {} no permite guardar carátulas.",
            audio.display()
        )));
    }
    if tagged_file.primary_tag().is_none() {
        tagged_file.insert_tag(Tag::new(tag_type));
    }
    let tag = tagged_file.primary_tag_mut().ok_or_else(|| {
        CoreError::Metadata("No se pudo crear el bloque de metadatos.".to_owned())
    })?;
    let has_same_cover = tag.pictures().iter().any(|picture| {
        picture.pic_type() == PictureType::CoverFront && picture.data() == image_bytes
    });
    if !has_same_cover {
        tag.remove_picture_type(PictureType::CoverFront);
        tag.push_picture(
            Picture::unchecked(image_bytes)
                .pic_type(PictureType::CoverFront)
                .mime_type(mime_type)
                .description("Carátula frontal")
                .build(),
        );
    }
    if !dry_run && !has_same_cover {
        tag.save_to_path(audio, WriteOptions::default())
            .map_err(|error| CoreError::Metadata(format!("{}: {error}", audio.display())))?;
    }
    Ok(CoverResult {
        audio: audio.to_path_buf(),
        image: image_path.map(Path::to_path_buf),
        changed: !has_same_cover,
        dry_run,
    })
}

pub fn default_cover_cache_path() -> PathBuf {
    let root = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("XDG_CACHE_HOME").map(PathBuf::from))
        .unwrap_or_else(std::env::temp_dir);
    root.join("opusmate").join("cover-cache.sqlite3")
}

pub fn lookup_cover(
    artist: &str,
    title: &str,
    album: Option<&str>,
    cache_database: &Path,
    timeout: Duration,
) -> Result<Option<CoverImage>> {
    lookup_cover_at(
        artist,
        title,
        album,
        cache_database,
        timeout,
        MUSICBRAINZ_API,
        COVER_ART_API,
    )
}

pub fn fetch_cover(
    audio: &Path,
    cache_database: &Path,
    timeout: Duration,
    dry_run: bool,
) -> Result<CoverFetchResult> {
    let snapshot = read_tag_snapshot(audio)?;
    if snapshot.has_cover {
        return Ok(CoverFetchResult {
            found: false,
            changed: false,
            dry_run,
            already_present: true,
        });
    }
    let tags = snapshot.tags;
    let artist = first_value(&tags, "artist");
    let title = first_value(&tags, "title");
    let album = first_value(&tags, "album");
    if title.is_empty() && album.is_empty() {
        return Ok(CoverFetchResult {
            found: false,
            changed: false,
            dry_run,
            already_present: false,
        });
    }
    if dry_run {
        return Ok(CoverFetchResult {
            found: false,
            changed: false,
            dry_run: true,
            already_present: false,
        });
    }
    let Some(cover) = lookup_cover(artist, title, Some(album), cache_database, timeout)? else {
        return Ok(CoverFetchResult {
            found: false,
            changed: false,
            dry_run,
            already_present: false,
        });
    };
    let result = embed_cover_data(audio, cover.data, None, false)?;
    Ok(CoverFetchResult {
        found: true,
        changed: result.changed,
        dry_run,
        already_present: false,
    })
}

fn lookup_cover_at(
    artist: &str,
    title: &str,
    album: Option<&str>,
    cache_database: &Path,
    timeout: Duration,
    musicbrainz_api: &str,
    cover_art_api: &str,
) -> Result<Option<CoverImage>> {
    if timeout.is_zero() {
        return Err(CoreError::InvalidInput(
            "El tiempo de espera de la consulta debe ser mayor que cero.".to_owned(),
        ));
    }
    let query = format!(
        "{} {}",
        artist.trim(),
        album
            .filter(|value| !value.trim().is_empty())
            .unwrap_or(title)
            .trim()
    )
    .trim()
    .to_owned();
    if query.is_empty() {
        return Ok(None);
    }
    let cache_key = format!("{musicbrainz_api}\n{}", query.to_lowercase());
    let mut connection = open_cover_cache(cache_database)?;
    if let Some(cached) = read_cached_cover(&connection, &cache_key)? {
        return Ok(cached);
    }

    let client = reqwest::blocking::Client::builder()
        .user_agent(HTTP_USER_AGENT)
        .timeout(timeout)
        .build()
        .map_err(|error| {
            CoreError::InvalidInput(format!("No se pudo preparar la consulta: {error}"))
        })?;
    wait_for_musicbrainz(&mut connection)?;

    let mut lookup_url = url::Url::parse(musicbrainz_api).map_err(|error| {
        CoreError::InvalidInput(format!("URL de MusicBrainz no válida: {error}"))
    })?;
    lookup_url
        .query_pairs_mut()
        .append_pair("query", &query)
        .append_pair("fmt", "json")
        .append_pair("limit", "5");
    let response = client.get(lookup_url).send().map_err(|error| {
        CoreError::InvalidInput(format!("No se pudo consultar MusicBrainz: {error}"))
    })?;
    if !response.status().is_success() {
        return Err(CoreError::InvalidInput(format!(
            "MusicBrainz respondió con HTTP {}.",
            response.status()
        )));
    }
    let payload: serde_json::Value = response.json().map_err(|error| {
        CoreError::InvalidInput(format!(
            "MusicBrainz devolvió una respuesta inválida: {error}"
        ))
    })?;
    let release_id = payload
        .get("releases")
        .and_then(serde_json::Value::as_array)
        .and_then(|releases| releases.first())
        .and_then(|release| release.get("id"))
        .and_then(serde_json::Value::as_str);
    let Some(release_id) = release_id else {
        write_cached_cover(&connection, &cache_key, None)?;
        return Ok(None);
    };

    let cover_url = format!(
        "{}/{}/front-500",
        cover_art_api.trim_end_matches('/'),
        release_id
    );
    let response = client.get(cover_url).send().map_err(|error| {
        CoreError::InvalidInput(format!("No se pudo descargar la carátula: {error}"))
    })?;
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        write_cached_cover(&connection, &cache_key, None)?;
        return Ok(None);
    }
    if !response.status().is_success() {
        return Err(CoreError::InvalidInput(format!(
            "Cover Art Archive respondió con HTTP {}.",
            response.status()
        )));
    }
    if response
        .content_length()
        .is_some_and(|length| length > MAX_COVER_BYTES)
    {
        return Err(CoreError::InvalidInput(
            "La carátula supera el límite de 20 MB.".to_owned(),
        ));
    }
    let mime_type = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(';').next())
        .map(str::trim)
        .filter(|value| value.starts_with("image/"))
        .map(str::to_owned);
    let mut bytes = Vec::new();
    response
        .take(MAX_COVER_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| {
            CoreError::InvalidInput(format!("No se pudo leer la carátula: {error}"))
        })?;
    if bytes.len() as u64 > MAX_COVER_BYTES {
        return Err(CoreError::InvalidInput(
            "La carátula supera el límite de 20 MB.".to_owned(),
        ));
    }
    let mime_type = mime_type.unwrap_or_else(|| guess_cover_mime(&bytes));
    let cover = CoverImage {
        data: bytes,
        mime_type,
    };
    write_cached_cover(&connection, &cache_key, Some(&cover))?;
    Ok(Some(cover))
}

fn open_cover_cache(path: &Path) -> Result<Connection> {
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        std::fs::create_dir_all(parent).map_err(|error| {
            CoreError::InvalidInput(format!(
                "No se pudo crear la caché de carátulas {}: {error}",
                parent.display()
            ))
        })?;
    }
    let connection = Connection::open(path)?;
    connection.busy_timeout(Duration::from_secs(5))?;
    connection.execute_batch(
        "CREATE TABLE IF NOT EXISTS cover_cache (
            cache_key TEXT PRIMARY KEY,
            image BLOB,
            mime_type TEXT
         );
         CREATE TABLE IF NOT EXISTS request_state (
            service TEXT PRIMARY KEY,
            last_request_ms INTEGER NOT NULL
         );",
    )?;
    Ok(connection)
}

fn read_cached_cover(connection: &Connection, key: &str) -> Result<Option<Option<CoverImage>>> {
    let row: Option<(Option<Vec<u8>>, Option<String>)> = connection
        .query_row(
            "SELECT image, mime_type FROM cover_cache WHERE cache_key = ?1",
            [key],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    Ok(row.map(|(data, mime_type)| {
        data.zip(mime_type)
            .map(|(data, mime_type)| CoverImage { data, mime_type })
    }))
}

fn write_cached_cover(
    connection: &Connection,
    key: &str,
    cover: Option<&CoverImage>,
) -> Result<()> {
    connection.execute(
        "INSERT INTO cover_cache(cache_key, image, mime_type) VALUES (?1, ?2, ?3)
         ON CONFLICT(cache_key) DO UPDATE SET image = excluded.image, mime_type = excluded.mime_type",
        params![
            key,
            cover.map(|cover| cover.data.as_slice()),
            cover.map(|cover| cover.mime_type.as_str())
        ],
    )?;
    Ok(())
}

fn wait_for_musicbrainz(connection: &mut Connection) -> Result<()> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let last_request: Option<i64> = transaction
        .query_row(
            "SELECT last_request_ms FROM request_state WHERE service = 'musicbrainz'",
            [],
            |row| row.get(0),
        )
        .optional()?;
    if let Some(last_request) = last_request {
        let elapsed_ms = unix_time_ms().saturating_sub(last_request).max(0) as u64;
        if elapsed_ms < MUSICBRAINZ_INTERVAL.as_millis() as u64 {
            std::thread::sleep(MUSICBRAINZ_INTERVAL - Duration::from_millis(elapsed_ms));
        }
    }
    transaction.execute(
        "INSERT INTO request_state(service, last_request_ms) VALUES ('musicbrainz', ?1)
         ON CONFLICT(service) DO UPDATE SET last_request_ms = excluded.last_request_ms",
        [unix_time_ms()],
    )?;
    transaction.commit()?;
    Ok(())
}

fn unix_time_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .min(i64::MAX as u128) as i64
}

fn guess_cover_mime(data: &[u8]) -> String {
    if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        "image/png".to_owned()
    } else if data.starts_with(b"RIFF") && data.get(8..12) == Some(b"WEBP") {
        "image/webp".to_owned()
    } else {
        "image/jpeg".to_owned()
    }
}

pub fn remove_covers(audio: &Path, dry_run: bool) -> Result<CoverResult> {
    let mut tagged_file = read_tagged_file(audio)?;
    let tag_type = tagged_file.primary_tag_type();
    if !tagged_file.tag_support(tag_type).is_writable() {
        return Err(CoreError::Metadata(format!(
            "El formato de {} no permite quitar carátulas.",
            audio.display()
        )));
    }
    let Some(tag) = tagged_file.primary_tag_mut() else {
        return Ok(CoverResult {
            audio: audio.to_path_buf(),
            image: None,
            changed: false,
            dry_run,
        });
    };
    let changed = !tag.pictures().is_empty();
    if changed {
        while !tag.pictures().is_empty() {
            tag.remove_picture(0);
        }
        if !dry_run {
            tag.save_to_path(audio, WriteOptions::default())
                .map_err(|error| CoreError::Metadata(format!("{}: {error}", audio.display())))?;
        }
    }
    Ok(CoverResult {
        audio: audio.to_path_buf(),
        image: None,
        changed,
        dry_run,
    })
}

pub fn find_missing_covers(paths: &[PathBuf]) -> Result<Vec<MissingCover>> {
    find_missing_covers_with_progress(paths, &NoProgress)
}

pub fn find_missing_covers_with_progress(
    paths: &[PathBuf],
    progress: &dyn ProgressSink,
) -> Result<Vec<MissingCover>> {
    let mut missing = Vec::new();
    for (index, audio) in paths.iter().enumerate() {
        if progress.is_cancelled() {
            return Err(CoreError::Cancelled);
        }
        progress.update(index, paths.len(), audio);
        let tagged_file = read_tagged_file(audio)?;
        let has_cover = tagged_file
            .primary_tag()
            .or_else(|| tagged_file.first_tag())
            .is_some_and(|tag| !tag.pictures().is_empty());
        if !has_cover {
            missing.push(MissingCover {
                audio: audio.clone(),
            });
        }
    }
    progress.update(paths.len(), paths.len(), Path::new(""));
    Ok(missing)
}

pub fn resize_cover(
    source: &Path,
    destination: &Path,
    max_width: u32,
    max_height: u32,
    quality: u8,
    dry_run: bool,
) -> Result<ResizeResult> {
    if max_width == 0 || max_height == 0 || !(1..=100).contains(&quality) {
        return Err(CoreError::InvalidInput(
            "El ancho, alto y calidad de la carátula deben ser válidos.".to_owned(),
        ));
    }
    let data = std::fs::read(source).map_err(|error| {
        CoreError::InvalidInput(format!("No se pudo leer {}: {error}", source.display()))
    })?;
    let format = image::guess_format(&data)
        .map_err(|error| CoreError::InvalidInput(format!("La imagen no es válida: {error}")))?;
    if !matches!(
        format,
        ImageFormat::Jpeg | ImageFormat::Png | ImageFormat::WebP
    ) {
        return Err(CoreError::InvalidInput(
            "Formato de carátula no compatible; usa JPEG, PNG o WebP.".to_owned(),
        ));
    }
    let image = image::load_from_memory(&data).map_err(|error| {
        CoreError::InvalidInput(format!("No se pudo decodificar la imagen: {error}"))
    })?;
    let original_dimensions = (image.width(), image.height());
    let resized = image.resize(max_width, max_height, image::imageops::FilterType::Lanczos3);
    if !dry_run {
        let output_format = output_image_format(destination, format)?;
        let encoded = encode_image(&resized, output_format, quality)?;
        if let Some(parent) = destination
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            std::fs::create_dir_all(parent).map_err(|error| {
                CoreError::InvalidInput(format!(
                    "No se pudo crear la carpeta de salida {}: {error}",
                    parent.display()
                ))
            })?;
        }
        std::fs::write(destination, encoded).map_err(|error| {
            CoreError::InvalidInput(format!(
                "No se pudo guardar la carátula redimensionada {}: {error}",
                destination.display()
            ))
        })?;
    }
    Ok(ResizeResult {
        source: source.to_path_buf(),
        destination: destination.to_path_buf(),
        original_dimensions,
        output_dimensions: (resized.width(), resized.height()),
        dry_run,
    })
}

fn read_tagged_file(path: &Path) -> Result<lofty::file::TaggedFile> {
    lofty::read_from_path(path)
        .map_err(|error| CoreError::Metadata(format!("{}: {error}", path.display())))
}

fn picture_data(image: DynamicImage, original: Vec<u8>) -> Result<(Vec<u8>, MimeType)> {
    let format = image::guess_format(&original)
        .map_err(|error| CoreError::InvalidInput(format!("La imagen no es válida: {error}")))?;
    match format {
        ImageFormat::Jpeg => Ok((original, MimeType::Jpeg)),
        ImageFormat::Png => Ok((original, MimeType::Png)),
        _ => Ok((encode_image(&image, ImageFormat::Png, 100)?, MimeType::Png)),
    }
}

fn output_image_format(destination: &Path, source: ImageFormat) -> Result<ImageFormat> {
    match destination
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "jpg" | "jpeg" => Ok(ImageFormat::Jpeg),
        "png" => Ok(ImageFormat::Png),
        "webp" => Ok(ImageFormat::WebP),
        "" => Ok(source),
        _ => Err(CoreError::InvalidInput(
            "La salida de carátula debe ser JPEG, PNG o WebP.".to_owned(),
        )),
    }
}

fn encode_image(image: &DynamicImage, format: ImageFormat, quality: u8) -> Result<Vec<u8>> {
    let mut output = Cursor::new(Vec::new());
    match format {
        ImageFormat::Jpeg => {
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut output, quality)
                .encode_image(image)
                .map_err(|error| {
                    CoreError::InvalidInput(format!("No se pudo codificar JPEG: {error}"))
                })?
        }
        ImageFormat::Png | ImageFormat::WebP => {
            image.write_to(&mut output, format).map_err(|error| {
                CoreError::InvalidInput(format!("No se pudo codificar la carátula: {error}"))
            })?
        }
        _ => {
            return Err(CoreError::InvalidInput(
                "Formato de imagen no compatible.".to_owned(),
            ));
        }
    }
    Ok(output.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metatags::{TagUpdates, write_tags};
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::thread;

    fn make_mp3(path: &Path) {
        let mut bytes = Vec::new();
        for _ in 0..4 {
            bytes.extend_from_slice(&[0xff, 0xfb, 0x90, 0x00]);
            bytes.extend(std::iter::repeat_n(0, 413));
        }
        std::fs::write(path, bytes).unwrap();
    }

    fn png_fixture(path: &Path) {
        let image = DynamicImage::new_rgb8(8, 8);
        image.save_with_format(path, ImageFormat::Png).unwrap();
    }

    #[test]
    fn online_lookup_caches_responses_and_uses_local_http_fixture() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            for body in [
                br#"{"releases":[{"id":"release-id"}]}"#.as_slice(),
                b"cached image bytes".as_slice(),
            ] {
                let (mut stream, _) = listener.accept().unwrap();
                let mut request = [0; 2048];
                let _ = stream.read(&mut request).unwrap();
                write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Type: image/png\r\nConnection: close\r\n\r\n",
                    body.len()
                )
                .unwrap();
                stream.write_all(body).unwrap();
            }
        });
        let temp = tempfile::tempdir().unwrap();
        let cache = temp.path().join("cache.sqlite3");
        let base = format!("http://{address}");
        let musicbrainz = format!("{base}/musicbrainz/release/");
        let cover_art = format!("{base}/coverart");

        let first = lookup_cover_at(
            "Artista",
            "Tema",
            Some("Álbum"),
            &cache,
            Duration::from_secs(3),
            &musicbrainz,
            &cover_art,
        )
        .unwrap();
        let second = lookup_cover_at(
            "Artista",
            "Tema",
            Some("Álbum"),
            &cache,
            Duration::from_secs(3),
            &musicbrainz,
            &cover_art,
        )
        .unwrap();
        server.join().unwrap();

        assert_eq!(first, second);
        assert_eq!(first.unwrap().data, b"cached image bytes");
    }

    #[test]
    fn fetch_does_not_replace_an_existing_cover_or_touch_network_cache() {
        let temp = tempfile::tempdir().unwrap();
        let audio = temp.path().join("track.mp3");
        let image = temp.path().join("cover.png");
        let cache = temp.path().join("cache.sqlite3");
        make_mp3(&audio);
        png_fixture(&image);
        embed_cover(&audio, &image, false).unwrap();

        let result = fetch_cover(&audio, &cache, Duration::ZERO, true).unwrap();

        assert!(result.already_present);
        assert!(!cache.exists());
    }

    #[test]
    fn dry_run_cover_fetch_does_not_make_network_requests() {
        let temp = tempfile::tempdir().unwrap();
        let audio = temp.path().join("track.mp3");
        let cache = temp.path().join("cache.sqlite3");
        make_mp3(&audio);
        write_tags(
            &audio,
            &TagUpdates::from([
                ("artist".to_owned(), Some("Artista".to_owned())),
                ("title".to_owned(), Some("Tema".to_owned())),
            ]),
            false,
        )
        .unwrap();

        let result = fetch_cover(&audio, &cache, Duration::ZERO, true).unwrap();

        assert!(result.dry_run);
        assert!(!result.found);
        assert!(!cache.exists());
    }

    #[test]
    fn embeds_extracts_and_removes_cover_without_ffmpeg() {
        let temp = tempfile::tempdir().unwrap();
        let audio = temp.path().join("track.mp3");
        let image = temp.path().join("cover.png");
        let extracted = temp.path().join("extracted.png");
        make_mp3(&audio);
        png_fixture(&image);

        assert!(embed_cover(&audio, &image, false).unwrap().changed);
        assert!(
            find_missing_covers(std::slice::from_ref(&audio))
                .unwrap()
                .is_empty()
        );
        assert_eq!(cover_extension(&audio).unwrap(), Some("png"));
        assert!(extract_cover(&audio, &extracted, false).unwrap().is_some());
        assert_eq!(
            image::guess_format(&std::fs::read(extracted).unwrap()).unwrap(),
            ImageFormat::Png
        );
        assert!(remove_covers(&audio, false).unwrap().changed);
        assert_eq!(find_missing_covers(&[audio]).unwrap().len(), 1);
    }

    #[test]
    fn copies_embedded_cover_between_audio_files_without_ffmpeg() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("source.mp3");
        let destination = temp.path().join("destination.mp3");
        let image = temp.path().join("cover.png");
        make_mp3(&source);
        make_mp3(&destination);
        png_fixture(&image);
        embed_cover(&source, &image, false).unwrap();

        assert!(copy_cover(&source, &destination).unwrap());
        assert!(
            find_missing_covers(std::slice::from_ref(&destination))
                .unwrap()
                .is_empty()
        );
        assert!(!copy_cover(&source, &destination).unwrap());
    }

    #[test]
    fn resize_respects_bounds_and_dry_run_does_not_write() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("cover.png");
        let destination = temp.path().join("small.png");
        png_fixture(&source);
        let result = resize_cover(&source, &destination, 4, 4, 90, true).unwrap();
        assert_eq!(result.output_dimensions, (4, 4));
        assert!(!destination.exists());
    }
}
