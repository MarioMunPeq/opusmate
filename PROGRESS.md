# Progreso de OpusMate

Actualizado: 2026-12-10

## Alcance y decisiones

- La fuente anterior estaba en `src/opusmate/` y `tests/`. Se auditó antes de
  eliminarla.
- El repositorio final debe contener solo Rust + Tauri 2 + React/TypeScript.
- `opusmate-core` no depende de Tauri; la CLI y la app son consumidores.
- No se hacen commits ni `git add`.
- ReplayGain mediante `rsgain` se descarta: R128 para Opus es la vía mantenida.
- El acelerador Rust adicional para hash/escaneo no se justifica con las
  mediciones locales. La conversión está dominada principalmente por FFmpeg.

## Matriz de paridad auditada

La implementación y los tests listados aquí corresponden a los módulos Rust
antes de retirar el árbol anterior. Se incorporaron casos de prueba focalizados
al core y se añadieron tests que cargan el TOML compartido desde ambos módulos
de reglas.

| Función anterior | Implementación Rust | Tests Rust |
|---|---|---|
| Conversión y formatos | `crates/opusmate-core/src/convert.rs`, `formats.rs`, `pipeline.rs`; CLI y comando Tauri | `convert`, `formats`, `pipeline` |
| Bitrate inteligente | `bitrate.rs`, CLI `convert` | `bitrate` |
| Detección de falsos lossless | `audio_analysis.rs`, `library.rs`, CLI `scan` | señales sintéticas y escaneo |
| Marcas de agua y reglas | `watermarks.rs`; CLI `watermarks` | patrones, whitelist, repetición y carga del TOML |
| Limpieza configurable | `watermarks.rs` combina `[cleanup]` y `[watermarks]` | patrón y campos del `rules.example.toml` |
| Metadatos | `metadata.rs`, `metatags.rs`; CLI `metadata` | edit/autofill/normalize/incomplete/prune/rename |
| Carátulas | `covers.rs`; CLI `covers` y conversión | embed/extract/remove/resize/fetch/caché |
| Duplicados | `duplicates.rs`; CLI `duplicates` | hash, duración, `fpcalc` ausente y movimiento recuperable |
| Renombrado | `naming.rs`, `metadata.rs`, `config.rs` | plantilla, `feat.`, seguridad Windows y colisiones |
| Organización | `organize.rs`; CLI `organize` | plantillas, colisiones y dry-run |
| Playlists | `playlist.rs`; CLI `playlist` | M3U/M3U8 y dry-run |
| División CUE | `cue.rs`; CLI `cue split` | parser, tiempos, Opus directo y dry-run |
| Comparador | `compare.rs`, `audio_analysis.rs`; CLI `compare` | tamaño, ahorro, LUFS y espectro |
| Biblioteca SQLite | `library.rs`; CLI y comandos Tauri scan/list/stats | incremental, migración, caché y ahorro |
| Normalización R128 | `r128.rs`, `convert.rs`; CLI `normalize` | Q7.8, CRC Ogg y objetivos LUFS |
| Backups/restauración | `backup.rs`; CLI `backup`, `backups`, `restore` | manifiesto, restauración y dry-run |
| Configuración | `config.rs`; CLI `config` y conversión | persistencia, defaults y validación |
| Informes | `reports.rs`; CLI `--report` | JSON/CSV, escaping y dry-run |

## Estado por etapas

| Etapa | Estado | Resultado / pendiente |
|---|---|---|
| 0. Auditoría | Hecha | Auditados módulos, tests, README y reglas. Se identificaron 32 módulos y 31 archivos de tests anteriores. |
| 1. Núcleo + CLI | Hecha | Funciones de la matriz disponibles en core y CLI. Última validación: 70 tests core + 5 CLI; clippy estricto y fmt correctos. |
| 2. Comandos Tauri | Hecha | Operaciones de herramientas, biblioteca paginada, conversión con cancelación y eventos por archivo; permisos de vista previa limitados a audios seleccionados. |
| 3. Interfaz React | Hecha | Herramientas del core, biblioteca paginada/filtrada/virtualizada, comparación A/B con forma de onda y espectro, miniaturas de carátulas, progreso global y ajustes están conectados. |
| 4. Limpieza y cierre | Hecha | CI/release NSIS, descarga de FFmpeg LGPL al compilar, recurso/licencia empaquetados; instalador reconstruido e inicio verificado. |

### Continuación de interfaz

| Etapa | Estado | Resultado / pendiente |
|---|---|---|
| 1. Selección de archivos y carpetas | Hecha | `tauri-plugin-dialog`, análisis recursivo en `opusmate-core`, rutas compartidas entre secciones, recents en almacenamiento local, memoria de salida, carpeta `opus`, contador/tamaño/ignorados, validación de rutas escritas y mostrar resultados en el explorador. |
| 2. Secciones completas | Hecha | Comparar, marcas de agua, metadatos, carátulas, duplicados, playlists, CUE, organizar, corruptos e informes tienen análisis/aplicación conectados, con miniaturas seleccionables, forma de onda/espectro y progreso global con velocidad y ETA. |
| 3. Pulido | Hecha | Ctrl+K, atajos, tema, guía inicial, toasts con deshacer, biblioteca virtualizada, navegación accesible y persistencia de tamaño/posición de ventana. |
| 4. FFmpeg y distribución | Hecha | Se descarga FFmpeg LGPL 8.1 en preparación del build, se empaqueta como recurso con su aviso, se respeta la ruta configurable y existe fallback a PATH. CI/release NSIS configurados; instalador e inicio verificados localmente. |

## Cierre 0.3.0

