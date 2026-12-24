# Changelog

## 0.10.1

- Afinados los tamaños de controles y la tabla de Biblioteca en ventanas de escritorio.
- La paleta de comandos devuelve el foco al activador y las herramientas muestran claramente análisis y aplicación.
- Añadidos escenarios E2E para todos los grupos de operaciones, estados de tareas, temas e idiomas.

## 0.10.0

- Reorganizado el rail izquierdo con accesos visibles a letras online y búsqueda de carátulas; las operaciones de metadatos, carátulas, organización e informes se eligen desde la izquierda y el inspector queda para sus opciones.
- Las colas de conversión se guardan en los datos de la app, pueden pausarse entre pistas y reanudarse tras reiniciar; los archivos fallidos se reintentan por separado.
- Ajustes añade simulación global, retención configurable del historial y deshacer selectivo por archivo.
- Biblioteca serializa la inicialización de SQLite y añade una prueba de aperturas concurrentes; falta confirmar el aviso original en ejecución de Tauri.
- Añadidos E2E Playwright para navegación y tema, integrados en CI. Los navegadores se descargan en la caché local/runner y no se guardan en el repositorio.
- El informe por lote conserva el resultado y el motivo de los archivos omitidos y fallidos.
- Biblioteca compacta la vista para que solo la lista de pistas tenga scroll; se aclaran la conversión automática y la búsqueda online de carátulas.

## 0.9.9

- La búsqueda de letras ahora prefiere la letra sincronizada (LRC con marcas de tiempo) y la incrusta tal cual en el archivo; si no está disponible, usa la letra normal.

## 0.9.8

- Corregido el scroll de Biblioteca: la lista virtualizada vuelve a tener su propia zona de desplazamiento y el filtro aparece por encima de la tabla.
- Suavizado el indicador de progreso de las conversiones.
- Al iniciar, se omiten carpetas guardadas que ya no existen para evitar avisos innecesarios.

## 0.9.7

- Añadidos informes HTML autónomos con escape de contenido, además de JSON y CSV.
- Añadida a Biblioteca la estadística de espacio ahorrado en conversiones registradas.
- Añadido modo vigilancia recursivo con eventos nativos de Windows y espera de estabilidad antes de convertir.
- Añadida igualación de volumen LUFS al reproductor A/B sincronizado.
- Añadida búsqueda de letras en LRCLIB desde Metadatos, con caché local, vista previa y confirmación explícita antes de incrustarlas.
- Los perfiles de conversión guardan también la opción de sincronizar solo archivos nuevos en el destino elegido.
- Biblioteca permite exportar sus pistas y resumen de ahorro en HTML, JSON o CSV.
- Recortado FFmpeg para Windows de 134,1 MB a 5,32 MB (−96,03 %), con codecs/filtros usados por OpusMate, fuente fijada y avisos LGPL/BSD en ambos paquetes.
- Añadido historial persistente de operaciones reversibles, con línea de tiempo y deshacer desde la app.
- CI ejecuta el workspace en Windows, de acuerdo con el alcance del producto.
- Separados bajo demanda varios paneles para reducir el JavaScript inicial en torno a un 9 %.
- Para la siguiente versión grande quedan E2E/benchmarks, manifiestos de paquetes, fixture APE y pruebas manuales de la app instalada. Se descarta la identificación acústica con AcoustID.
- La v1.0 queda reservada para corrección de errores, revisión de paquetes/licencias y validación de instalación y actualización.

## 0.9.6

- Ajustada la selección automática de bitrate Opus según canales y tasa fiable del original.
- La conversión ignora estimaciones basadas en el tamaño total, identifica ALAC en M4A y avisa sobre pistas de audio adicionales.
- Normalización de conversión protegida por un techo de pico verdadero.

## 0.9.5

- Unificados botones, campos, etiquetas e iconos con una escala visual común.
- Añadidas entradas suaves por sección y microinteracciones ligeras para controles, selectores y zonas de arrastre; movimiento reducido desactiva los efectos.
- Mejorada la jerarquía visual de la Biblioteca y los estados de tarea.


## 0.9.4

- Añadida la sección independiente **Normalizar**, con ajuste R128 por LUFS y techo de pico verdadero para archivos Opus, sin recodificación.
- Reducida la altura de los interruptores de Ajustes y destacada la opción de normalización.
- Actualizados los atajos de sección para incluir Normalizar.
## 0.9.3

