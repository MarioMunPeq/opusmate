# Progreso de OpusMate

Actualizado: 2026-12-09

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
| 3. Interfaz React | Parcial | Herramientas del core, biblioteca con paginación/filtros/orden, comparación A/B y ajustes están conectados. Quedan waveform/espectrograma, throughput en vivo y algunos detalles de cobertura visual. |
| 4. Limpieza y cierre | Hecha | CI/release NSIS, descarga de FFmpeg LGPL al compilar, recurso/licencia empaquetados; instalador reconstruido e inicio verificado. |

### Continuación de interfaz

| Etapa | Estado | Resultado / pendiente |
|---|---|---|
| 1. Selección de archivos y carpetas | Hecha | `tauri-plugin-dialog`, análisis recursivo en `opusmate-core`, rutas compartidas entre secciones, recents en almacenamiento local, memoria de salida, carpeta `opus`, contador/tamaño/ignorados, validación de rutas escritas y mostrar resultados en el explorador. |
| 2. Secciones completas | Parcial | Comparar, marcas de agua, metadatos, carátulas, duplicados, playlists, CUE, organizar, corruptos e informes tienen análisis/aplicación conectados. Faltan miniaturas seleccionables de búsqueda online y waveform/espectrograma; la cola muestra ETA aproximado, no velocidad instantánea. |
| 3. Pulido | Parcial | Ctrl+K, atajos, tema, guía inicial, toasts, biblioteca virtualizada y navegación accesible implementados. Falta persistir tamaño/posición de ventana y completar revisión de tooltips/teclado en escritorio. |
| 4. FFmpeg y distribución | Hecha | Se descarga FFmpeg LGPL 8.1 en preparación del build, se empaqueta como recurso con su aviso, se respeta la ruta configurable y existe fallback a PATH. CI/release NSIS configurados; instalador e inicio verificados localmente. |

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
- Las funciones principales del core están expuestas en la app; la vista
  comparativa aún no dibuja waveform/espectrograma y la cola no informa
  throughput instantáneo (el ETA es aproximado por archivos completados).
- FFmpeg se descarga desde FFmpeg-Builds durante la preparación del build. El
  binario no se guarda en Git; el instalador incluye `FFMPEG-LICENSE.txt`.
  Antes de una publicación pública debe verificarse la obligación de
  distribuir fuentes/avisos para el paquete y sus componentes exactos.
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

- `cargo test --workspace`: 73 core + 5 CLI + 2 app, todo correcto.
- `cargo clippy --workspace --all-targets -- -D warnings`: correcto.
- `cargo fmt --all -- --check`: correcto.
- `npm run lint` y `npm run build`: correctos.
- `npm run prepare:ffmpeg`: descargó y validó el binario y aviso LGPL; FFmpeg
  respondió con su versión n8.1.4.
- `npm run tauri build`: generó el instalador NSIS de 45.46 MiB con FFmpeg
  incluido; el instalador se probó instalándolo y arrancando la app.
- La búsqueda final no encontró fuentes ni referencias a las herramientas de
  desarrollo y empaquetado retiradas.
