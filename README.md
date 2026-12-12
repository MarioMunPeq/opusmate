# OpusMate

OpusMate convierte y organiza bibliotecas musicales con un núcleo Rust,
una CLI y una aplicación de escritorio Tauri 2 con React y TypeScript.
La lógica compartida vive en `opusmate-core`, independiente de Tauri.

[Descargar versiones](https://github.com/MarioMunPeq/opusmate/releases)
· [Informar de un problema](https://github.com/MarioMunPeq/opusmate/issues)

## Funciones

- Conversión a Opus, MP3, AAC y FLAC, con calidades de 64–256 kbps, modo
  automático y límite para no superar el bitrate de una fuente con pérdida.
- Análisis espectral para detectar posibles archivos sin pérdida que provienen
  de una fuente con pérdida.
- Escaneo incremental SQLite, listado y estadísticas de biblioteca.
- Limpieza de marcas de agua y metadatos; edición, normalización, autorrelleno,
  auditoría de campos incompletos, poda y renombrado con plantillas.
- Gestión de carátulas, listas M3U/M3U8, organización Artista/Álbum y división
  de álbumes CUE directamente a pistas Opus.
- Detección de duplicados por contenido, tags, nombre, duración o huella
  opcional; las acciones de eliminación son recuperables.
- Comparación de tamaño, ahorro, loudness y espectro; informes JSON/CSV,
  backups/restauración y simulación `--dry-run`.
- Normalización R128 para Opus escribiendo la ganancia Q7.8 en OpusHead.

## Requisitos

- Rust estable 1.88 o posterior.
- Node.js 22 y npm para la app.
- FFmpeg en el `PATH` para usar la CLI. El instalador de escritorio incluye
  una compilación LGPL y también permite elegir otro ejecutable en Ajustes.
- `fpcalc` de Chromaprint es opcional; solo se necesita para búsqueda por
  huella acústica. Si falta, la CLI informa cómo instalarlo.

El build de escritorio descarga FFmpeg durante la compilación mediante
`npm run prepare:ffmpeg`; el binario no se guarda en Git. Se usa el paquete
Windows x64 LGPL 8.1 de
[FFmpeg-Builds](https://github.com/FFmpeg-Builds/FFmpeg-Builds/releases), y
se incluye su `LICENSE.txt` tanto en el portátil como en el instalador. Antes de
redistribuir, hay que verificar las obligaciones de avisos, fuentes y
componentes de esa compilación; incluir el aviso por sí solo no sustituye esas
obligaciones. Las compilaciones LGPL y GPL tienen condiciones distintas: si se
sustituye el ejecutable, hay que cumplir y documentar la licencia de esa
compilación. Consulta [docs/ffmpeg.md](docs/ffmpeg.md) para el tamaño actual, la
lista de códecs necesarios, cómo probar una compilación recortada (solo si baja
claramente de 127 MB) y el análisis del modo ejecutable único.

## Compilar y ejecutar

Desde la raíz, compila la CLI:

```powershell
cargo build --release -p opusmate-cli
.\target\release\opusmate-cli.exe --help
```

Inicia la interfaz de escritorio en modo desarrollo:

```powershell
cd apps\opusmate-app
npm ci
npm run tauri dev
```

Compila el paquete portátil (recomendado para publicar):

```powershell
npm run build:portable
```

Se genera `apps\opusmate-app\src-tauri\target\OpusMate-portable.zip` con
`opusmate-app.exe`, FFmpeg LGPL, su aviso de licencia, `LEEME.txt` y
`portable.flag`. Descomprime la carpeta en cualquier ubicación y ejecuta
`opusmate-app.exe`; configuración, base de datos, caché, copias de seguridad y
tamaño/posición de la ventana se guardan en `./data` junto al ejecutable.

Compila también el instalador NSIS alternativo:

```powershell
npm run tauri build
```

El instalador se genera bajo `target\release\bundle\nsis` en la raíz del
repositorio.

## Uso de la CLI

```powershell
# Ver comandos disponibles
opusmate-cli.exe --help

# Simular la conversión de una pista; las rutas destino no se sobrescriben
opusmate-cli.exe convert "D:\Musica\tema.flac" "D:\Musica\Opus\tema.opus" opus --quality auto --dry-run

# Convertir una carpeta con las opciones indicadas
opusmate-cli.exe convert-folder "D:\Musica" --help

# Analizar archivos y generar un informe
opusmate-cli.exe scan "D:\Musica" --report "D:\Musica\informe.json"

# Operaciones de biblioteca
opusmate-cli.exe library --help

# Comparar un original con su conversión
opusmate-cli.exe compare "D:\Musica\tema.flac" "D:\Musica\Opus\tema.opus"

# Verificar reglas de marcas de agua sin modificar tags
opusmate-cli.exe watermarks clean "D:\Musica" --rules rules.example.toml --dry-run
```

La CLI incluye también los comandos `covers`, `cue`, `duplicates`, `metadata`,
`normalize`, `organize`, `playlist`, `backup`, `backups`, `restore` y `config`.
Consulta `--help` en el comando concreto para ver sus argumentos.

El archivo [`rules.example.toml`](rules.example.toml) contiene patrones de
limpieza, reglas de marcas de agua y normalización de texto. Las pruebas del
core verifican que ambas secciones pueden cargarse desde el mismo archivo.

## Instalación y modo portátil

La descarga principal es `OpusMate-portable.zip`. Descomprímela donde quieras,
idealmente en una carpeta con permisos de escritura, y ejecuta
`opusmate-app.exe`. La interfaz va incluida en el ejecutable: no abre servidores
ni depende de `127.0.0.1`. Si aparecen archivos multimedia de ejemplo o
subcarpetas, puedes usar la carpeta que prefieras; los datos propios de la app
quedan en `data`.

Windows puede mostrar SmartScreen la primera vez porque el archivo no está
firmado. Pulsa **Más información** y después **Ejecutar de todas formas**.

El instalador NSIS es la alternativa si prefieres accesos directos y
desinstalador. En ese modo los datos viven en AppData; en el paquete portátil
viven junto al ejecutable.

## Aplicación de escritorio

La app tiene navegación para Convertir, Comparar, Biblioteca, Marcas de agua,
Metadatos, Carátulas, Duplicados y Ajustes. Todas las herramientas se ejecutan
en segundo plano con barra de progreso global, archivo actual, velocidad, tiempo
restante y cancelación real; la interfaz sigue siendo navegable mientras tanto.

- La biblioteca es incremental, paginada y virtualizada, con filtros, orden y
  búsqueda.
- La vista previa de cada herramienta muestra el nombre del archivo y reserva
  la ruta completa para el tooltip y la columna opcional «Ubicación».
- Comparar dibuja forma de onda y espectro medio de original y conversión,
  además de la escucha A/B sincronizada.
- Carátulas muestra miniaturas seleccionables de las imágenes embebidas.
- Las tareas muestran un resumen al terminar con acción de deshacer cuando la
  operación es recuperable.

![Placeholder de captura de la app](docs/opusmate-gui-placeholder.svg)

> GIF de demostración: pendiente.

## Pruebas y formato

```powershell
cargo fmt --all -- --check
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

Desde `apps\opusmate-app`:

```powershell
npm run lint
npm run build
```

Las pruebas del core usan fixtures locales y no requieren una instalación real
de FFmpeg.

## Rendimiento

Mediciones locales indicativas de versiones anteriores del núcleo Rust; pueden
variar según el equipo y la carga. No implican una aceleración garantizada:

| Operación | Tiempo medido |
|---|---:|
| Hash SHA-256 de 32 MiB | ~22 ms |
| Hash BLAKE3 de 32 MiB | ~10,4 ms |
| Escaneo frío de 40 archivos de audio | ~34,5 ms |
| Escaneo incremental de los mismos archivos | ~5,4 ms |
| Conversión directa WAV → Opus | ~48 ms |

No se justifica añadir un acelerador Rust adicional para hash/escaneo. La
conversión está dominada principalmente por la espera de FFmpeg.

## Licencias

OpusMate se distribuye bajo MIT (ver [LICENSE](LICENSE)). FFmpeg y Chromaprint
son proyectos independientes. El paquete portátil y el instalador incorporan
FFmpeg LGPL y su aviso de licencia; una compilación con opciones GPL requiere
cumplir GPL en lugar de LGPL. Consulta [FFmpeg Legal](https://ffmpeg.org/legal.html) y el archivo
`FFMPEG-LICENSE.txt` que acompaña al instalador. No se redistribuye `rsgain`.
