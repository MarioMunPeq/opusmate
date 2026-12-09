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
| 2. Comandos Tauri | Parcial | Escaneo/listado/estadísticas y conversión individual usan `spawn_blocking`; evento de inicio/fin y cancelación de FFmpeg. Falta progreso detallado/ETA y ampliar los comandos. |
| 3. Interfaz React | Parcial | Biblioteca y conversión conectadas; las otras seis secciones siguen como placeholders. Tabla limitada a 500 filas, sin virtualización; faltan A/B, arrastrar/soltar y ajustes integrados. |
| 4. Limpieza y cierre | Hecha | README, contribución, changelog, CI y workflow NSIS actualizados. Se retiraron código, pruebas y artefactos del legado; build del instalador y smoke test de inicio correctos. |

## Portado y pendientes

- `rules.example.toml` se conserva en formato compartido. Rust carga patrones de
  `[cleanup]`, whitelist y umbral de `[watermarks]`, y normalización de `[text]`.
- Los tests de Rust usan audio/tag fixtures pequeños y HTTP local simulado; no
  requieren un binario FFmpeg instalado.
- Se eliminaron la CLI y los scripts de compilación anteriores, el paquete de
  aplicación y sus tests, los entornos/cachés, los artefactos de empaquetado y
  los benchmarks auxiliares.
- Las funciones del core no están todas expuestas en la app. La paridad de CLI
  no significa paridad de interfaz.
- FFmpeg todavía no se distribuye como sidecar; la documentación exige
  encontrarlo en `PATH`. Antes de redistribuirlo hay que resolver empaquetado y
  avisos/licencia LGPL/GPL.
- El instalador NSIS de Windows se compiló y se verificó que el ejecutable
  iniciado permanece activo. El proceso de prueba se cerró después.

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

- `cargo test --workspace`: 70 core + 5 CLI, todo correcto.
- `cargo clippy --workspace --all-targets -- -D warnings`: correcto.
- `cargo fmt --all -- --check`: correcto.
- `cargo build --release --workspace`: correcto.
- `npm ci`, `npm run lint` y `npm run build`: correctos con el lockfile actual.
- `npm run tauri build`: generó el instalador NSIS.
- La búsqueda final no encontró fuentes ni referencias a las herramientas de
  desarrollo y empaquetado retiradas.
