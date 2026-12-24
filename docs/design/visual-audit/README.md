# Auditoría visual

Las capturas PNG de auditoría se eliminaron a petición del usuario. Los escenarios reproducibles siguen en `apps/opusmate-app/e2e/visual-audit.spec.ts`, `visual-audit-es.spec.ts` y `visual-states.spec.ts`; usan fixtures sintéticos y no abren ni modifican audio.

Playwright vuelve a crear las capturas al ejecutar la suite E2E. No se incluyen navegadores descargados ni binarios en Git.
