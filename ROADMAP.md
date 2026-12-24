# Roadmap de OpusMate

Estado de versión: **v0.10.1**. La v1.0 se reserva para corregir errores, verificar los paquetes y publicar una versión estable. OpusMate se mantiene deliberadamente **solo para Windows**.
Este documento recoge las ideas y su prioridad. Se actualiza a medida que se avanza.

**Leyenda:** `[x]` hecho · `[ ]` pendiente · 🔥 prioridad alta · 💡 idea a valorar

---

## Resumen por fases

| Fase | Objetivo | Versión orientativa |
|------|----------|---------------------|
| 1. Difusión y feedback | Que se vea, que lo prueben y recoger fallos | v0.5.x |
| 2. Comodidad | Actualizaciones automáticas, inglés, tema, atajos, notificaciones, menú contextual y estudio visual | v0.6 – v0.8.5 |
| 3. Funciones inteligentes | Vigilancia, perfiles y herramientas de biblioteca | v0.10.0 |
| 4. Calidad y alcance | Automatización, seguridad, empaquetado y documentación de Windows | v0.10.0 – v1.0 |

---

## Hecho hasta ahora

- [x] Núcleo en Rust (`opusmate-core`) con CLI (`opusmate-cli`)
- [x] Aplicación de escritorio con Tauri 2 + React/TypeScript
- [x] Conversión a Opus, MP3, AAC y FLAC sin tocar los originales
- [x] Bitrate inteligente (nunca supera el del origen) y detección de falsos lossless
- [x] Limpieza de marcas de agua en nombres y etiquetas (`_spotdown.org`, etc.)
- [x] Metadatos, carátulas, duplicados, renombrado y organización
- [x] Normalización de volumen R128 y comparador original vs convertido
- [x] Biblioteca SQLite con escaneo incremental
- [x] Progreso global y cancelación real de tareas
- [x] Versión portable sin consola, con ffmpeg incluido y datos en `./data`
- [x] CI en GitHub Actions y Release automática (portable + instalador)
- [x] README con capturas, licencias y avisos de terceros
- [x] Icono propio de la aplicación
- [x] Actualizaciones automáticas desde GitHub Releases en la versión instalada
  (la portable solo avisa y enlaza a la Release)
- [x] Interfaz en español e inglés con cambio de idioma al instante y README en
  inglés completo
- [x] Fase 2 de comodidad: tema claro y de sistema, paleta y atajos, ajustes por
  herramienta, notificación y apagado al terminar, menú contextual de Windows
- [x] Estudio visual 0.8.5 (histórico; sustituido por el rediseño Analog Studio)

---

## Fase 1: Difusión y feedback (v0.5.x)

- [ ] 🔥 Anclar el repo en el perfil de GitHub y añadirlo al CV y al portfolio
- [ ] 🔥 Pedir a 2–3 personas que lo prueben y abrir *issues* con lo que encuentren
- [ ] Publicar en comunidades (r/rust, r/DataHoarder, Show HN) cuando haya algo de feedback
- [ ] Sacar **v0.5.1** con los arreglos que salgan de las primeras pruebas

---

## Fase 2: Comodidad (v0.6 – v0.8)

### [x] 🔥 Actualizaciones automáticas desde GitHub Releases (v0.6.0)

Hecho: `tauri-plugin-updater` y `tauri-plugin-process` están conectados, la app
comprueba `latest.json` en segundo plano al arrancar y ofrece un aviso discreto
con notas, **Actualizar** / **Más tarde**, progreso y reinicio. Ajustes permite
desactivar la comprobación o lanzarla manualmente. La versión portátil solo
avisa y enlaza a la Release. El flujo de Release genera el `.sig` del instalador
y `latest.json`, y falla con un mensaje claro si falta la clave de firma o el
`pubkey` sigue siendo el marcador.

Idea original: al abrir la app, comprueba si hay una versión nueva en GitHub y ofrece instalarla con un clic, sin tener que volver al repo.