| Etapa | Estado | Resultado |
|---|---|---|
| CI multiplataforma | Hecha | Ubuntu valida solo `opusmate-core` y `opusmate-cli`; un job de `windows-latest` prepara FFmpeg y ejecuta clippy, tests, lint y build del workspace completo. `build.rs` crea recursos provisionales para que cargo compile sin depender del orden. |
| Conversión segura | Hecha | Resumen con convertidos/omitidos/fallidos y motivo por archivo; los Opus que no mejoran su bitrate se omiten para no recodificar; si no hay convertidos el aviso es informativo; la vista previa avisa de los Opus ya presentes y el origen muestra la selección compartida. |
| 0A. Rutas Windows | Hecha | `paths.rs` centraliza `dunce::canonicalize`, limpieza de `\\?\`/`\\?\UNC\` y `to_display`; usado en selección, biblioteca, pipeline, backup, conversión, organización, playlists y Tauri. Tests de espacios, tildes y rutas verbatim. Tablas con nombre corto, tooltip, columna «Ubicación» y diff de renombrado. |
| 0B. Progreso global | Hecha | `ProgressSink` en core y `task-progress` en Tauri con tarea, actual, completados/total, %, velocidad, ETA y cancelación. Barra global a los 300 ms, visible en todas las secciones, resumen final con deshacer. Botones con spinner/desactivados y tablas virtualizadas. |
| 1. Sin consola | Hecha | `windows_subsystem` en release y `CREATE_NO_WINDOW` para FFmpeg, ffprobe, fpcalc y explorador mediante `process.rs`. |
| 2. Portátil | Hecha | `storage.rs` decide `./data` con `portable.flag` o carpeta `data`, o AppData si no. Configuración, SQLite, caché, backups y estado de ventana usan esa raíz. `npm run build:portable` genera `OpusMate-portable.zip`; release publica portátil como principal y NSIS como alternativa. |
| 3. Interfaz | Hecha | Biblioteca unificada en un bloque con selector, arrastre y un botón; contadores reales o «—»; sidebar con datos; layout sin desbordamiento horizontal; tablas con scroll interno; tamaño/posición persistidos. |
| 4. Pendientes | Hecha | Forma de onda y espectro medio en Comparar; miniaturas seleccionables en Carátulas; biblioteca virtualizada; análisis > aplicar con confirmación y deshacer en las herramientas. |
| 5. Cierre | Hecha | Versión 0.3.0, README y CHANGELOG actualizados, validación completa y builds de release/portátil. |

## Portado y pendientes

- `rules.example.toml` se conserva en formato compartido. Rust carga patrones de
  `[cleanup]`, whitelist y umbral de `[watermarks]`, y normalización de `[text]`.
- Los tests de Rust usan audio/tag fixtures pequeños y HTTP local simulado; no
  requieren un binario FFmpeg instalado.
- La selección recursiva del core está cubierta con fixtures temporales para
  extensiones compatibles, archivos ignorados, deduplicación, acentos, espacios,
  tamaño total y rutas inexistentes.
- Se eliminaron la CLI y los scripts de compilación anteriores, el paquete de
  aplicación y sus tests, los entornos/cachés, los artefactos de empaquetado y
  los benchmarks auxiliares.
- La vista comparativa ya dibuja forma de onda y espectro medio; la cola global
  informa velocidad y ETA reales del conjunto y el archivo actual.
- FFmpeg se descarga desde FFmpeg-Builds durante la preparación del build. El
  binario no se guarda en Git; el portátil y el instalador incluyen
  `FFMPEG-LICENSE.txt`. Antes de una publicación pública debe verificarse la
  obligación de distribuir fuentes/avisos para el paquete y sus componentes
  exactos.
- El A/B usa el protocolo de recursos con scope vacío al inicio; solo las
  pistas aceptadas por el selector compartido se autorizan dinámicamente.
- El instalador NSIS se instaló en una carpeta temporal; se verificaron
  `ffmpeg.exe -version` y que OpusMate abre y permanece activo. Después se
  detuvo el proceso y se desinstaló la copia de prueba.

## Rendimiento local orientativo

| Operación | Resultado |
|---|---:|
| SHA-256 de 32 MiB | ~22 ms |
| BLAKE3 de 32 MiB | ~10,4 ms |
| Escaneo frío de 40 archivos | ~34,5 ms |
| Escaneo incremental de los mismos archivos | ~5,4 ms |
| WAV → Opus mediante FFmpeg | ~48 ms |

No se afirma una aceleración total frente al flujo anterior; el códec externo
domina el tiempo de conversión.

## Última validación

- `cargo test --workspace`: 81 core + 5 CLI + 4 app, todo correcto.
- `cargo clippy --workspace --all-targets -- -D warnings`: correcto.
- `cargo fmt --all -- --check`: correcto.
- `npm run lint` y `npm run build`: correctos.
- `cargo check -p opusmate-app` funciona sin los recursos de FFmpeg: `build.rs`
  crea marcadores y `prepare:ffmpeg` los reemplaza antes de empaquetar.
- `npm run prepare:ffmpeg`: binario y aviso LGPL preparados; FFmpeg n8.1.4.
- `npm run build:portable`: genera `OpusMate-portable.zip` con ejecutable,
  FFmpeg, licencia, `LEEME.txt` y `portable.flag`.
- `npm run tauri build --bundles nsis`: genera
  `target\release\bundle\nsis\OpusMate_0.3.0_x64-setup.exe` (45.53 MiB).
- El paquete portátil se probó extrayéndolo en otra carpeta y comprobando que
  abre sin consola y crea `./data` con configuración y SQLite.
- El instalador NSIS 0.3.0 se instaló en silencio en una carpeta temporal,
  arrancó correctamente y se desinstaló sin dejar el ejecutable.
