# Contribuir

## Requisitos

- Rust estable (1.85 o posterior).
- Node.js 22 y npm.
- FFmpeg en el `PATH` para conversiones y análisis que lo necesiten.

## Preparar el entorno

```powershell
cd apps\opusmate-app
npm ci
```

## Comprobaciones

Desde la raíz del repositorio:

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

Las pruebas Rust deben usar fixtures pequeñas o mocks y no depender de FFmpeg
instalado. Mantén la lógica de negocio en `opusmate-core`, sin dependencias de
Tauri; CLI y escritorio son capas consumidoras. Los textos visibles para el
usuario deben estar en español.