**Cómo funciona (Tauri 2):**

1. La app consulta un archivo `latest.json` publicado en la última Release:
   `https://github.com/MarioMunPeq/opusmate/releases/latest/download/latest.json`
2. Ese archivo indica la versión nueva, la URL del instalador y su **firma**.
3. Si la versión es mayor que la instalada, la app avisa, descarga el instalador, **verifica la firma** y lo ejecuta.

**Piezas necesarias:**

- Plugin `tauri-plugin-updater` (y `tauri-plugin-process` para reiniciar la app).
- Un **par de claves de firma de actualizaciones**, que se generan una sola vez:
  ```powershell
  npm run tauri signer generate -- -w $HOME\.tauri\opusmate.key
  ```
  - La **clave pública** va en `tauri.conf.json` (`plugins.updater.pubkey`).
  - La **clave privada** NO se sube nunca al repo: se guarda como *secret* de GitHub (`TAURI_SIGNING_PRIVATE_KEY` y, si lleva contraseña, `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`).
- En `tauri.conf.json`: activar `bundle.createUpdaterArtifacts` y configurar `plugins.updater.endpoints` con la URL del `latest.json`.
- El workflow de Release debe generar y subir el `latest.json` y los archivos `.sig` junto al instalador. La acción oficial `tauri-apps/tauri-action` lo hace automáticamente.
- En la interfaz: comprobar al arrancar (en segundo plano), mostrar un aviso discreto «Hay una versión nueva (0.x.y)» con notas de versión y botones *Actualizar* / *Más tarde*, y una opción en Ajustes para desactivar la comprobación.

**Detalles importantes:**

- La **firma de actualizaciones** (clave de Tauri) es distinta de la **firma de código de Windows** (la que quita el aviso de SmartScreen). La primera es gratis y obligatoria para el updater; la segunda es de pago y opcional.
- Funciona bien con la versión **instalada (NSIS)**. En la versión **portable** no conviene sobrescribir el `.exe` en uso ni los datos: lo razonable es que solo **avise** de que hay versión nueva y enlace a la Release.
- Cada Release nueva debe tener una versión mayor (semver). Si se publica una versión con el mismo número, no se detecta como actualización.
- Probar siempre con dos versiones consecutivas (por ejemplo, instalar la 0.6.0 y publicar la 0.6.1 de prueba) antes de anunciarlo.
- Si algún día se pierde la clave privada, los usuarios existentes ya no podrían actualizar automáticamente (tendrían que reinstalar). Hacer copia de seguridad de la clave.

**Prompt de ejemplo para el agente de código:**

```
Añade actualizaciones automáticas a OpusMate con tauri-plugin-updater desde
GitHub Releases. Genera la clave pública (yo creo la privada y la guardo como
secret TAURI_SIGNING_PRIVATE_KEY), configura tauri.conf.json (pubkey,
createUpdaterArtifacts, endpoint latest.json de la última Release), añade la
comprobación al arrancar en segundo plano con aviso discreto, notas de versión
y botones Actualizar / Más tarde, y la opción de desactivarla en Ajustes.
En la versión portable (portable.flag) solo avisa y enlaza a la Release.
Actualiza release.yml (tauri-action) para generar y subir latest.json y los .sig.
NO hagas commits ni git add.
```

### [x] 🔥 Interfaz en español e inglés (v0.7.0)

Hecho: toda la interfaz usa claves de traducción (`es.json` / `en.json`), con
español por defecto y detección del idioma del sistema en el primer arranque.
**Ajustes → Idioma** permite elegir Automático, Español o English y el cambio se
aplica al instante, sin reiniciar. Los mensajes del núcleo (errores, avisos,
resúmenes de tareas y descripciones de la vista previa) viajan como claves con
parámetros y se traducen en la interfaz; fechas, tamaños, números y plurales usan
`Intl`. La configuración antigua sigue siendo compatible y las pruebas
comprueban que ambos diccionarios tienen exactamente las mismas claves.

