# Changelog

## 0.2.0

- Reescritura del núcleo como crate Rust independiente, con CLI y app Tauri 2.
- Conversión a Opus, MP3, AAC y FLAC; límite de bitrate, modo automático y
  detección espectral de posibles fuentes con pérdida.
- Biblioteca SQLite incremental, metadatos, carátulas, marcas de agua,
  duplicados recuperables, playlists, organización, división CUE, informes y
  copias de seguridad.
- Normalización R128 con ganancia Q7.8 en OpusHead.
- Interfaz React/TypeScript inicial y tareas Tauri fuera del hilo de UI.
- CI para Rust y frontend; flujo de publicación de instalador NSIS en Windows.

## 0.1.0

- Versión inicial de OpusMate.
