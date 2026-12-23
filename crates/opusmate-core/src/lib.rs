//! Lógica reutilizable de opusmate, independiente de CLI y Tauri.

pub mod audio_analysis;
pub mod backup;
pub mod bitrate;
pub mod compare;
pub mod config;
pub mod convert;
pub mod covers;
pub mod cue;
pub mod duplicates;
pub mod error;
pub mod formats;
pub mod library;
pub mod lyrics;
pub mod message;
pub mod metadata;
pub mod metatags;
pub mod naming;
pub mod organize;
pub mod paths;
pub mod pipeline;
pub mod playlist;
pub mod process;
pub mod progress;
pub mod r128;
pub mod reports;
pub mod selection;
pub mod visuals;
pub mod watermarks;

pub use error::{CoreError, Result};
pub use message::Message;