### [x] 🔥 Otras mejoras de comodidad (v0.8.0)

Hecho: tema claro completo y opción **Sistema** que sigue al sistema operativo en
vivo (`matchMedia`); la paleta `Ctrl+K` reúne todas las acciones (secciones,
archivos y carpetas, analizar/aplicar de la herramienta activa, deshacer,
cancelar tarea o apagado, tema, idioma y comprobar actualizaciones) y se añaden
`Ctrl+,`, `Ctrl+O` y `Ctrl+1–8`. Cada herramienta recuerda sus opciones entre
sesiones en `localStorage`, tomando Ajustes como base sin pisar los cambios del
usuario. Las conversiones de más de 10 s avisan al sistema al terminar y la
opción **Apagar el equipo al terminar** programa `shutdown /s /t 60` (cancelable
desde la app o la paleta) solo si hubo archivos convertidos. El menú contextual
de Windows («Convertir con OpusMate» en archivos de audio y carpetas) se activa
desde Ajustes, escribe solo en `HKEY_CURRENT_USER` y reutiliza la instancia
abierta mediante `tauri-plugin-single-instance`.

- [x] Tema claro además del oscuro
- [x] Atajos de teclado y paleta de comandos más completa (`Ctrl+K`)
- [x] Recordar los ajustes de cada herramienta entre sesiones
- [x] Notificación del sistema al terminar una conversión larga
- [x] Opción «Apagar el equipo al terminar» para colas muy largas
- [x] Integración con el menú contextual de Windows («Convertir con OpusMate»)

### [x] 🔥 Estudio visual y temas personalizables (v0.8.5; sustituido)

Este apartado describe la release original 0.8.5. Su sistema visual fue
reemplazado por **Analog Studio** en el árbol de trabajo: se eliminó el editor
de apariencia y sus opciones de acento, ambientes, anchura, densidad y bordes.
Se conserva el tema Oscuro, Claro o Sistema. La renovación visual se integra en
la versión 0.9.0, preparada con el tag corto `v0.9`; la release histórica 0.8.5
permanece intacta.

Histórico de la release: **Ajustes → Estudio visual** permitía elegir tema (Oscuro, Claro o
Sistema), color de acento entre ocho presets o con selector libre, ambiente
(Obsidiana, Grafito, Océano, Bosque o Arena), navegación amplia o compacta,
densidad cómoda o compacta, ancho de contenido amplio o enfocado, bordes suaves
o definidos y resplandor ambiental. Todo se aplica al instante y se recuerda en
el equipo mediante `localStorage`; el tema sigue guardándose en la configuración.
La interfaz se rediseñó con superficies glass, gradientes, tipografía de mayor
jerarquía, botones con profundidad, tablas más legibles, paleta de comandos y
avisos flotantes coherentes con el acento elegido.

- [x] Color de acento personalizable con presets y selector libre
- [x] Cinco ambientes de fondo para tema oscuro y claro
- [x] Navegación amplia o compacta y ancho de contenido ajustable
- [x] Densidad de la interfaz y estilo de bordes
- [x] Resplandor ambiental y vista previa en vivo dentro de Ajustes

---

## Fase 3: Funciones inteligentes (v0.8 – v0.10.0)

### Mega versión v0.10.0 (en preparación)

La v0.10.0 concentra las funciones pendientes de mayor valor del roadmap en una
versión grande para Windows. El trabajo se hará en incrementos revisables; cada
función debe conservar el flujo no destructivo, el uso sin conexión cuando no
necesite red y la paridad de la CLI cuando corresponda. Las consultas externas
serán opcionales, con caché, límites de uso y revisión manual antes de cambiar
metadatos.

