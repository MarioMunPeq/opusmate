# opusmate

Convierte tu música a **Opus, MP3, AAC o FLAC** con `ffmpeg`, limpia las
marcas que dejan webs como spotdown o y2mate con `mutagen`, normaliza el
volumen con `rsgain`/R128 y mantén una biblioteca SQLite con lo ya convertido.
Los originales no se tocan.

Nació como un script suelto (`a_opus.py`) y ahora es un paquete instalable con
una CLI basada en `typer` + `rich` y una interfaz gráfica opcional
(`customtkinter`). Toda la lógica vive en `opusmate.core`, sin depender de la
terminal, para poder reutilizarla desde la GUI, un servidor o un script.

[Descargar la última versión](https://github.com/MarioMunPeq/opusmate/releases)
· [Informar de un problema](https://github.com/MarioMunPeq/opusmate/issues)

## Características

- Conversión de `mp3`, `m4a`, `flac`, `wav`, `ogg`, `wma` y `aac` a **Opus,
  MP3, AAC o FLAC**.
- Conversión **en paralelo** (`--jobs`).
- Presets numéricos (`64`, `96`, `128`, `160`, `192`, `256` kbps), bitrate
  manual con `--kbps` / preset `personalizado` o **`auto`** según el original.
- **Bitrate inteligente**: nunca supera el del archivo de entrada; si pides más,
  se limita y se muestra un aviso.
- **Detección de falsos sin pérdida**: analiza el espectro de FLAC/WAV para
  avisar si en realidad provienen de un MP3/AAC.
- **Comparación** original/convertido: tamaño, reducción, bitrate, diferencia
  de loudness y similitud espectral, base para escuchar A/B y ahorro total de
  una biblioteca.
- **División de álbumes** con `.cue` + imagen única (FLAC/WAV/APE/AIFF) directa a
  pistas Opus, con tags y carátula, sin duplicar la imagen en disco.
- **Biblioteca SQLite** incremental (`library scan|list|stats`) que recuerda
  tags, hash, duración y conversiones para saltar trabajo ya hecho.
- Normalización **R128** en Opus, guardando la ganancia Q7.8 en `OpusHead`,
  y ReplayGain con rsgain para el resto de formatos.
- **Búsqueda recursiva** conservando la estructura de subcarpetas en la salida.
- Limpieza de tags configurable mediante un archivo **TOML**; las reglas de
  spotdown/y2mate vienen incluidas por defecto.
- **Detección de marcas de agua** por patrones (URLs, dominios, webs de
  descarga) y por textos repetidos en muchos archivos, con lista blanca.
- **Edición de metadatos en lote**: artista, álbum, género, año, pista,
  autorrelleno desde el nombre, renombrado desde los tags, normalización de
  mayúsculas/espacios y eliminación de ruido como `(Official Video)` o `[Lyrics]`.
- **Carátulas**: extraer, incrustar, borrar, redimensionar/comprimir y buscar
  online con MusicBrainz + Cover Art Archive (sin API key).
- **Duplicados**: agrupa por tags, nombre, duración, hash o huella acústica
  (chromaprint) y propone conservar el de mejor calidad. Nunca borra: mueve a
  una carpeta `duplicados` o a la papelera.
- **Organización** en `Artista/Álbum`, listas **M3U/M3U8**, informes **JSON/CSV**,
  copias de seguridad con deshacer, configuración persistente y objetivo LUFS
  configurable.
- Renombrado con plantilla, por ejemplo `{artist} - {title}`.
- Copia la carátula incrustada del archivo original.
- **`--dry-run`** en todos los comandos que modifican archivos.
- Salta los archivos que ya tienen su salida y marca como fallidos los que
  ffmpeg no puede leer (posibles archivos corruptos).
- Comprobación de `ffmpeg` y `rsgain` al arrancar, con mensajes de ayuda.
- Barra de progreso y tabla resumen en la terminal.
- **Interfaz gráfica** con arrastrar y soltar, progreso, cancelación y registro
  de lo que va haciendo.
- **`.exe` de Windows** con ffmpeg y rsgain incluidos (ver la sección de
  compilación más abajo).

## Requisitos

- Python 3.10 o superior.
- [`ffmpeg`](https://ffmpeg.org/) en el `PATH` (incluye `ffprobe`).
- [`rsgain`](https://github.com/complexlogic/rsgain/releases) para normalizar
  con ReplayGain los formatos que no sean Opus. Los Opus se normalizan con R128
  usando solo `ffmpeg`. Si falta rsgain, la conversión y el R128 funcionan igual,
  pero se avisa de que no se normalizó el resto.

En Windows:

```powershell
winget install Gyan.FFmpeg
# rsgain: descarga el .exe y ponlo en el PATH, o usa --rsgain RUTA
```

Si usas el `.exe` de Windows, no necesitas instalar nada de esto: el ejecutable
ya incluye ffmpeg y rsgain.

## Instalación

Desde el repositorio:

```powershell
git clone https://github.com/MarioMunPeq/opusmate.git
cd opusmate
python -m venv .venv
.venv\Scripts\Activate.ps1
pip install .
```

Para desarrollo (incluye pytest y ruff):

```powershell
pip install -e ".[dev]"
```

Opcional: instala el extra `covers` para que Pillow rellene el ancho y alto de
las carátulas incrustadas (sin él, la carátula se copia igualmente):

```powershell
pip install ".[covers]"
```

Para enviar duplicados a la papelera instala el extra `duplicates`. La búsqueda
por huella acústica requiere además el ejecutable `fpcalc` de Chromaprint en el
`PATH`; opusmate lo comprueba al solicitar esa opción y muestra cómo instalarlo
si no está disponible.

```powershell
pip install ".[duplicates]"
```

Para usar la interfaz gráfica, instala el extra `gui`:

```powershell
pip install ".[gui]"
opusmate gui
# o directamente:
opusmate-gui
```

También puedes instalarlo como herramienta aislada con
[`pipx`](https://pipx.pypa.io/):

```powershell
pipx install .
```

Comprueba que funciona:

```powershell
opusmate --help
opusmate --version
```

## Uso

### Interfaz gráfica

```powershell
opusmate gui
# equivalente al punto de entrada dedicado:
opusmate-gui
```

La barra lateral contiene **Convertir, Comparar, Biblioteca, Marcas de agua,
Metadatos, Carátulas, Duplicados y Ajustes**. Arrastra archivos o carpetas a
cualquier sección; las herramientas muestran primero un análisis y una vista
previa, y solicitan confirmación antes de aplicar cambios. Los cambios de tags,
carátulas, nombres y movimientos de duplicados se pueden deshacer desde
**Deshacer último cambio**.

En **Convertir**, elige calidad (64–256 kbps, automático o personalizado),
formato, salida y objetivo LUFS. La tarea corre en segundo plano, muestra
progreso y se puede cancelar. **Comparar** presenta tamaño, reducción,
loudness y espectro; prepara dos fragmentos del mismo punto para alternar A/B.
**Biblioteca** permite buscar, filtrar, ordenar y seleccionar varias filas.
Los ajustes de calidad, carpeta, reglas y tema se guardan desde **Ajustes**.

![Placeholder de captura de la interfaz gráfica](docs/opusmate-gui-placeholder.svg)

> **GIF de demostración:** pendiente de grabar para una próxima publicación.

### Convertir

```powershell
# Toda la carpeta (y subcarpetas) a la carpeta "opus" de la entrada
opusmate convert "D:\Musica"

# Elegir salida y calidad
opusmate convert "D:\Musica" -o "D:\Musica\Opus" --preset 160

# Convertir a MP3, AAC (.m4a) o FLAC sin pérdida
opusmate convert "D:\Musica" --format mp3 --preset 192
opusmate convert "D:\Musica" --format aac --preset 128
opusmate convert "D:\Musica" --format flac

# Bitrate manual: usa el preset "personalizado"
opusmate convert "D:\Musica" --preset personalizado --kbps 200 --jobs 6

# Simular sin escribir nada
opusmate convert "D:\Musica" --preset 128 --dry-run

# Sin normalizar / sin limpiar tags / sin carátulas
opusmate convert album --no-normalize --no-clean --no-covers

# Objetivo de volumen distinto y informe del lote
opusmate convert album --target-lufs -16 --report conversion.json

# Plantilla de nombre personalizada
opusmate convert album --template "{track}. {artist} - {title}"

# Bitrate automático según el original (nunca lo supera)
opusmate convert "D:\Musica" --preset auto

# Analizar el espectro de FLAC/WAV para detectar falsos sin pérdida
opusmate convert "D:\Musica" --check-lossless

# No usar la biblioteca SQLite para saltar conversiones ya registradas
opusmate convert "D:\Musica" --no-library
```

Por defecto la salida es `<entrada>/opus` (si la entrada es un archivo, se usa
su carpeta: `<carpeta del archivo>/opus`). Si la entrada es una carpeta, se
reproduce su estructura:

```
D:\Musica\Artista\Album\01 - Tema.flac
  -> D:\Musica\opus\Artista\Album\Artista - Tema.opus
```

Los archivos existentes se saltan salvo que uses `--overwrite`.

Con `--preset auto` se elige el bitrate según cada archivo: un MP3 de 320 kbps
usa `256`, uno de 150 usa `128`, y un FLAC/WAV usa el valor de la configuración
(128 por defecto). En cualquier modo, si pides un bitrate mayor que el del
original, se limita a ese valor y se avisa en el resumen. FLAC ignora el
bitrate por ser sin pérdida.

`--check-lossless` (activo por defecto) decodifica una muestra de los FLAC/WAV
y analiza su espectro; si casi no hay energía por encima de 16 kHz, avisa de que
el archivo probablemente se creó a partir de un MP3/AAC.

La conversión se registra en una base SQLite (`%LOCALAPPDATA%\opusmate\library.sqlite3`
o `OPUSMATE_LIBRARY`), de modo que las siguientes ejecuciones saben qué origen
ya generó qué destino. Usa `--no-library` para desactivarla o `--library-path`
para indicar otra base.

### Limpiar tags

```powershell
# Limpieza con las reglas de serie
opusmate clean "D:\Musica\Opus"

# Usar un TOML propio y ver los cambios sin guardarlos
opusmate clean "D:\Musica\Opus" --rules rules.toml --dry-run
```

### Normalizar volumen

```powershell
opusmate normalize "D:\Musica\Opus"

# Indicar dónde está rsgain (solo para formatos que no sean Opus)
opusmate normalize "D:\Musica\Opus" --rsgain "C:\Tools\rsgain\rsgain.exe"

# Objetivos recomendados: -23 (EBU R128), -18 (por defecto) o -16 (móvil)
opusmate normalize "D:\Musica\Opus" --target-lufs -16
```

Los archivos **Opus se normalizan con R128**: se mide el volumen integrado con
`ffmpeg ebur128` y se suma la ganancia Q7.8 (`round(dB × 256)`) al campo
`output gain` de `OpusHead`. Se conserva el tamaño de la página Ogg y se
recalcula su CRC. El resto de formatos (MP3, FLAC, AAC…) se normalizan con
**rsgain** en modo pista, saltando los que ya tengan ReplayGain.
Una carpeta solo con formatos no Opus usa el modo `easy` de rsgain (recursivo y
con 4 hilos); una carpeta mixta procesa los Opus con R128 y el resto con rsgain.

### Escanear y detectar corrupción

```powershell
# Decodifica el audio completo para detectar archivos corruptos
opusmate scan "D:\Musica"

# Análisis rápido (solo comprueba que se pueden abrir)
opusmate scan "D:\Musica" --quick
```

### Detectar y limpiar marcas de agua

```powershell
# Solo analiza: muestra (archivo, campo, texto) y no modifica nada
opusmate watermarks "D:\Musica"

# Limpia tags y nombres después de confirmar
opusmate watermarks "D:\Musica" --apply

# Sin preguntar, sin tocar nombres y guardando copia
opusmate watermarks "D:\Musica" --apply --yes --no-filenames --backup

# Ajustar el umbral de textos repetidos y guardar el análisis
opusmate watermarks "D:\Musica" --min-repeats 5 --report marcas.csv
```

Se combinan dos estrategias: expresiones regulares para URLs, dominios,
`www.`, frases como `downloaded from`, `ripped by` o `free download`, y nombres
conocidos de webs de descarga; además, un texto idéntico que aparece en varios
archivos en campos como `comment`, `description` o `album` se marca como
sospechoso. La lista blanca y los patrones se configuran en el TOML (ver más
abajo). Sin `--apply` el comando es solo un análisis.

### Metadatos en lote

```powershell
# Cambiar los mismos campos en varios archivos
opusmate meta edit "D:\Musica" --artist "Nuevo Artista" --album "Álbum" --year 1999

# Vaciar campos concretos
opusmate meta edit album --clear comment --clear encoder

# Rellenar los tags que falten desde el nombre "Artista - Tema.mp3"
opusmate meta autofill "D:\Musica"

# Renombrar los archivos usando sus tags
opusmate meta rename "D:\Musica" --template "{track}. {artist} - {title}"

# Quitar (Official Video), [Lyrics], HD, espacios dobles y normalizar mayúsculas
opusmate meta normalize "D:\Musica" --fields artist,title,album --dry-run

# Listar archivos con tags incompletos (sale con código 1 si hay alguno)
opusmate meta incomplete "D:\Musica" --require artist,title,album

# Eliminar comentarios, encoder, URLs y otros campos innecesarios
opusmate meta prune "D:\Musica"
```

Los comandos que escriben aceptan `--dry-run`, `--backup` y `--report`. Las
reglas de texto (patrones de ruido, estilo de mayúsculas y palabras pequeñas)
se pueden personalizar con `--rules`.

### Carátulas

```powershell
# Extraer las carátulas incrustadas a <entrada>/covers
opusmate covers extract "D:\Musica"

# Extraer redimensionando a 600 px
opusmate covers extract album --max-px 600 --quality 85

# Incrustar una imagen en un archivo o carpeta
opusmate covers embed album --image portada.jpg --replace

# Borrar, redimensionar o recomprimir las carátulas existentes
opusmate covers remove album
opusmate covers resize album --max-px 600 --quality 85

# Listar los archivos sin carátula (o guardarlo en un informe)
opusmate covers missing "D:\Musica" --report sin_caratulas.csv

# Buscar online solo donde falte carátula (MusicBrainz + Cover Art Archive)
opusmate covers fetch "D:\Musica" --only-missing
```

`covers fetch` no necesita API key. El redimensionado usa Pillow; si no está
instalado, el comando lo explica y el resto de operaciones siguen funcionando.

### Duplicados

```powershell
# Analizar por tags (artista + título)
opusmate dupes "D:\Musica"

# Otros criterios
opusmate dupes "D:\Musica" --by name
opusmate dupes "D:\Musica" --by duration --duration-tolerance 2
opusmate dupes "D:\Musica" --by hash
opusmate dupes "D:\Musica" --by fingerprint   # requiere fpcalc (chromaprint)

# Mover los duplicados a <entrada>/duplicados después de confirmar
opusmate dupes "D:\Musica" --apply

# Elegir otra carpeta o enviarlos a la papelera (requiere send2trash)
opusmate dupes "D:\Musica" --apply --dest "D:\Duplicados"
opusmate dupes "D:\Musica" --apply --trash --yes
```

El comando propone conservar el archivo de mayor calidad (sin pérdida > mayor
bitrate > mayor tamaño) y **nunca borra directamente**: mueve el resto a una
carpeta o a la papelera del sistema.

### Organizar y crear listas

```powershell
# Copiar a Artista/Álbum/Tema (o --move para mover)
opusmate organize "D:\Descargas" --output "D:\Biblioteca"

# Plantilla con carpetas
opusmate organize "D:\Descargas" -o "D:\Biblioteca" --template "{artist}/{album}/{track} - {title}"

# Crear una lista M3U (o M3U8 extendida con #EXTINF)
opusmate playlist "D:\Biblioteca\Artista\Álbum"
opusmate playlist "D:\Biblioteca" -o biblioteca.m3u --extended
```

### Comparar original y convertido

```powershell
# Comparar un archivo: tamaño, bitrate, loudness y calidad espectral
opusmate compare "D:\Musica\Album\tema.flac" "D:\Musica\opus\Album\tema.opus"

# Sin métricas de calidad (solo tamaño/bitrate, no necesita ffmpeg)
opusmate compare original.flac convertido.opus --no-quality

# Preparar el mismo fragmento de ambos para escuchar A/B
opusmate compare original.flac convertido.opus --position 45 --ab-duration 10 --ab-dir ab\

# Ahorro total de una biblioteca (empareja por artista/título o nombre)
opusmate compare "D:\Musica" "D:\Musica\opus" --no-quality --report ahorro.json
```

`compare` muestra tamaño antes/después, bytes y porcentaje de reducción,
bitrate, diferencia de loudness (LU) y una estimación objetiva de calidad
basada en la similitud del espectro y la diferencia media en dB. Es una
alternativa práctica a ViSQOL/PEAQ (que no se empaquetan) usando solo `ffmpeg`:
sirve para detectar conversiones claramente destructivas, no como certificación
perceptual. La opción `--ab-dir` extrae dos WAV con el **mismo punto de inicio y
duración** para que la GUI pueda alternar entre original y convertido sin
desfase.

### Dividir un álbum desde `.cue`

```powershell
# .cue + imagen única (FLAC, WAV, APE o AIFF) a pistas Opus
opusmate split "D:\Musica\Album\album.cue"

# Elegir imagen, carpeta y calidad
opusmate split album.cue --image album.flac -o "D:\Musica\Album\Pistas" --preset 160

# Ver las pistas y destinos sin cortar nada
opusmate split album.cue --dry-run
```

Cada pista se corta **directamente a Opus** con `ffmpeg` (sin WAV intermedios ni
copiar la imagen completa), conservando `INDEX 01` para el inicio y calculando
la duración con el inicio de la pista siguiente. Se aplican los tags del CUE
(título, intérprete, álbum, género, año, pista) y se incrusta la carátula
incrustada en la imagen o un `cover.jpg`/`folder.jpg` de la carpeta. Los títulos
repetidos se desambiguan con `(2)`, `(3)`… y las pistas ya existentes se saltan
salvo `--overwrite`.

### Biblioteca SQLite

```powershell
# Escanear solo archivos nuevos o modificados (tamaño + fecha)
opusmate library scan "D:\Musica"

# Listar con filtros y buscar en tags o rutas
opusmate library list --status converted --search "Artista"
opusmate library list --limit 50 --report biblioteca.json

# Totales, estados y ahorro de las conversiones registradas
opusmate library stats
```

La base guarda ruta, tamaño, fecha, SHA-256, duración, bitrate, si es sin
pérdida, formato, tags principales, estado (`pending`, `converted`, `failed`) y
la ruta convertida. El escaneo incremental omite los archivos cuyo tamaño y
`mtime` no han cambiado. `convert` registra cada conversión y puede saltarse
las ya hechas. La ruta por defecto es `%LOCALAPPDATA%\opusmate\library.sqlite3`
(configurable con `OPUSMATE_LIBRARY` o `--db`).

## Rendimiento

Se perfiló con `cProfile` un escaneo y conversión a Opus de archivos WAV
sintéticos usando el `ffmpeg` local. En el perfil de 12 pistas (0,543 s), la
ejecución y comunicación con procesos `ffmpeg` ocupó 0,367 s; el escaneo SQLite,
0,093 s. La biblioteca ahora reutiliza tags y bitrate ya escaneados cuando
tamaño y fecha de modificación coinciden, y actualiza el estado de conversión
sin volver a analizar el audio.

Medición antes/después, mismo equipo, 40 WAV mono (22,05 kHz, 3 s), salida Opus
96 kbps y escaneo SQLite incluido:

| Trabajadores | Antes | Después | Cambio |
|---:|---:|---:|---:|
| 1 | 1,691 s | 1,626 s | −3,8 % |
| 4 | 0,529 s | 0,496 s | −6,2 % |

Las cifras son orientativas y la mejora de caché es modesta; el coste dominante
sigue siendo `ffmpeg`. El `ThreadPoolExecutor` coordina conversiones que ya se
ejecutan en procesos externos, y en esta prueba cuatro trabajadores redujeron
el tiempo total alrededor de 3,3 veces frente a uno. No se añadió Rust/PyO3:
no aceleraría el cuello de botella medido y no justificaría otra dependencia
ni una ruta de compilación.

### Informes, copias y configuración

Casi todos los comandos aceptan `--report informe.json` o `--report informe.csv`
para guardar el resultado. Los comandos que modifican archivos aceptan
`--backup` para crear una copia antes de tocar nada:

```powershell
opusmate backups                       # lista las copias disponibles
opusmate restore "C:\...\backups\20260101-120000-meta-normalize"
opusmate restore <copia> --dry-run     # ver qué se restauraría
```

La configuración persistente se guarda en `%APPDATA%\opusmate\config.toml`
(o en `OPUSMATE_CONFIG`, o en `XDG_CONFIG_HOME`):

```powershell
opusmate config show
opusmate config path
opusmate config set bitrate 160
opusmate config set format mp3
opusmate config set target_lufs -16
opusmate config set jobs 4
opusmate config set output "D:\Musica\Convertido"
opusmate config reset
```

Claves disponibles: `bitrate`, `format`, `jobs`, `normalize`, `clean_tags`,
`copy_covers`, `target_lufs`, `template` y `output`. Las copias de seguridad se
guardan en `%LOCALAPPDATA%\opusmate\backups` (o en `OPUSMATE_BACKUP_DIR`).

### Presets

| Preset | Bitrate | Pensado para                                   |
|--------|---------|------------------------------------------------|
| `64`   | 64 kbps | Podcasts, audiolibros, almacenamiento limitado |
| `96`   | 96 kbps | Móvil, auriculares normales                    |
| `128`  | 128 kbps| Valor por defecto                              |
| `160`  | 160 kbps| Equipos decentes, archivos algo más grandes    |
| `192`  | 192 kbps| Biblioteca de calidad media-alta               |
| `256`  | 256 kbps| Máxima calidad con pérdida                     |
| `auto` | variable| Elige según el original, sin superar su bitrate|

Con el preset `personalizado` es obligatorio indicar `--kbps`. No se puede
combinar un preset numérico con `--kbps`. FLAC es sin pérdida e ignora el
bitrate. Los nombres históricos `ahorro`, `movil` y `calidad` se aceptan por
compatibilidad con la interfaz gráfica, pero la CLI muestra solo los numéricos
más `auto`.

## Windows: aplicación `.exe`

El ejecutable es autónomo: no necesita Python, ni ffmpeg, ni rsgain instalados
en el equipo.

Para compilarlo necesitas Windows, Python 3.10 o superior y conexión a
internet. Desde la raíz del repositorio:

```powershell
.\build_exe.ps1
```

El script instala las dependencias de compilación, descarga ffmpeg y rsgain
para Windows en `build/vendor` (solo la primera vez) y genera:

```
dist\opusmate.exe
```

Haz doble clic en `opusmate.exe` para abrir la interfaz gráfica. En el primer
arranque el ejecutable extrae sus binarios internos a una carpeta temporal, por
lo que puede tardar unos segundos.

Opciones útiles:

```powershell
.\build_exe.ps1 -Force     # vuelve a descargar ffmpeg y rsgain
.\build_exe.ps1 -OneDir    # genera dist\opusmate\ en vez de un único .exe
python build_exe.py        # si ya tienes las dependencias instaladas
```

Los binarios descargados (`build/vendor`), el icono generado y el resultado
(`dist/`) están en `.gitignore`: no se suben al repositorio. En tiempo de
ejecución, opusmate busca ffmpeg, ffprobe y rsgain primero dentro del paquete y
después en el `PATH`.

## Reglas TOML (limpieza, marcas de agua y texto)

`opusmate` incluye reglas de spotdown/y2mate. Puedes copiar
[`rules.example.toml`](rules.example.toml) y adaptarlo. Un mismo archivo puede
combinar las secciones `[cleanup]`, `[watermarks]` y `[text]`:

```toml
[cleanup]
# Expresiones regulares que se eliminan de los tags
patterns = [
  'https?://\S*spotdown\S*',
  '\[?\s*spotdownloader\.com\s*\]?',
  '_?spotdown\.org',
  '\[?\s*y2mate[^\]\s]*\]?',
]

# Campos que se borran si al limpiarlos quedan vacíos
free_fields = ["comment", "comments", "description", "url", "website", "www", "purl"]

# Caracteres que se recortan de los extremos
trim_chars = " ._-"

[watermarks]
# Patrones de marcas de agua (URLs, dominios, webs de descarga...)
patterns = [
  'https?://\S+',
  '\bwww\.\S+',
  '\bdownloaded\s+(?:from|at|via|by)\b[^.;\n]*',
  '\bripped\s+by\b[^.;\n]*',
  '\bfree\s+download\b[^.;\n]*',
]
# Textos que nunca deben marcarse, aunque encajen con un patrón
whitelist = ['miweb-permitida\.com']
# Campos donde buscar textos repetidos entre archivos
frequency_fields = ["comment", "description", "album"]
min_repeats = 3

[text]
# Ruido habitual en títulos de vídeos y descargas
noise_patterns = [
  '\(\s*(?:official\s+)?(?:video|audio)\s*\)',
  '\[\s*(?:official\s+)?(?:lyrics?|letra)\s*\]',
  '\b(?:full\s*hd|hd|hq|4k|1080p|720p)\b',
]
# title, sentence, lower, upper o none
casing = "title"
small_words = ["de", "del", "la", "las", "los", "y", "of", "the"]
trim_chars = " ._-–—"
```

También se acepta un TOML plano con las claves de limpieza en la raíz, sin
sección `[cleanup]`. Las expresiones se aplican sin distinguir mayúsculas y
minúsculas. Los campos que no están en `free_fields` se conservan intactos si
quedan vacíos, para no perder información.

## Plantillas de nombre

Campos disponibles en `convert`, `meta rename` y `split`:

| Campo             | Contenido                                   |
|-------------------|---------------------------------------------|
| `{artist}`        | Artista(s), separados por coma              |
| `{primary_artist}`| Primer artista cuando hay `feat.`/`ft.`     |
| `{featuring}`     | Artistas invitados (`feat.`, `ft.`, `with`) |
| `{albumartist}`   | Artista del álbum                           |
| `{title}`         | Título                                      |
| `{album}`         | Álbum                                       |
| `{track}`         | Número de pista                             |
| `{disc}`          | Número de disco                             |
| `{year}`          | Año                                         |
| `{genre}`         | Género                                      |
| `{original}`      | Nombre del archivo original                 |

Los números aceptan formato de Python: `{track:02}` o `{track:02d}` producen
`03`. La plantilla por defecto es `{artist} - {title}`. Si no hay título, se usa
el nombre original quitando un posible prefijo numérico (`01 - Tema` → `Tema`).
Los caracteres no válidos para Windows (`< > : " / \ | ? *`), los caracteres de
control y los puntos/espacios finales se eliminan; los nombres reservados
(`CON`, `PRN`, `AUX`, `NUL`, `COM1`…`COM9`, `LPT1`…`LPT9`) se escapan con `_`.

`{artist}` usa el artista principal cuando hay colaboraciones; el nombre
completo sigue disponible en `organize` como `{artist_full}` y los invitados en
`{featuring}`. `organize` usa una plantilla de ruta con `/`, por defecto
`{artist}/{album}/{track} - {title}`.

## Estructura del proyecto

```
src/opusmate/
├── cli.py              # CLI con typer + rich
├── gui.py              # interfaz gráfica (customtkinter + tkinterdnd2)
└── core/
    ├── audio.py        # tamaño, duración, bitrate y detección sin pérdida
    ├── backup.py       # copias de seguridad y restauración
    ├── bitrate.py      # modo auto y límite al bitrate del original
    ├── compare.py      # comparación, métricas y fragmentos A/B
    ├── config.py       # configuración persistente en TOML
    ├── convert.py      # ffmpeg y comprobación de herramientas
    ├── covers.py       # extracción, incrustación, borrado y búsqueda online
    ├── cue.py          # parser CUE y división directa a pistas Opus
    ├── duplicates.py   # agrupación y movimiento de duplicados
    ├── files.py        # búsqueda recursiva de audio y salida por defecto
    ├── formats.py      # Opus, MP3, AAC y FLAC
    ├── library.py      # biblioteca SQLite incremental
    ├── metadata.py     # edición, normalización y auditoría de tags
    ├── metatags.py     # lectura/escritura de tags entre formatos
    ├── naming.py       # plantillas y nombres seguros
    ├── organize.py     # organización Artista/Álbum
    ├── pipeline.py     # planificación, cancelación y conversión en paralelo
    ├── playlist.py     # listas M3U/M3U8
    ├── presets.py      # presets numéricos de bitrate y modo auto
    ├── r128.py         # normalización R128 (gain Q7.8 en OpusHead)
    ├── replaygain.py   # rsgain y objetivo LUFS
    ├── report.py       # informes JSON/CSV
    ├── scan.py         # análisis y detección de corrupción
    ├── spectrum.py     # FFT y detección de falsos sin pérdida
    ├── tags.py         # limpieza de tags compatible con versiones previas
    ├── watermarks.py   # detección de marcas de agua
    └── tools.py        # localización de binarios empaquetados
build_exe.py            # compila dist/opusmate.exe con PyInstaller
build_exe.ps1           # atajo de compilación para Windows
```

`opusmate.core` no importa nada de la CLI ni de la GUI: se puede reutilizar
desde cualquier interfaz.

## Desarrollo

```powershell
pip install -e ".[dev]"
pytest
ruff check .
```

El repositorio incluye GitHub Actions para ejecutar tests en Linux y Windows
(3.10–3.14) y `ruff` en cada push y pull request.

## Licencias

opusmate se distribuye bajo MIT; consulta [LICENSE](LICENSE). Las dependencias
incluidas en el ejecutable mantienen sus propias licencias:

- **FFmpeg:** LGPL o GPL según las opciones de compilación y bibliotecas
  habilitadas. El ejecutable de Windows descarga una compilación de
  [Gyan.dev](https://www.gyan.dev/ffmpeg/builds/); consulta su licencia,
  configuración y fuentes correspondientes, y verifica `ffmpeg -L`.
- **rsgain:** licencia BSD de dos cláusulas; el paquete descargado incluye el
  aviso y las condiciones en `LICENSE.txt`. Proyecto:
  [complexlogic/rsgain](https://github.com/complexlogic/rsgain).
- **Chromaprint (`fpcalc`):** herramienta opcional externa; se distribuye bajo
  sus propios términos. No se incluye en el `.exe`.

Las licencias de FFmpeg y rsgain no cambian la licencia del código de opusmate.
Antes de redistribuir un ejecutable compilado, conserva los avisos requeridos y
cumple las obligaciones de la configuración concreta de FFmpeg que uses.

El antiguo script `a_opus.py` se conserva en la raíz como referencia histórica
del comportamiento original.