- Simplificado el avance de las tareas para dejar una sola barra principal y
  quitar indicadores redundantes de navegación y selección.
- Añadidos formatos rápidos de nombre, conservación explícita del nombre
  original, vista previa de la ruta calculada con los metadatos reales y el
  modo «Solo convertir a Opus».
- Añadida una opción para recrear las subcarpetas de origen dentro de una
  carpeta de salida personalizada.
- La plantilla de nombre elegida se recuerda entre sesiones; hay cinco formatos
  rápidos, más campos de metadatos y números de pista con ceros iniciales.
- Se pueden guardar hasta 20 formatos de nombre propios y usarlos tanto en
  Convertir como en Ajustes; cada formato guardado se puede borrar.
- Se pueden guardar hasta 20 perfiles de conversión con calidad, formato,
  tratamiento de metadatos, plantilla de nombre y destino.
- Reducido el movimiento decorativo: se retiraron el brillo móvil de los CTA,
  el pulso del borde al arrastrar y el vaivén del icono de la zona de entrada.
- Eliminada la línea animada de caducidad de los avisos; el avance de tarea
  queda reservado al indicador principal de conversión.
- Biblioteca vuelve a escanear al inicio hasta ocho carpetas recientes en serie;
  purga rutas ausentes solo en raíces disponibles y conserva las desconectadas.
- Las carpetas escaneadas manualmente también se recuerdan para el siguiente
  inicio; la carga inicial de plantillas ya no pisa el valor de Ajustes.
- La vista previa respeta el relleno de pista (`{track:03}`) y los controles de
  plantillas y perfiles se adaptan a inspectores estrechos.
- Movimiento reducido desactiva animaciones, transiciones y desplazamiento
  suave en toda la interfaz.

## 0.9.0

- Sustituido el Estudio visual de 0.8.5 por el rediseño **Analog Studio**. Se
  retiraron sus controles de apariencia, estado guardado y textos de interfaz;
  el tema Oscuro / Claro / Sistema permanece disponible.
- Renovadas las pantallas de Convertir, Comparar, Biblioteca, herramientas y
  Ajustes con una base visual común, tipografías locales y barra de transporte.
- Afinados contraste, tamaños mínimos, estados de foco y movimiento reducido;
  las animaciones usan transformaciones y opacidad.

## 0.8.5

- Nuevo **Estudio visual** en Ajustes: tema Oscuro, Claro o Sistema, color de
  acento con ocho presets y selector libre, cinco ambientes (Obsidiana, Grafito,
  Océano, Bosque y Arena), navegación amplia o compacta, densidad cómoda o
  compacta, ancho de contenido amplio o enfocado, bordes suaves o definidos y
  resplandor ambiental. Todo se aplica al instante y se recuerda en el equipo.
- Rediseño visual completo: superficies con profundidad y glass, gradientes
  suaves, tipografía más jerárquica, botones y campos con estados refinados,
  tablas más legibles, paleta de comandos, avisos y barras de progreso
  coherentes con el color elegido.
- Vista previa en vivo dentro de Ajustes y tema recordado antes de montar React
  para evitar destellos al abrir la aplicación.

## 0.8.0

- Tema claro completo y opción **Sistema** que sigue al sistema operativo en
  vivo, con transición inmediata desde **Ajustes** sin reiniciar.
- Paleta de comandos `Ctrl+K` más completa: secciones, elegir archivos o
  carpeta, analizar y aplicar de la herramienta activa, deshacer, cancelar
  tarea o apagado, cambiar tema o idioma y comprobar actualizaciones. Nuevos
  atajos `Ctrl+,` (Ajustes), `Ctrl+O` (abrir archivos) y `Ctrl+1–8`.
- Cada herramienta recuerda sus opciones entre sesiones (calidad, formato,
  filtros, columnas, etc.) partiendo de los ajustes globales.
- Notificación del sistema al terminar una conversión o tarea de más de 10 s,
  con permiso solicitado solo cuando hace falta.
- Opción **Apagar el equipo al terminar** para colas largas: programa
  `shutdown /s /t 60` solo si hubo archivos convertidos, con cuenta atrás
  visible y cancelable desde la app o la paleta.
