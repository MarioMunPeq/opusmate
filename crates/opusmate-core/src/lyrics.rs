use std::path::Path;
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::{CoreError, Result};

const LRCLIB_API: &str = "https://lrclib.net/api/get";
const USER_AGENT: &str = "OpusMate/0.10.1 (https://github.com/MarioMunPeq/opusmate)";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricsRecord {
    pub track_name: String,
    pub artist_name: String,
    pub album_name: Option<String>,
    pub duration: f64,
    pub instrumental: bool,
    pub plain_lyrics: Option<String>,
    pub synced_lyrics: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct CachedLyrics {
    cached_unix_seconds: u64,
    record: Option<LyricsRecord>,
}

pub fn find_lyrics(
    title: &str,
    artist: &str,
    album: Option<&str>,
    duration_seconds: Option<f64>,
    cache_dir: &Path,
) -> Result<Option<LyricsRecord>> {
    find_lyrics_at(
        LRCLIB_API,
        title,
        artist,
        album,
        duration_seconds,
        cache_dir,
    )
}

/// Elige la letra que se incrusta en el archivo: prefiere la versión
/// sincronizada (LRC con marcas de tiempo) y recurre a la plana si no existe.
pub fn lyrics_for_embedding(record: &LyricsRecord) -> Option<String> {
    let non_empty = |text: &Option<String>| {
        text.as_deref()
            .filter(|value| !value.trim().is_empty())
            .map(str::to_owned)
    };
    non_empty(&record.synced_lyrics).or_else(|| non_empty(&record.plain_lyrics))
}

fn find_lyrics_at(
    endpoint: &str,
    title: &str,
    artist: &str,
    album: Option<&str>,
    duration_seconds: Option<f64>,
    cache_dir: &Path,
) -> Result<Option<LyricsRecord>> {
    let title = title.trim();
    let artist = artist.trim();
    if title.is_empty() || artist.is_empty() {
        return Ok(None);
    }
    let key = blake3::hash(
        format!(
            "{}\0{}\0{}\0{}",
            title.to_lowercase(),
            artist.to_lowercase(),
            album.unwrap_or_default().trim().to_lowercase(),
            duration_seconds
                .map(|value| value.round() as i64)
                .unwrap_or_default()
        )
        .as_bytes(),
    );
    let cache_path = cache_dir
        .join("lyrics")
        .join(format!("{}.json", key.to_hex()));
    if let Ok(contents) = std::fs::read(&cache_path)
        && let Ok(cached) = serde_json::from_slice::<CachedLyrics>(&contents)
    {
        let age = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs()
            .saturating_sub(cached.cached_unix_seconds);
        let max_age = if cached.record.is_some() {
            30 * 24 * 60 * 60
        } else {
            24 * 60 * 60
        };
        if age <= max_age {
            return Ok(cached.record);
        }
    }

    rate_limit();
    let client = reqwest::blocking::Client::builder()
        .user_agent(USER_AGENT)
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|error| {
            CoreError::InvalidInput(format!(
                "No se pudo preparar la búsqueda de letras: {error}"
            ))
        })?;
    let mut request = client
        .get(endpoint)
        .query(&[("track_name", title), ("artist_name", artist)]);
    if let Some(album) = album.map(str::trim).filter(|album| !album.is_empty()) {
        request = request.query(&[("album_name", album)]);
    }
    if let Some(duration) =
        duration_seconds.filter(|duration| duration.is_finite() && *duration > 0.0)
    {
        request = request.query(&[("duration", &duration.round().to_string())]);
    }
    let response = request.send().map_err(|error| {
        CoreError::InvalidInput(format!(
            "No se pudo conectar con LRCLIB para buscar letras: {error}"
        ))
    })?;
    let result = if response.status() == reqwest::StatusCode::NOT_FOUND {
        None
    } else {
        Some(
            response
                .error_for_status()
                .map_err(|error| {
                    CoreError::InvalidInput(format!(
                        "LRCLIB no pudo completar la búsqueda: {error}"
                    ))
                })?
                .json::<LyricsRecord>()
                .map_err(|error| {
                    CoreError::InvalidInput(format!(
                        "LRCLIB devolvió una respuesta no válida: {error}"
                    ))
                })?,
        )
    };
    if let Some(parent) = cache_path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| {
            CoreError::InvalidInput(format!("No se pudo crear la caché de letras: {error}"))
        })?;
    }
    let cached = CachedLyrics {
        cached_unix_seconds: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs(),
        record: result.clone(),
    };
    let contents = serde_json::to_vec(&cached).map_err(|error| {
        CoreError::InvalidInput(format!(
            "No se pudo guardar la respuesta de letras: {error}"
        ))
    })?;
    std::fs::write(&cache_path, contents).map_err(|error| {
        CoreError::InvalidInput(format!("No se pudo guardar la caché de letras: {error}"))
    })?;
    Ok(result)
}

