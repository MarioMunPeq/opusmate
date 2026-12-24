<p align="center">
  <img src="docs/logo.svg" width="112" alt="Logo de OpusMate">
</p>

<h1 align="center">OpusMate</h1>

<p align="center"><strong>Convierte tu música a Opus: menos peso, misma calidad, metadatos limpios.</strong></p>

<p align="center">
  <a href="https://github.com/MarioMunPeq/opusmate/releases/latest"><img src="https://img.shields.io/github/v/release/MarioMunPeq/opusmate?style=for-the-badge&label=release" alt="Última release"></a>
  <a href="LICENSE"><img src="https://img.shields.io/github/license/MarioMunPeq/opusmate?style=for-the-badge" alt="Licencia MIT"></a>
  <a href="https://github.com/MarioMunPeq/opusmate/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/MarioMunPeq/opusmate/ci.yml?branch=main&label=CI&style=for-the-badge" alt="Estado de CI"></a>
  <a href="Cargo.toml"><img src="https://img.shields.io/badge/Rust-1.88%2B-dea584?style=for-the-badge&logo=rust&logoColor=white" alt="Rust 1.88 o posterior"></a>
  <a href="https://tauri.app/"><img src="https://img.shields.io/badge/Tauri-2-24C8DB?style=for-the-badge&logo=tauri&logoColor=white" alt="Tauri 2"></a>
  <img src="https://img.shields.io/badge/Windows-10%2F11-0078D4?style=for-the-badge&logo=windows&logoColor=white" alt="Windows 10 y 11">
</p>

<p align="center">
  <a href="https://github.com/MarioMunPeq/opusmate/releases/latest/download/OpusMate-portable.zip"><img src="https://img.shields.io/badge/Descargar-portable-2ea44f?style=for-the-badge&logo=windows&logoColor=white" alt="Descargar paquete portátil"></a>
  <a href="https://github.com/MarioMunPeq/opusmate/releases/latest"><img src="https://img.shields.io/badge/Instalador-NSIS-1f6feb?style=for-the-badge&logo=windows&logoColor=white" alt="Descargar instalador NSIS"></a>
</p>

<p align="center"><a href="README.en.md">Read in English</a></p>

## Contenido

