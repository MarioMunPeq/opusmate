# Progreso de OpusMate

Actualizado: 2026-12-24

## Navegación lateral

- El rail muestra las operaciones en grupos desplegados inicialmente. Letras online y búsqueda de carátulas tienen acceso directo, además de todas las herramientas de metadatos, carátulas y organización/informes.
- El selector de operación se retiró del inspector. La operación se cambia desde el rail; a la derecha quedan sus opciones y vista previa. Se ajustó el rail para teclado, lector de pantalla y anchuras pequeñas.
- Playwright cubre también que los accesos online estén visibles y abran la operación correcta. `npm run lint` y `npm run build` pasan; E2E reportó 3 escenarios correctos.

## Estabilidad de tareas y seguridad

- Las colas de conversión se guardan en `pending-conversion.json`; conservan las opciones y los archivos aún pendientes después de cerrar la app. El aviso de cola pendiente aparece en Convertir; también hay pausa entre archivos y reintento de fallidos.
- El modo de simulación global impide aplicar operaciones de herramientas y evita crear conversiones; muestra los destinos previstos como omitidos por simulación.
- El historial aplica retención configurable (30 días por defecto) y permite deshacer por archivo, tanto resultados creados como cambios respaldados.
- La inicialización de SQLite se serializa y la prueba concurrente de primera apertura pasa. El aviso original `SQLite unable to open database file` sigue pendiente de confirmación manual en una ventana Tauri.
- Playwright cubre navegación entre Biblioteca/Ajustes y el control de tema; ambos E2E pasan localmente y CI instala Chromium en el runner. No se versionan navegadores ni binarios.
- Validación: `cargo fmt`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked` (130 pruebas), lint/build frontend y 2 E2E Playwright correctos.

## Publicación de la v0.10.1 (Windows)

- La v0.10.1 incluye ajustes visuales y de accesibilidad de escritorio, conserva la navegación izquierda y no cambia las operaciones de audio.
- Las pruebas E2E cubren los estados visuales y de operación con datos sintéticos; las capturas generadas se retiraron del repositorio.

## Publicación de la v0.10.0 (Windows)

- La v0.10.0 reúne la navegación lateral, colas reanudables, historial selectivo,
  simulación, informes detallados y mejoras de claridad visual. Añade E2E de Playwright en CI.
- La v0.9.9 añadió la letra sincronizada: la búsqueda prefiere el texto LRC
  con marcas de tiempo de LRCLIB y lo incrusta intacto en el archivo; si no hay
  versión sincronizada, incrusta la letra normal.
- La v0.9.8 incluye ajustes pequeños de scroll y arranque sobre la base de la
  v0.9.7. Las funciones
  que siguen pendientes pasan a la siguiente versión grande. El producto se
  mantiene solo para Windows 10/11; Linux y macOS
  quedan fuera de alcance.
- La v1.0 será de estabilización: errores, validación de paquetes, licencias,
  instalación, desinstalación, actualización y documentación.
- Informes de herramientas disponibles en HTML autónomo, JSON y CSV. Biblioteca
  exporta pistas y un resumen de ahorro/conteo en los tres formatos.
- Revisión inicial del backend: la conversión usa libopus mediante FFmpeg,
  omite recodificar Opus cuando no mejora el bitrate, y la normalización R128
  limita la ganancia con el pico verdadero. Carátulas se buscan mediante
  MusicBrainz y Cover Art Archive con caché local; falta mejorar la selección
  de coincidencias y ampliar el enriquecimiento de metadatos.
- Línea base antes de los cambios: Clippy y pruebas Rust del workspace pasan;
  frontend `npm run lint` y `npm run build` pasan. Bundle JS principal:
  435,83 KB sin comprimir / 125,06 KB gzip. Tras separar componentes bajo
  demanda, el chunk inicial queda en 394,87 KB / 115,59 KB gzip (−9,4 % de
  bytes iniciales; el total se conserva en chunks que se cargan al necesitarlos).

## Personalización y biblioteca (en curso)

## Funciones y mejoras incluidas en 0.9.7

- Informes de herramientas: se añadió salida HTML autónoma con celdas escapadas y resumen de tamaño registrado; JSON y CSV existentes se mantienen.
- Historial global: las operaciones que pueden revertirse se guardan en `operation-history.json`; la app muestra una línea de tiempo y permite deshacer la última operación reversible. La conversión registra sus salidas para retirarlas al deshacer.
- Biblioteca: muestra el espacio ahorrado y el porcentaje de conversiones registradas, y exporta biblioteca completa con resumen en HTML, JSON o CSV.
- Vigilancia: se añadió monitor recursivo por eventos nativos (notify 8.2.2); los archivos nuevos se convierten al quedar estables, se serializa la cola y se filtran las salidas para que no se conviertan en bucle. Pruebas de compilación y workspace pasan; falta smoke test manual en la ventana Tauri.
- Comparador A/B: el reproductor sincronizado ahora puede igualar el volumen según el delta LUFS ya calculado; limita la atenuación a 24 dB y solo afecta al audio de vista previa.
- Letras: búsqueda manual y opcional en LRCLIB con consulta por título/artista/álbum/duración, caché local y limitación de frecuencia; la interfaz explica qué metadatos salen del equipo, ofrece vista previa y exige Aplicar para incrustarlas (con copia recuperable).
- Perfiles de dispositivo: los perfiles de conversión ya guardaban formato, calidad y carpeta; ahora recuerdan «solo nuevos» y omiten destinos existentes sin sobrescribirlos. Reutiliza el perfil guardado con nombre Móvil, Coche o USB.
- CI: se retiró el job Linux y el workspace completo se valida en Windows, alineado con el soporte del producto.
- Frontend: paneles de uso menos frecuente se cargan bajo demanda. La build actual es 398,79 kB JS inicial / 116,66 kB gzip.
- Verificación actual: `cargo fmt`, Clippy, 126 pruebas Rust, lint/type-check y build frontend pasan; 724 claves están en paridad.
- FFmpeg reducido: compilación fija de FFmpeg 8.1.4 para Windows x64, 5.320.192 bytes frente a 134.102.528 (−96,03 %); se integró el script de build y CI/release usan MSYS2 UCRT64. Pasaron 126 tests Rust usando el nuevo binario, smoke tests de 9 formatos de entrada, las cuatro salidas y `loudnorm`. APE está habilitado pero no se halló un fixture local para probar una conversión real. Los textos LGPL/BSD de FFmpeg, LAME, mpg123 y libopus se empaquetan juntos.
- Se descarta la identificación acústica con AcoustID. También quedan búsqueda de carátulas/metadatos, E2E/benchmarks y manifiestos Windows. La sincronización de perfiles omite destinos existentes; no compara cambios de contenido.

- El conversor permite conservar el nombre original o elegir una plantilla; se
  incluyen formatos rápidos por título, pista/título, pista/artista/título,
  artista/título y artista/álbum/título. La plantilla se recuerda entre
  sesiones; la ayuda incluye campos avanzados y formato de número de pista.
  La vista previa usa el destino real; en navegador sin Tauri muestra un ejemplo.
- «Solo convertir a Opus» conserva el nombre base, las etiquetas y la carátula,
  y desactiva la normalización de volumen y la limpieza.
- Los formatos de nombre propios se guardan en el equipo, se pueden aplicar
  desde Convertir o Ajustes y se pueden quitar; el límite es de 20 formatos.
- Los perfiles de conversión guardan hasta 20 combinaciones completas de
  formato, calidad, normalización, limpieza de etiquetas, carátulas, nombre y
  destino; se aplican desde un desplegable cerrado por defecto.
- Con una carpeta de salida personalizada, se puede conservar la estructura de
  subcarpetas del directorio de origen; la vista previa aplica la misma regla.
- Los escaneos de Biblioteca eliminan las entradas de archivos ausentes dentro
  de la carpeta analizada; al abrir, se vuelve a escanear incrementalmente la
  última carpeta y hasta otras siete carpetas recientes, secuencialmente. Las
  raíces que no están disponibles se omiten sin purgar sus registros. Un
  escaneo manual añade su raíz a la lista para la siguiente apertura.
- La vista previa del nombre aplica el formato de pista con ceros (`{track:03}`)
  igual que el backend. Los nombres de presets largos se recortan y el formulario
  de guardado se ajusta al ancho disponible.
- Al preferir movimiento reducido se desactivan animaciones, transiciones y
  desplazamiento suave en toda la interfaz.
- La interfaz actual se ejecutó en la ventana Tauri y se inspeccionaron
  Convertir, Ajustes y la Biblioteca vacía; la conversión completa queda sin
  validar manualmente porque la inspección no usó archivos de audio del usuario.
  Continúa el pulido visual más amplio y la ampliación de personalización.
- En una ejecución apareció un aviso SQLite `unable to open database file` al
  cargar la Biblioteca. Se serializó la inicialización de estadísticas y la
  publicación de la ruta para evitar lecturas concurrentes al primer arranque;
  queda pendiente confirmar el arreglo en runtime, sin abrir otra ventana.
- El refresco automático cubre hasta ocho carpetas recientes por apertura; el
  coste de arranque con bibliotecas grandes queda pendiente de medir con una
  biblioteca de prueba representativa.

## Rediseño visual Analog Studio (fases 0–5)

Estado: **implementado para la versión 0.9.0**. El sistema visual de 0.8.5 fue retirado y sustituido por una
interfaz de tema cálido con rail lateral, stage/inspector, barra de transporte y
pantallas renovadas. Se conserva solo el tema Oscuro / Claro / Sistema y el
idioma; `opusmate.appearance` se limpia silenciosamente al iniciar.

| Área | Estado | Resultado |
|---|---|---|
| Foundation y tipografía | Hecha | `tokens.css`, `base.css`, `components.css`; Space Grotesk, Inter y JetBrains Mono variables, autoalojadas en subset latin. |
| Shell y Convertir | Hecha | Rail, inspector, barra global, paleta de comandos, tema y conversión rediseñados. |
| Resto de pantallas | Hecha | Comparar, Biblioteca virtualizada, herramientas y Ajustes reorganizados. |
| Pulido | Hecho | Estados de foco/disabled, movimiento reducido, contador de comparación, contraste de tokens AA y fuentes de UI desde 12 px. |
| Documentación/capturas | Hecha | Roadmap, changelog, progreso y READMEs actualizados; las imágenes actuales se identifican como capturas históricas pendientes de refrescar. |

Validación del rediseño:

- Validación original del rediseño: 107 pruebas Rust correctas, antes de añadir
  las mejoras actuales de personalización y sincronización de Biblioteca.
- Última verificación de personalización/Biblioteca: `cargo fmt --check`,
  `cargo clippy --workspace --all-targets -- -D warnings` y `cargo test
  --workspace --no-fail-fast` correctos (112 pruebas Rust entre unitarias e
  integración). Frontend: `npm run lint` y `npm run build` correctos; 681 claves
  en paridad. `git diff --check` correcto.
- En la build actual el CSS es 90,80 kB (15,78 kB gzip) y el JS 432,92 kB
  (124,25 kB gzip), con 111,06 kB de fuentes locales. El selector de perfiles
  añade 0,31 kB de CSS y 4,16 kB de JS frente a la build anterior.
- Build de producción: CSS 68,42 kB (12,32 kB gzip), JS 412,29 kB (118,97 kB
  gzip) y fuentes locales 111,06 kB. Frente a fase 4: +5,09 kB sin comprimir
  para CSS y JS (+0,80 kB gzip); sin nuevas dependencias.
- El código evita `backdrop-filter`, blur grande y transiciones de layout; las
  tablas largas siguen virtualizadas. Las pantallas principales se inspeccionaron
  en Tauri; la captura específica del editor de formatos guardados y la
  conversión con audio quedan pendientes.

Resumen del teardown: eliminados `AppearanceStudio.tsx`, `styles.css`, los
campos/presets de apariencia y sus claves de traducción; las hojas nuevas son
`tokens.css`, `base.css` y `components.css`. Se quitó Framer Motion; las fuentes
se empaquetan localmente con `@fontsource-variable`.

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

## Actualizaciones 0.6.0

| Elemento | Estado | Detalle |
|---|---|---|
| Plugins y permisos | Hecha | `tauri-plugin-updater` y `tauri-plugin-process` en Rust y JS; `updater:default` y `process:allow-restart` en capabilities. |
| Comprobación al arrancar | Hecha | A los 2 s, en segundo plano y tras cargar los ajustes; respeta `check_updates`, ignora fallos de red y no retrasa la primera pintura. |
| Aviso y descarga | Hecha | Aviso «Hay una versión nueva (x.y.z)» con notas, **Actualizar** / **Más tarde**, progreso de descarga y reinicio con `relaunch`. |
| Ajustes | Hecha | Interruptor «Comprobar actualizaciones al arrancar» y botón **Buscar actualizaciones**. |
| Modo portátil | Hecha | Detecta `portable.flag` mediante `app_paths`; solo muestra el aviso y abre la Release con `open_release_page`, sin descargar ni instalar. |
| Release | Hecha | `createUpdaterArtifacts`, `.exe.sig` y `latest.json` con firma y URL del instalador; el job comprueba la clave privada y que el `pubkey` no sea el marcador. |
| Versión y documentación | Hecha | Versión 0.6.0 en workspace, app, package y Tauri; CHANGELOG, README, README.en y ROADMAP actualizados. |

Validación de esta etapa:

- `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings` y
  `cargo test --workspace`: correctos (88 core, 3 cancelación, 1 conversión sin
  `ffprobe`, 5 CLI y 7 app).
- `npm run lint` y `npm run build`: correctos.
- `npm run build:portable`: genera `OpusMate-portable.zip` 0.6.0.
- `npx tauri build --bundles nsis` con una clave de prueba y un `--config`
  temporal: genera `OpusMate_0.6.0_x64-setup.exe` y su `.exe.sig`. Con el
  marcador literal `PEGA_AQUÍ_LA_CLAVE_PÚBLICA` el firmado del actualizador
  falla de forma intencionada hasta pegar la clave pública real; el flujo de
  Release lo detecta antes y aborta con un mensaje claro.

Pendiente de prueba manual:

- Publicar dos versiones consecutivas (por ejemplo 0.6.0 y 0.6.1) para
  comprobar el aviso, la descarga, la verificación de firma y el reinicio.
- Revisar el aviso visual y el progreso en la app de escritorio con una Release
  real; el modo portátil debe abrir el navegador y no descargar nada.

## Interfaz en inglés 0.7.0

| Elemento | Estado | Detalle |
|---|---|---|
| Diccionarios | Hecha | `src/locales/es.json` y `en.json` con las mismas 599 claves; español por defecto y detección del idioma del sistema en el primer arranque. |
| Cambio de idioma | Hecha | Selector Automático / Español / English en Ajustes y en la configuración; se aplica al instante y se guarda con el resto de ajustes. |
| Mensajes del núcleo | Hecha | `Message { key, params, count }` en `opusmate-core`; errores, avisos, resúmenes de tareas, progreso y vista previa llegan como claves y se traducen en React. |
| Formato | Hecha | Fechas, números, tamaños y plurales usan `Intl`; los tamaños de la vista previa se envían en bytes y se formatean según el idioma. |
| Pruebas | Hecha | `npm run lint` comprueba paridad exacta de claves, marcadores de posición y ausencia de texto español en componentes. |
| Documentación | Hecha | `README.en.md` completo, enlaces cruzados, CHANGELOG 0.7.0, ROADMAP actualizado y versión 0.7.0 en workspace, app, package y Tauri. |

Validación de esta etapa:

- `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings` y
  `cargo test --workspace`: correctos (88 core, 3 cancelación, 1 conversión sin
  `ffprobe`, 5 CLI y 7 app).
- `npm run lint` y `npm run build`: correctos; paridad de 599 claves en ambos
  diccionarios.

Pendiente de prueba manual:

- Recorrer todas las secciones en español e inglés y comprobar que no queda texto
  sin traducir ni frases mezcladas.
- Cambiar entre Automático / Español / English sin reiniciar, guardar y reabrir
  la app para verificar que se conserva el idioma elegido.
- Arrancar con el sistema en inglés y en otro idioma para comprobar la detección
  inicial (inglés frente a español).

## Estudio visual 0.8.5 (histórico; reemplazado por Analog Studio)

La tabla siguiente conserva el registro de la implementación original de la
release 0.8.5. Ya no describe el código actual: sus ajustes y persistencia de
apariencia se eliminaron en el rediseño anotado arriba.

| Elemento | Estado | Detalle |
|---|---|---|
| Motor de apariencia | Hecho | `theme.ts` amplía `Appearance` (acento, ambiente, navegación, densidad, ancho, bordes y resplandor) y aplica `data-*` + variables CSS en tiempo real. |
| Color de acento | Hecho | Ocho presets (lima, aguamarina, cielo, violeta, rosa, ámbar, coral, hielo) y selector libre; se calcula el color de tinta para mantener contraste. |
| Ambientes | Hecho | Obsidiana, Grafito, Océano, Bosque y Arena, con variantes para tema oscuro y claro. |
| Distribución | Hecho | Navegación amplia/compacta, densidad cómoda/compacta, ancho amplio/enfocado y bordes suaves/definidos. |
| Persistencia | Hecho | `localStorage` (`opusmate.appearance` y `opusmate.theme`) aplicado antes de montar React; el reset de Ajustes restaura el aspecto original. |
| Rediseño | Hecho | Nueva hoja de estilos con variables, superficies glass, gradientes, tipografía, tablas, botones, paleta, avisos y vista previa en vivo. |
| i18n | Hecho | 678 claves en `es.json` y `en.json`, incluidas todas las etiquetas del estudio visual. |
| Documentación | Hecho | README (es/en), CHANGELOG 0.8.5, ROADMAP y versión 0.8.5 en workspace, app, package y Tauri. |

Validación de esta etapa:

- `npm run lint` y `npm run build`: correctos; paridad de 678 claves y aviso
  único ya conocido del chunk principal >500 kB.
- `cargo fmt --all -- --check`: correcto.
- `cargo clippy --workspace --all-targets -- -D warnings`: correcto.
- `cargo test --workspace`: correcto (88 core, 3 cancelación, 1 conversión sin
  `ffprobe`, 5 CLI y 10 app).
- Revisión visual con Edge headless sobre la app Vite: tema oscuro/claro, acentos
  lima/ámbar/violeta, ambiente arena/océano, navegación compacta y secciones
  Convertir, Comparar, Biblioteca, Marcas de agua, Metadatos, Carátulas,
  Duplicados y Ajustes. Se corrigió el tamaño de los checkboxes nativos en
  Convertir y se añadió tooltip a la navegación compacta.

Pendiente de prueba manual:

- Probar los ocho acentos y un color personalizado en tema oscuro y claro.
- Recorrer los cinco ambientes y comprobar que las tablas, avisos y tarjetas
  mantienen buen contraste.
- Alternar navegación compacta, densidad compacta, ancho enfocado y bordes
  definidos; revisar que no se corta ningún control.
- Cerrar y reabrir la app para verificar que el aspecto se recuerda y no hay
  destello de tema al arrancar.
- Revisar la vista previa del estudio visual y el botón de restablecer.

## Comodidad 0.8.0

| Elemento | Estado | Detalle |
|---|---|---|
| Tema | Hecha | Tema oscuro, claro y Sistema (`theme.ts` + `matchMedia` en vivo); se aplica al instante y se guarda en Ajustes. |
| Paleta y atajos | Hecha | `Ctrl+K` con secciones, archivos/carpeta, analizar/aplicar, deshacer, cancelar tarea o apagado, tema, idioma y actualizaciones; `Ctrl+,`, `Ctrl+O` y `Ctrl+1–8`. |
| Ajustes por herramienta | Hecha | Opciones persistentes por operación en `localStorage` (`opusmate.toolOptions`) sobre los valores por defecto de Ajustes. |
| Notificaciones | Hecha | Aviso del sistema al terminar tareas de más de 10 s con `tauri-plugin-notification` y permiso solicitado al vuelo. |
| Apagado al terminar | Hecha | `shutdown_on_finish` en la configuración; `shutdown /s /t 60` solo tras conversión con archivos convertidos, con cuenta atrás cancelable (`shutdown /a`). |
| Menú contextual | Hecha | «Convertir con OpusMate» en `.aac`–`.wma` y carpetas en `HKEY_CURRENT_USER`; estado/aplicar/quitar desde Ajustes. |
| Instancia única | Hecha | `tauri-plugin-single-instance` enfoca la ventana y envía las rutas al frontend (`open-paths`), igual que los argumentos de arranque. |
| Documentación | Hecha | README (es/en), CHANGELOG 0.8.0, ROADMAP actualizado y versión 0.8.0 en workspace, app, package y Tauri. |

Validación de esta etapa:

- `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings` y
  `cargo test --workspace`: correctos (88 core, 3 cancelación, 1 conversión sin
  `ffprobe`, 5 CLI y 10 app).
- `npm run lint` y `npm run build`: correctos; paridad de 638 claves en ambos
  diccionarios.

Pendiente de prueba manual:

- Alternar tema Oscuro / Claro / Sistema y comprobar que sigue al sistema en vivo.
- Probar la paleta `Ctrl+K` y los atajos `Ctrl+,`, `Ctrl+O` y `Ctrl+1–8`.
- Cambiar opciones en varias herramientas, cerrar y reabrir la app.
- Convertir una cola de más de 10 s y revisar la notificación del sistema.
- Activar «Apagar el equipo al terminar», completar una conversión y cancelar la
  cuenta atrás antes de que termine.
- Activar/desactivar el menú contextual y abrir archivos o carpetas con
  «Convertir con OpusMate» con la app abierta y cerrada.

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

## Correcciones 2026-12-12

Validación realizada con una copia temporal de los 13 MP3 reales de
`D:\Descargas\a convertir` (los originales no se modificaron) y sin commits ni
`git add`.

| Hallazgo | Corrección aplicada | Estado |
|---|---|---|
| `\b` antes de `spotdown` no detectaba `_spotdown.org` | Patrones de detección reescritos para aceptar `_`, `.` y dominios conocidos; se añadieron `spotdown.com`, `ytmp3`, `mp3juice`, `yt1s`, etc. | Corregido |
| La limpieza dejaba sufijos de descarga como `(1)` o `(2)` | `clean_text` retira el sufijo numérico cuando hubo una marca y las reglas de limpieza cubren `(n)` | Corregido |
| Álbum y género repetidos se marcaban como marca de agua | Solo se marcan campos libres mediante una lista de permitidos; artista, álbum, título, género, año y pista nunca se marcan por repetición, aunque un TOML los incluya | Corregido |
| La vista previa mostraba «Después» vacío en nombres y no aplicaba el destino limpio | Se calcula un destino seguro por archivo, se envía como `target`, se muestra Antes/Después con el nombre limpio y Aplicar usa ese destino | Corregido |
| Dos nombres reales limpiaban al mismo nombre (`A Horse With No Name`) | Se reserva el nombre y se añade un sufijo seguro `(2)` con aviso en el resumen de la vista previa | Corregido |
| La conversión dependía de `ffprobe` y fallaba con textos de `--source-kbps` | Se lee bitrate/duración con lofty, se completa con `ffmpeg -i`, se estima por tamaño/duración y, si no hay datos, se convierte con la calidad pedida mostrando un aviso | Corregido |
| La UI de Convert no exponía normalización, limpieza, carátulas ni plantilla | Se añadió «Opciones» con R128/LUFS, limpieza de nombre y etiquetas, carátulas y plantilla `{artist} - {title}` | Corregido |
| La carpeta de salida tenía dos controles contradictorios | Selector exclusivo «Junto al origen en /opus» u «Otra carpeta», con ruta final resuelta a la vista | Corregido |
| Los errores repetían el motivo completo por archivo | Se agrupan por causa idéntica; los grupos múltiples se expanden mostrando `13 archivos: causa` | Corregido |
| No se veían ahorro ni carpeta de salida al terminar | Se muestra antes/después en MB, ahorro y porcentaje, y el botón «Abrir carpeta de salida» | Corregido |
| `URL` y otros campos ID3 no estaban expuestos | Se añadieron `url`, `copyright_url` y `publisher_url` a la lectura/escritura y a los campos libres de repetición; se leen también los valores guardados como localizador (`ItemValue::Locator`) | Corregido |
| La resolución de FFmpeg era ambigua y una ruta antigua podía tapar el binario incluido | Un único orden: junto al `.exe` (portátil), recurso del instalador, ruta configurada y PATH | Corregido |
| El aviso de bitrate no aportaba contexto del original | Se muestran códec y canales detectados (lofty/`ffmpeg -i`) y la duración estimada, sin mencionar herramientas ni flags | Corregido |

Flujo real verificado sobre la copia de los 13 archivos:

1. `watermarks scan --filenames` detectó los 13 nombres; el álbum
   `Sinners (Original Motion Picture Soundtrack)` repetido en 4 archivos no se
   marcó.
2. La limpieza renombró a `Flames of Fortune.mp3`,
   `A Horse With No Name.mp3` y `A Horse with No Name (2).mp3`, sin dejar
   `_spotdown.org` en ningún nombre.
3. `convert-folder` generó 13 Opus correctamente y sin `ffprobe` en el flujo;
   una prueba de integración aísla el PATH con solo FFmpeg y convierte los 13
   archivos sin que exista `ffprobe`.
4. `compare` informó de 6.180.569 bytes → 3.801.029 bytes y 38,50 % de ahorro.
5. `metadata incomplete` no encontró campos obligatorios vacíos en la salida.

Pendiente:

- Revisión visual del panel Convert en la app de escritorio
  (`npm run tauri dev`) para confirmar espaciado y estados vacíos; la lógica y
  el build de producción están verificados.
- `encoder`, `grouping` y `lyrics` no se marcan por repetición en la
  configuración predeterminada para evitar ruido (por ejemplo, el mismo encoder
  de FFmpeg en toda la salida). Siguen permitidos si un TOML los activa.
- Añadir una prueba de integración Tauri que recorra `convert_queue` completo con
  el evento de progreso y la agrupación de errores; los destinos, colisiones y
  plantillas ya están cubiertos por pruebas unitarias.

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

- `cargo test --workspace`: 90 core + 3 integración de cancelación + 1 de
  conversión sin `ffprobe` + 5 CLI + 13 app, todo correcto.
- `cargo clippy --workspace --all-targets -- -D warnings`: correcto.
- `cargo fmt --all -- --check`: correcto.
- `npm run lint` y `npm run build`: correctos; paridad de 681 claves.
- Último bundle frontend: CSS 90,98 kB (15,81 kB gzip), JS 433,25 kB
  (124,36 kB gzip). El proyecto no configura una suite de tests frontend.
- No se repitió la inspección visual en ventana Tauri durante esta ronda para
  limitar el uso del equipo; el resultado visual final queda pendiente.
- Flujo de marcas de agua, conversión, comparación y metadatos verificado con una
  copia temporal de los 13 MP3 reales, sin ffprobe en la ruta de conversión.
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