Alcance propuesto: informes exportables, historial/deshacer global, modo
vigilancia, perfiles de dispositivo, comparador A/B mejorado, búsqueda opcional
de letras, mejoras de búsqueda de carátulas y metadatos, FFmpeg reducido
(prioridad), pruebas E2E, benchmarks y paquetes de Windows
(winget, scoop y Chocolatey). Los trabajos que necesiten nuevas dependencias,
credenciales o cambios de base de datos se documentarán y validarán antes de
integrarse.

La v1.0 no incorporará nuevas funciones: se enfocará en corregir fallos,
revisar las licencias y el contenido de los paquetes, comprobar instalación,
actualización, desinstalación y recuperación de datos, y cerrar la
documentación de Windows.

- [x] **Modo vigilancia**: carpeta recursiva de Windows con eventos nativos, espera a que el archivo se estabilice y convierte los archivos nuevos con los ajustes actuales. Ignora archivos previos y evita recursión con las salidas de OpusMate.
- [x] Perfiles de salida por dispositivo (móvil, coche, USB) con formato, calidad, destino y omisión segura de archivos cuyo destino ya existe
- [x] Comparador A/B con reproducción sincronizada, forma de onda/espectro e igualación de volumen basada en LUFS
- [x] Búsqueda opcional de letras en LRCLIB, caché local, vista previa y copia de seguridad antes de incrustarlas
- [x] Exportar informes JSON/CSV/HTML desde la herramienta de informes; el HTML es autónomo y escapa los valores para evitar ejecutar etiquetas insertadas.
- [x] Mostrar en Biblioteca el ahorro total y la reducción calculada desde el historial de conversiones.
- [x] Exportar un informe completo de biblioteca (JSON/CSV/HTML) con resumen y pistas; el selector permite guardar el archivo desde Biblioteca.
- [x] Historial persistente de las operaciones reversibles, con línea de tiempo y deshacer desde la app
- [x] 🔥 FFmpeg recortado (solo los códecs y filtros necesarios): 5.320.192 bytes frente a 134.102.528 (−96,03 %); se validaron entradas comunes y las cuatro salidas. APE queda compilado pero falta un fixture de prueba local.

---

## Fase 4: Calidad y alcance de Windows (v0.10.0 – v1.0)

- [x] Tests E2E Playwright de navegación/tema; Chromium se instala en CI sin guardar binarios en Git. Ampliar a flujo integrado Tauri al añadir un harness de escritorio.
- [ ] Tests de rendimiento (benchmarks) en CI para detectar regresiones
- [x] Alcance de producto limitado a **Windows 10/11**; Linux y macOS no forman parte del objetivo de v1.0
- [ ] 💡 Firma de código del `.exe` (para evitar el aviso de SmartScreen), solo si hay uso real que lo justifique
- [ ] Paquetes adicionales: `winget`, `scoop` y Chocolatey
- [ ] Revisión de licencias de ffmpeg y de todas las dependencias antes de la 1.0
- [ ] Documentación de usuario (guía de uso con ejemplos) y de contribución
- [ ] Hito **v1.0**: estable, documentada, Windows 10/11, actualizaciones automáticas y paquetes de salida revisados

### Estabilidad de operaciones (tier S)

- [ ] Confirmar en ejecución Tauri el cierre del aviso SQLite `unable to open database file`; la inicialización ahora se serializa y tiene prueba concurrente.
- [x] Pausar y reanudar colas de conversión entre pistas.
- [x] Persistir colas pendientes para reanudar tras cerrar la app y reintentar fallidos.
- [x] Simulación global que bloquea escrituras de herramientas y conversiones.
- [x] Historial con retención configurable y deshacer selectivo por archivo.
- [x] Informe por lote con estados y motivos de cada archivo omitido o fallido.

---

## Cómo contribuir a este roadmap

- Abre un *issue* con la etiqueta `sugerencia` para proponer ideas nuevas.
- Marca con 👍 las que más te interesen: ayudan a priorizar.
- Si vas a trabajar en algo de esta lista, comenta antes en el *issue* para evitar duplicar esfuerzos.
