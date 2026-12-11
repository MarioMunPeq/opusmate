# Changelog

## 0.3.0

- CI separada por plataforma: Linux valida el núcleo y la CLI; Windows prepara
  FFmpeg y valida la app Tauri completa. Los recursos provisionales de `build.rs`
  permiten `cargo check` sin ejecutar antes `prepare:ffmpeg`.
- Convertir no recodifica archivos Opus cuyo bitrate no mejora, informa de
  convertidos/omitidos/fallidos con motivo por archivo y usa un aviso
  informativo cuando no se convirtió nada. La vista previa avisa de los Opus ya
  presentes y el origen muestra la selección compartida.
- Rutas de Windows normalizadas: se elimina el prefijo verbatim `\\?\` en el
  núcleo, los comandos externos y la interfaz, con pruebas de espacios, tildes y
  rutas verbatim.
- Las tablas muestran solo el nombre del archivo; la ruta completa queda en el
  tooltip y en la columna opcional «Ubicación». El renombrado resalta únicamente
  la parte que cambia.
- Progreso global en segundo plano para escaneo, análisis, aplicación y
  conversión: tarea, archivo actual, completados/total, porcentaje, velocidad,
  ETA y cancelación real. La barra aparece tras 300 ms y se ve desde cualquier
  sección; el aviso final incluye tiempo y acción de deshacer.
- Vista previa virtualizada para miles de filas, biblioteca virtualizada y
  contadores reales con «—» cuando aún no hay datos.
- Comparar dibuja forma de onda y espectro medio; Carátulas muestra miniaturas
  seleccionables de las imágenes embebidas.
- Biblioteca unifica la importación y el escaneo en un solo bloque, con selector
  nativo, arrastre y un único botón «Analizar biblioteca».
- La ventana recuerda tamaño y posición.
- Build de escritorio sin consola: `windows_subsystem` y `CREATE_NO_WINDOW`
  centralizado para FFmpeg, ffprobe, fpcalc y el explorador.
- Modo portátil: si existe `portable.flag` o una carpeta `data` junto al
  ejecutable, configuración, SQLite, caché, copias y estado de ventana se
  guardan en `./data`. Nuevo `npm run build:portable`, que genera
  `OpusMate-portable.zip` con FFmpeg y su licencia.
- La release publica el paquete portátil como descarga principal y el instalador
  NSIS como alternativa, con aviso de SmartScreen en el README.

## 0.2.0

- Reescritura del núcleo como crate Rust independiente, con CLI y app Tauri 2.
- Conversión a Opus, MP3, AAC y FLAC; límite de bitrate, modo automático y
  detección espectral de posibles fuentes con pérdida.
- Biblioteca SQLite incremental, metadatos, carátulas, marcas de agua,
  duplicados recuperables, playlists, organización, división CUE, informes y
  copias de seguridad.
- Normalización R128 con ganancia Q7.8 en OpusHead.
- Interfaz React/TypeScript con herramientas conectadas al núcleo, biblioteca
  paginada y filtrable y tareas Tauri fuera del hilo de UI.
- El instalador prepara FFmpeg LGPL automáticamente; permite seleccionar un
  ejecutable propio y conserva el fallback a PATH.
- CI para Rust y frontend; flujo de publicación de instalador NSIS en Windows.

## 0.1.0

- Versión inicial de OpusMate.
