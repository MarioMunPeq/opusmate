use std::path::Path;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OutputFormat {
    Opus,
    Mp3,
    Aac,
    Flac,
}

impl OutputFormat {
    pub const ALL: [Self; 4] = [Self::Opus, Self::Mp3, Self::Aac, Self::Flac];

    pub const fn extension(self) -> &'static str {
        match self {
            Self::Opus => "opus",
            Self::Mp3 => "mp3",
            Self::Aac => "m4a",
            Self::Flac => "flac",
        }
    }

    pub const fn is_lossless(self) -> bool {
        matches!(self, Self::Flac)
    }

    pub const fn ffmpeg_codec(self) -> &'static str {
        match self {
            Self::Opus => "libopus",
            Self::Mp3 => "libmp3lame",
            Self::Aac => "aac",
            Self::Flac => "flac",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AudioFormat {
    Mp3,
    M4a,
    Flac,
    Wav,
    Ogg,
    Wma,
    Aac,
    Opus,
    Ape,
    Aiff,
}

impl AudioFormat {
    pub fn from_path(path: &Path) -> Option<Self> {
        let extension = path.extension()?.to_str()?.to_ascii_lowercase();
        match extension.as_str() {
            "mp3" => Some(Self::Mp3),
            "m4a" => Some(Self::M4a),
            "flac" => Some(Self::Flac),
            "wav" => Some(Self::Wav),
            "ogg" => Some(Self::Ogg),
            "wma" => Some(Self::Wma),
            "aac" => Some(Self::Aac),
            "opus" => Some(Self::Opus),
            "ape" => Some(Self::Ape),
            "aif" | "aiff" => Some(Self::Aiff),
            _ => None,
        }
    }

    pub const fn is_lossless(self) -> bool {
        matches!(self, Self::Flac | Self::Wav | Self::Ape | Self::Aiff)
    }

    pub const fn extension(self) -> &'static str {
        match self {
            Self::Mp3 => "mp3",
            Self::M4a => "m4a",
            Self::Flac => "flac",
            Self::Wav => "wav",
            Self::Ogg => "ogg",
            Self::Wma => "wma",
            Self::Aac => "aac",
            Self::Opus => "opus",
            Self::Ape => "ape",
            Self::Aiff => "aiff",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_supported_audio_extensions_case_insensitively() {
        assert_eq!(
            AudioFormat::from_path(Path::new("Track.MP3")),
            Some(AudioFormat::Mp3)
        );
        assert_eq!(
            AudioFormat::from_path(Path::new("track.aiff")),
            Some(AudioFormat::Aiff)
        );
        assert_eq!(AudioFormat::from_path(Path::new("document.txt")), None);
    }
}
