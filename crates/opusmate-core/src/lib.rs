//! Lógica reutilizable de opusmate, independiente de CLI y Tauri.

pub mod bitrate;
pub mod error;
pub mod formats;
pub mod library;

pub use error::{CoreError, Result};
