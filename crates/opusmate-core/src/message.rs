use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};

/// Mensaje apto para la interfaz: el núcleo devuelve una clave estable y sus
/// parámetros; el frontend decide el idioma y el formato numérico.
///
/// `fallback` conserva el texto en español para la CLI, los registros y los
/// consumidores antiguos. No se serializa a JSON.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Message {
    pub key: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub params: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count: Option<u64>,
    #[serde(default, skip_serializing, skip_deserializing)]
    fallback: String,
}

impl Message {
    pub fn new(key: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            ..Self::default()
        }
    }

    pub fn with(mut self, name: impl Into<String>, value: impl fmt::Display) -> Self {
        self.params.insert(name.into(), value.to_string());
        self
    }

    /// Marca el mensaje como plural. El frontend usará `Intl.PluralRules`.
    pub fn counted(mut self, count: u64) -> Self {
        self.count = Some(count);
        self.params.insert("count".to_owned(), count.to_string());
        self
    }

    /// Texto en español para la CLI y los registros.
    pub fn es(mut self, text: impl Into<String>) -> Self {
        self.fallback = text.into();
        self
    }

    pub fn text(&self) -> &str {
        if self.fallback.is_empty() {
            &self.key
        } else {
            &self.fallback
        }
    }

    pub fn is_empty(&self) -> bool {
        self.key.is_empty()
    }
}

impl fmt::Display for Message {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.text())
    }
}

/// Clave genérica para detalles técnicos que no tienen traducción propia.
pub fn detail_message(detail: impl fmt::Display) -> Message {
    let text = detail.to_string();
    Message::new("error.detail").with("detail", &text).es(text)
}