- Menú contextual de Windows «Convertir con OpusMate» en archivos de audio y
  carpetas, activable desde **Ajustes**; escribe solo en `HKEY_CURRENT_USER`.
  La app usa una única instancia: si ya está abierta, recibe las rutas para
  convertirlas al momento.

## 0.7.0

- La interfaz ya está disponible en español e inglés. El idioma se elige en
  **Ajustes** (Automático, Español o English) y se aplica al instante, sin
  reiniciar la aplicación.
- En el primer arranque se detecta el idioma del sistema: si no es inglés, la
  app empieza en español.
- Todos los textos visibles están traducidos: menús, botones, avisos, errores,
  resúmenes de tareas, vista previa de cambios y guía inicial. Fechas, tamaños,
  números y plurales se adaptan a cada idioma.
- README en inglés completo y enlaces entre las versiones en español e inglés.

## 0.6.0

- Actualizaciones automáticas desde GitHub Releases en la versión instalada:
  al arrancar, en segundo plano y sin retrasar la interfaz, se consulta
  `latest.json`; si hay una versión mayor se muestra un aviso discreto con las
  notas y los botones **Actualizar** / **Más tarde**. La actualización descarga
  el instalador, verifica la firma de Tauri y reinicia la aplicación.
- La comprobación se puede desactivar en **Ajustes**, que también incluye
  **Buscar actualizaciones** para consultarla manualmente. Sin conexión o con
  el endpoint caído no se muestran errores.
- La versión portátil no se sobrescribe: si hay una versión nueva solo muestra
  el aviso y enlaza a la Release para sustituir la carpeta cuando esté cerrada.
- Nuevos plugins `tauri-plugin-updater` y `tauri-plugin-process`, sus permisos
  en capabilities y `bundle.createUpdaterArtifacts` en la configuración.
- La Release genera y publica el `.sig` del instalador y `latest.json` junto al
  paquete portátil. El flujo falla con un mensaje claro si falta
  `TAURI_SIGNING_PRIVATE_KEY` o si `plugins.updater.pubkey` sigue con el
  marcador.

## 0.5.0

- Marcas de agua en nombres de archivo: la detección y la limpieza cubren
  sufijos de descarga como `_spotdown.org`, `(1)`, `y2mate`, `ytmp3` y dominios
  habituales. La limpieza se aplica antes de calcular el destino y conserva
  títulos, artistas, álbumes, géneros, años y números de pista.
- Conversión sin `ffprobe`: el bitrate y la duración se leen con `lofty`, se
  completan con la salida informativa de `ffmpeg -i` y, si faltan, se estiman
  por tamaño y duración. Si el original no se puede medir, se convierte con la
  calidad elegida y se muestra un aviso claro, sin mencionar herramientas
  internas ni pedir `--source-kbps`.
- Opciones de Convertir en la interfaz: normalización R128 con objetivo LUFS
  (solo Opus), limpieza de marcas de agua en nombre y etiquetas, conservación
  de carátulas, plantilla de nombre y selector exclusivo entre subcarpeta
  `/opus` junto al origen u otra carpeta. La ruta final se previsualiza antes
  de convertir.
- Resumen de conversión más útil: antes/después, ahorro en bytes y porcentaje,
  motivos agrupados por causa, lista expandible de archivos afectados y botón
  para abrir la carpeta de salida.
- Cancelación real y cooperativa en escaneo, análisis, hashes, metadatos,
  carátulas, marcas de agua, copias y conversión. El token se comprueba dentro
  de los bucles largos y la conversión termina el proceso de FFmpeg.
- Rendimiento: se elimina una invocación de `ffprobe` por archivo en la
  conversión; la medición usa `lofty` y una única consulta de respaldo a
  FFmpeg. Se mantienen la conversión en paralelo y la omisión de Opus que no
  mejoran su bitrate.
- Pruebas nuevas para conversión sin `ffprobe` en el `PATH` y para cancelación
  inmediata o a mitad de archivo. Los avisos de licencia (`LICENSE`,
  `FFMPEG-LICENSE.txt` y `THIRD-PARTY-NOTICES.md`) acompañan al repositorio, al
  paquete portátil y al instalador.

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
