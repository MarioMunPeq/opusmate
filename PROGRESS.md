# Progreso de la reescritura

Actualizado: 2026-12-09

## Decisiones iniciales

- `legacy-python/` no existe en el repositorio. La especificación de referencia
  es el proyecto Python que ya vive en `src/opusmate/`, `tests/`, `README.md` y
  `rules.example.toml`; se conserva en su ubicación actual para no mover ni
  alterar el árbol de trabajo preexistente.
- El árbol ya tenía cambios Python sin commit. Se preservan; no se hace `git
  add` ni se crean commits.
- El destino será un workspace Cargo con `opusmate-core`, `opusmate-cli` y,
  después, la aplicación Tauri. La app y el CLI dependen del core, nunca al
  revés.
- La máquina no tiene `rustc`, `cargo` ni `rustup` en el `PATH`. La validación
  Rust queda bloqueada hasta disponer de la toolchain. Node.js y npm sí están
  disponibles.

## Etapas

| Etapa | Estado | Resultado / pendiente |
|---|---|---|
| 0. Auditoría | Hecha | Revisados README, manifiesto, módulos/tests Python y comandos CLI. Hay 32 módulos Python, 31 archivos de tests y 32 subcomandos documentados en código. |
| 1. Núcleo + CLI Rust | En curso | Workspace y núcleo inicial; pendiente portar el resto de operaciones, ampliar pruebas y benchmarks comparativos. |
| 2. Comandos Tauri | Pendiente | Capa delgada, eventos de progreso, cancelación real y errores localizados. |
| 3. Interfaz React | Pendiente | Vite + React + TypeScript + Tailwind + Framer Motion; accesibilidad, biblioteca virtualizada y paridad completa con el core. |
| 4. Cierre | Pendiente | Instalador, licencias, CI/release, documentación, benchmarks y verificación final. |

## Validación por etapa

Al cerrar cada etapa se ejecutarán `cargo test`, `cargo clippy`,
`cargo fmt --check`, comprobación TypeScript y lint del frontend. Si una
herramienta no está instalada, se registrará el bloqueo y la alternativa
probada.
