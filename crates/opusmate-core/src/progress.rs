//! Progreso y cancelación cooperativa para operaciones largas.
//!
//! La app Tauri implementa `ProgressSink` para emitir eventos a la interfaz.
//! La CLI puede usar `NoProgress` sin cambiar la lógica del núcleo.

use std::path::Path;

/// Receptor de progreso. Debe ser barato y seguro entre hilos.
pub trait ProgressSink: Send + Sync {
    /// Informa de `done` elementos completados de `total` y del actual.
    ///
    /// `total == 0` significa que todavía no se conoce el total.
    fn update(&self, done: usize, total: usize, current: &Path);

    /// Informa de la fase actual ("Abriendo base de datos…", "Leyendo
    /// etiquetas…"). Se usa para que la interfaz muestre algo útil mientras
    /// todavía no hay progreso numérico.
    fn stage(&self, _label: &str) {}

    /// Indica si el usuario pidió cancelar.
    fn is_cancelled(&self) -> bool {
        false
    }
}

/// Implementación silenciosa para CLI y tests.
pub struct NoProgress;

impl ProgressSink for NoProgress {
    fn update(&self, _done: usize, _total: usize, _current: &Path) {}
}