- [Qué es OpusMate](#qué-es-opusmate)
- [Demo y capturas](#demo-y-capturas)
- [Qué hace y por qué](#qué-hace-y-por-qué)
- [Funciones](#funciones)
- [Descarga e instalación](#descarga-e-instalación)
- [Actualizaciones automáticas](#actualizaciones-automáticas)
- [Uso rápido](#uso-rápido)
- [CLI](#cli)
- [Rendimiento](#rendimiento)
- [Compilar desde el código](#compilar-desde-el-código)
- [Estructura del repositorio](#estructura-del-repositorio)
- [Roadmap](#roadmap)
- [Contribuir](#contribuir)
- [Licencia y créditos](#licencia-y-créditos)

## Qué es OpusMate

OpusMate es un conversor y organizador de música para Windows. Tiene un núcleo
Rust independiente, una CLI y una aplicación de escritorio Tauri 2 con React y
TypeScript. Convierte tu biblioteca a Opus para ocupar mucho menos sin perder
calidad audible, y de paso limpia metadatos, carátulas y nombres de archivo.

Está pensado para carpetas grandes: escaneo incremental, conversión en paralelo,
vista previa antes de tocar nada y cancelación real cuando algo tarda demasiado.
El menú lateral muestra las herramientas por grupos y da acceso directo a la
búsqueda online de letras y carátulas; las opciones y vistas previas se muestran
en el espacio central.

OpusMate se desarrolla y distribuye para **Windows 10/11**. La v0.10.1 reúne
ajustes de interfaz y accesibilidad sobre la v0.10.0; la v1.0 se centrará
en estabilidad y revisión de los paquetes de salida.

Las colas de conversión se guardan para reanudarlas después de cerrar la app;
se pueden pausar entre pistas y reintentar solo los archivos fallidos. Ajustes
incluye un modo de simulación para revisar operaciones sin aplicarlas y permite
configurar la retención del historial reversible y deshacer archivos concretos.

## Demo y capturas

> Las capturas que siguen pertenecen a la interfaz de la versión 0.8.5. Se
> actualizarán con imágenes del rediseño Analog Studio antes de publicar la
> nueva versión; no representan el aspecto actual del árbol de trabajo.

| Convertir | Marcas de agua |
|:---:|:---:|
| ![Pestaña Convertir con selección de origen, carpeta de salida y opciones](docs/screenshots/convertir.png) | ![Pestaña Marcas de agua con detección y limpieza de nombres y etiquetas](docs/screenshots/marcas-agua.png) |

| Comparar | Biblioteca |
|:---:|:---:|
| ![Comparador con forma de onda, espectro, tamaños y escucha A/B](docs/screenshots/comparar.png) | ![Biblioteca con búsqueda, filtros, orden y paginación](docs/screenshots/biblioteca.png) |

| Metadatos |
|:---:|
| ![Editor de metadatos con autorrelleno, normalización y auditoría de campos](docs/screenshots/metadatos.png) |

<!-- Actualizar docs/screenshots/*.png con capturas reales de Analog Studio antes de publicar. -->

## Qué hace y por qué

- **Opus y ahorro de espacio.** Opus ofrece más calidad por bitrate que MP3 y
  ocupa una fracción de un FLAC o WAV. Un ajuste de 128 kbps suele ser
  transparente para escucha cotidiana y reduce mucho el tamaño de la biblioteca.
- **Limpieza de marcas de agua.** Detecta y quita restos como `_spotdown.org`,
  `y2mate`, `ytmp3`, URLs y sufijos de descarga `(1)` tanto en nombres de archivo
  como en etiquetas. Nunca altera por repetición campos de identidad como
  artista, álbum, título, género, año o pista.
- **Duplicados sin sustos.** Compara por contenido, etiquetas, nombre, duración
  o huella opcional. Las eliminaciones son recuperables.
- **Carátulas y metadatos.** Extrae, incrusta, redimensiona o busca carátulas;
  edita etiquetas en bloque, rellena desde el nombre, audita campos incompletos
  y normaliza texto.
- **Normalización R128.** Ajusta el volumen de los Opus escribiendo la ganancia
  Q7.8 en `OpusHead`, con objetivo LUFS configurable.
- **Comparador honesto.** Muestra tamaño, ahorro, loudness, forma de onda y
  espectro medio del original y de la conversión, con escucha A/B sincronizada.
- **Biblioteca incremental.** Guarda el catálogo en SQLite, evita reescanear lo
  que no cambió y permite buscar, filtrar y ordenar miles de pistas.

## Funciones

| Sección | Qué hace |
|---|---|
| **Convertir** | Opus, MP3, AAC y FLAC; calidades de 64–256 kbps, modo automático y límite para no superar el bitrate de una fuente con pérdida. Pausar y reanudar colas, persistencia al cerrar y reintento de fallidos. Opciones de R128/LUFS, limpieza de marcas, carátulas y plantilla de nombre. Resumen con ahorro y motivos agrupados. |
| **Comparar** | Tamaño, ahorro, bitrate, loudness, forma de onda y espectro medio; escucha A/B y detección de posibles falsos lossless. |
| **Biblioteca** | Escaneo incremental SQLite, estadísticas, búsqueda, filtros, orden, paginación y columnas opcionales. |
| **Marcas de agua** | Detección en nombres y etiquetas, limpieza configurable con `rules.example.toml`, simulación y protección de campos de identidad. |
| **Metadatos** | Edición masiva, autorrelleno desde nombre, normalización de texto, auditoría de campos incompletos, poda y renombrado con plantillas. |
| **Carátulas** | Extraer, incrustar, quitar, redimensionar, buscar en MusicBrainz/Cover Art Archive y cachear miniaturas. |
| **Duplicados** | Búsqueda por contenido, etiquetas, nombre, duración o huella acústica opcional (`fpcalc`); movimiento recuperable. |
| **Herramientas** | Organización Artista/Álbum, listas M3U/M3U8, división CUE directa a Opus, copias de seguridad y restauración. El modo de simulación global evita aplicar cambios. |
| **CLI** | Todos los flujos anteriores desde la terminal, con `--dry-run`, informes JSON/CSV y configuración persistente. |
| **Idioma** | Interfaz en español e inglés, con cambio inmediato desde Ajustes; fechas, tamaños, números y plurales se adaptan al idioma. |
| **Apariencia** | Rediseño Analog Studio con tema Oscuro, Claro o Sistema, navegación lateral, área de trabajo con inspector, barra de transporte y tipografías locales. Respeta la preferencia del sistema para movimiento reducido. |
| **Tema y comodidad** | Paleta de comandos `Ctrl+K`, atajos `Ctrl+,`, `Ctrl+O` y `Ctrl+1–9`, ajustes por herramienta recordados entre sesiones, notificación del sistema al terminar tareas de más de 10 s, opción de apagar el equipo al terminar (cancelable) y menú contextual «Convertir con OpusMate» en el Explorador de Windows. |

## Descarga e instalación

Descarga la última versión desde
[Releases](https://github.com/MarioMunPeq/opusmate/releases/latest).

### Portable (recomendado)

1. Descarga `OpusMate-portable.zip`.
2. Descomprímelo en una carpeta con permisos de escritura.
3. Ejecuta `opusmate-app.exe`.

Incluye FFmpeg LGPL, `LICENSE`, `FFMPEG-LICENSE.txt` y
`THIRD-PARTY-NOTICES.md`. La configuración, la base de datos, la caché y las
copias de seguridad se guardan en `data` junto al ejecutable, así que puedes
mover la carpeta completa a otro equipo sin perder nada.

### Instalador NSIS

El instalador añade accesos directos y desinstalador. En ese modo los datos
viven en AppData. Es la alternativa si prefieres una instalación tradicional.

### Aviso de SmartScreen

Windows puede mostrar SmartScreen la primera vez porque el ejecutable no está
firmado. Pulsa **Más información** y después **Ejecutar de todas formas**.

### Actualizaciones automáticas

La versión instalada con NSIS comprueba al arrancar, en segundo plano y sin
bloquear la interfaz, si hay una versión nueva en GitHub Releases. Si no hay
conexión o el servicio falla, no muestra ningún error. Cuando encuentra una
versión mayor aparece un aviso discreto con las notas y dos botones:

- **Actualizar**: descarga el instalador de la Release, verifica su firma
  criptográfica con la clave pública incluida en la aplicación, lo instala y
  reinicia OpusMate.
- **Más tarde**: oculta el aviso durante esta sesión.

En **Ajustes** puedes desactivar la comprobación al arrancar y usar **Buscar
actualizaciones** para consultarla manualmente.

La comprobación lee el archivo `latest.json` publicado en la última Release:

```text
https://github.com/MarioMunPeq/opusmate/releases/latest/download/latest.json
```

Ese archivo indica la versión, las notas, la URL del instalador y su firma. El
flujo de Release genera `latest.json` y el `.sig` del instalador, y publica
ambos junto al paquete portátil. El actualizador solo instala paquetes cuya
firma coincida con la clave pública de la aplicación.

La versión **portátil** no se sobrescribe a sí misma: muestra el mismo aviso,
pero el botón **Ver Release** abre la página de descarga para que sustituyas la
carpeta cuando OpusMate esté cerrado. Los datos de `data` se conservan.

> **Para el mantenedor:** genera el par de claves una sola vez con
> `npm run tauri signer generate -- -w $HOME\.tauri\opusmate.key`, pega la clave
> pública en `plugins.updater.pubkey` de
> `apps\opusmate-app\src-tauri\tauri.conf.json` y guarda la privada como
> secretos `TAURI_SIGNING_PRIVATE_KEY` y
> `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` del repositorio. Sin la clave privada el
> flujo de Release falla con un mensaje explícito. Mientras siga el marcador
> `PEGA_AQUÍ_LA_CLAVE_PÚBLICA`, `tauri build --bundles nsis` fallará al firmar
> los artefactos de actualización; pega la clave real antes de compilar el
> instalador. Haz copia de seguridad de la clave: si se pierde, las
> instalaciones existentes ya no podrán actualizarse automáticamente.

### Requisitos

- Windows 10 u 11 de 64 bits.
- Unos 200 MB libres para el paquete portátil con FFmpeg.
- WebView2 (incluido en Windows 11; Windows 10 puede instalarlo automáticamente).
- No hace falta instalar FFmpeg: va incluido. La CLI sí lo busca en el `PATH`
  salvo que indiques `--ffmpeg`.

## Uso rápido

1. Abre **Convertir** y elige una carpeta o varios archivos.
2. Ajusta formato, calidad, carpeta de salida y opciones (R128, limpieza,
   carátulas y plantilla).
3. Pulsa **Convertir** y revisa el resumen: antes/después, ahorro y archivos
   omitidos o fallidos.

La vista previa muestra la ruta final antes de escribir nada. La barra global
indica archivo actual, velocidad, tiempo restante y permite cancelar de verdad.

En **Ajustes** puedes elegir el tema Oscuro, Claro o Sistema y el idioma. La
interfaz usa el diseño Analog Studio y sigue la preferencia del sistema para
movimiento reducido. También puedes activar el menú contextual «Convertir con
OpusMate» para archivos de audio y carpetas, y optar por **Apagar el equipo al
terminar** una conversión (con cuenta atrás de 60 s cancelable). Pulsa `Ctrl+K`
para abrir la paleta de comandos con todas las acciones; los ajustes de cada
herramienta se recuerdan entre sesiones.

## CLI

La CLI comparte el mismo núcleo que la aplicación y acepta `--dry-run` para
simular operaciones.

```powershell
# Ver comandos y opciones
opusmate-cli.exe --help

# Simular la conversión de una pista sin escribir nada
opusmate-cli.exe convert "D:\Musica\tema.flac" "D:\Musica\Opus\tema.opus" opus --quality auto --dry-run

# Convertir una carpeta en paralelo conservando la estructura
opusmate-cli.exe convert-folder "D:\Musica" "D:\Musica\Opus" opus --quality 128 --threads 4

# Analizar archivos y generar un informe
opusmate-cli.exe scan "D:\Musica" --report "D:\Musica\informe.json"

# Comparar original y conversión
opusmate-cli.exe compare "D:\Musica\tema.flac" "D:\Musica\Opus\tema.opus"

# Verificar reglas de marcas de agua sin modificar nada
opusmate-cli.exe watermarks clean "D:\Musica" --rules rules.example.toml --dry-run
```

La CLI incluye además `library`, `metadata`, `normalize`, `organize`, `covers`,
`cue`, `duplicates`, `playlist`, `backup`, `backups`, `restore`, `bitrate` y
`config`. Consulta `--help` en cada comando.

La conversión desde la CLI toma `clean_tags`, `normalize`, `copy_covers`,
`target_lufs`, el bitrate y la carpeta de salida de la configuración persistente
cuando no se pasan opciones. Puedes cambiarlos con `opusmate-cli.exe config set`
(consulta `config --help`).

## Rendimiento

Mediciones reales de la compilación 0.5.0 en el equipo de desarrollo. Los
tiempos varían según CPU, disco, tamaño de los archivos y carga del sistema; no
son una promesa de velocidad.

| Medición | Resultado |
|---|---:|
| `opusmate-app.exe` (release, sin FFmpeg) | 14,12 MiB (14 807 552 bytes) |
| `opusmate-cli.exe` (release) | 10,41 MiB (10 915 840 bytes) |
| `OpusMate-portable.zip` (con FFmpeg LGPL) | 59,4 MiB (62 305 012 bytes) |
| Instalador NSIS | 44,50 MiB (46 666 429 bytes) |
| Carpeta de prueba | 12 pistas FLAC de 90 s (18 min; 95,0 MiB) |
| Tamaño antes → después | 99 582 799 → 14 356 960 bytes (85,6 % menos) |
| Tiempo total de conversión | 19,3 s (1,6 s por pista) |
| Velocidad media | 0,62 pistas/s; unas 56× el tiempo real |
| Equipo de prueba | Intel Core i7-14700F (20 núcleos, 28 hilos), 32 GB de RAM, Windows 11 |

La carpeta de prueba se generó con audio sintético y se convirtió con el FFmpeg
LGPL 8.1.4 que se distribuye en el paquete (`--quality 128 --threads 6`). La
medición incluye la conversión completa, no la generación de los archivos de
origen. El ahorro depende mucho del origen: desde un FLAC o WAV es mayor que
desde un MP3 ya comprimido.

La conversión está dominada por FFmpeg. El núcleo evita trabajo redundante:
escaneo incremental, paralelismo, omisión de Opus que no mejoran su bitrate y
medición del origen con `lofty` sin lanzar `ffprobe` por archivo.

## Compilar desde el código

Necesitas:

- Rust estable 1.88 o posterior y las **Build Tools de Visual Studio** con la
  carga de trabajo «Desarrollo para el escritorio con C++» (MSVC).
- Node.js 22 y npm.
- WebView2 para ejecutar la app (Windows 11 lo incluye).

Compila la CLI:

```powershell
cargo build --release -p opusmate-cli
.\target\release\opusmate-cli.exe --help
```

Inicia la app en desarrollo:

```powershell
cd apps\opusmate-app
npm ci
npm run tauri dev
```

Genera el paquete portátil (descarga FFmpeg LGPL la primera vez):

```powershell
cd apps\opusmate-app
npm run build:portable
```

El resultado es `apps\opusmate-app\src-tauri\target\OpusMate-portable.zip`.

Genera el instalador NSIS:

```powershell
cd apps\opusmate-app
npm run tauri build
```

### Comprobaciones

Desde la raíz:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Desde `apps\opusmate-app`:

```powershell
npm run lint
npm run build
```

Las pruebas Rust usan fixtures locales y no necesitan FFmpeg instalado. La
prueba de conversión sin `ffprobe` se omite si no encuentra FFmpeg.

## Estructura del repositorio

```text
opusmate/
├─ crates/
│  ├─ opusmate-core/     Núcleo Rust: conversión, biblioteca, metadatos, reglas
│  └─ opusmate-cli/      CLI sobre el núcleo
├─ apps/
│  └─ opusmate-app/      Interfaz React + Tauri 2 y empaquetado
│     ├─ src/            Componentes y estilos
│     ├─ src-tauri/      Comandos Tauri, almacenamiento y configuración
│     └─ scripts/        Preparación de FFmpeg y paquete portátil
├─ docs/                 Capturas, demo y notas de FFmpeg
├─ .github/              CI, release y plantillas de issues
├─ CHANGELOG.md
├─ LICENSE
├─ FFMPEG-LICENSE.txt
├─ THIRD-PARTY-NOTICES.md
└─ rules.example.toml    Reglas de limpieza, marcas de agua y texto
```

## Roadmap

Sin fechas cerradas; prioridades abiertas:

- Perfiles de conversión guardables y reutilizables.
- Editor visual de reglas de marcas de agua.
- Verificación de integridad de la biblioteca y reparación de etiquetas.
- Más ayuda contextual para elegir bitrate según el uso (móvil, coche, archivo).
- Evaluar un modo de ejecutable único, solo si no complica las actualizaciones
  ni los avisos de licencia. Ver [docs/ffmpeg.md](docs/ffmpeg.md).

## Contribuir

Las contribuciones son bienvenidas. Antes de abrir un cambio, lee
[CONTRIBUTING.md](CONTRIBUTING.md) y ejecuta las comprobaciones de formato,
clippy, tests y frontend.

- [Informar de un error](https://github.com/MarioMunPeq/opusmate/issues/new?template=bug.yml)
- [Proponer una sugerencia](https://github.com/MarioMunPeq/opusmate/issues/new?template=sugerencia.yml)
- [Abrir una pull request](https://github.com/MarioMunPeq/opusmate/compare)

La interfaz está disponible en español e inglés (se cambia en **Ajustes**) y la
lógica de negocio vive en `opusmate-core`, sin dependencias de Tauri.

## Licencia y créditos

OpusMate se distribuye bajo licencia [MIT](LICENSE).

- **FFmpeg**: se incluye una compilación LGPL en el paquete portátil y en el
  instalador. Consulta [FFmpeg Legal](https://ffmpeg.org/legal.html) y
  [FFMPEG-LICENSE.txt](FFMPEG-LICENSE.txt). Las compilaciones GPL requieren
  cumplir GPL en lugar de LGPL.
- **Chromaprint / fpcalc**: opcional para huellas acústicas; no se redistribuye.
- **rsgain**: opcional y no redistribuido; la normalización R128 propia no lo
  necesita.
- **lofty**, **Symphonia**, **Tauri**, **React** y el resto de dependencias
  conservan sus licencias originales. El detalle está en
  [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).

Gracias a los proyectos de código abierto que hacen posible OpusMate, y a
quienes prueban la app y reportan problemas.
