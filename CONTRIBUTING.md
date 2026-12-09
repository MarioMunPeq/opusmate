# Contribuir a opusmate

1. Instala Python 3.10+ y las dependencias de desarrollo:

   ```powershell
   python -m pip install -e ".[dev]"
   ```

2. Ejecuta las comprobaciones antes de enviar cambios:

   ```powershell
   pytest
   ruff check .
   ruff format --check .
   ```

3. Añade pruebas focalizadas para cambios de comportamiento. Las pruebas no
   deben depender de una instalación real de FFmpeg; simula sus procesos o usa
   fixtures locales.

Mantén la lógica reutilizable en `src/opusmate/core/`, sin importar `cli` ni
`gui`. Escribe la interfaz en español y describe claramente cualquier cambio
que afecte a opciones, formatos o comportamiento existente en el CLI.

Abre un pull request con un resumen, las pruebas ejecutadas y, para cambios de
interfaz, una captura o GIF.