fn rate_limit() {
    static LAST_REQUEST: OnceLock<Mutex<Option<Instant>>> = OnceLock::new();
    let last = LAST_REQUEST.get_or_init(|| Mutex::new(None));
    if let Ok(mut previous) = last.lock() {
        if let Some(previous) = *previous {
            let remaining = Duration::from_millis(500).saturating_sub(previous.elapsed());
            if !remaining.is_zero() {
                thread::sleep(remaining);
            }
        }
        *previous = Some(Instant::now());
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    use super::*;

    fn record(synced: Option<&str>, plain: Option<&str>) -> LyricsRecord {
        LyricsRecord {
            track_name: "Example".to_owned(),
            artist_name: "Artist".to_owned(),
            album_name: None,
            duration: 180.0,
            instrumental: false,
            plain_lyrics: plain.map(str::to_owned),
            synced_lyrics: synced.map(str::to_owned),
        }
    }

    #[test]
    fn prefers_synced_lyrics_and_falls_back_to_plain() {
        let synced = "[00:12.34]First line\n[00:17.80]Second line";
        assert_eq!(
            lyrics_for_embedding(&record(Some(synced), Some("Plain"))).as_deref(),
            Some(synced)
        );
        assert_eq!(
            lyrics_for_embedding(&record(None, Some("Plain"))).as_deref(),
            Some("Plain")
        );
        assert_eq!(
            lyrics_for_embedding(&record(Some("  \n "), Some("Plain"))).as_deref(),
            Some("Plain")
        );
        assert_eq!(lyrics_for_embedding(&record(None, None)), None);
    }

    #[test]
    fn fetches_and_caches_lyrics_without_repeating_the_request() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0; 2048];
            let size = stream.read(&mut request).unwrap();
            let request = String::from_utf8_lossy(&request[..size]);
            assert!(request.contains("track_name=Example"));
            assert!(request.contains("artist_name=Artist"));
            assert!(request.contains("album_name=Album"));
            let body = r#"{"trackName":"Example","artistName":"Artist","albumName":"Album","duration":180.0,"instrumental":false,"plainLyrics":"First line\\nSecond line","syncedLyrics":null}"#;
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            )
            .unwrap();
        });
        let temp = tempfile::tempdir().unwrap();
        let endpoint = format!("http://{address}/api/get");
        let first = find_lyrics_at(
            &endpoint,
            "Example",
            "Artist",
            Some("Album"),
            Some(180.0),
            temp.path(),
        )
        .unwrap()
        .unwrap();
        let second = find_lyrics_at(
            &endpoint,
            "Example",
            "Artist",
            Some("Album"),
            Some(180.0),
            temp.path(),
        )
        .unwrap()
        .unwrap();
        server.join().unwrap();
        assert_eq!(first, second);
        assert_eq!(
            first.plain_lyrics.as_deref(),
            Some("First line\\nSecond line")
        );
    }
}
