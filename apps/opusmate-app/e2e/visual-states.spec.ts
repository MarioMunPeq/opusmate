import { mkdirSync } from "node:fs";
import { join } from "node:path";
import { expect, test } from "@playwright/test";
import { installVisualAuditFixtures } from "./visual-audit-fixtures";

const auditDir = "../../docs/design/visual-audit";
mkdirSync(auditDir, { recursive: true });

const viewports = [
  { width: 960, height: 640 },
  { width: 1280, height: 800 },
  { width: 1600, height: 900 },
  { width: 1920, height: 1080 },
];

function safeName(value: string) {
  return value.trim().toLocaleLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "");
}

test("populated desktop screens and every tool retain their visual hierarchy", async ({ page }) => {
  test.setTimeout(600_000);
  await installVisualAuditFixtures(page);
  page.on("dialog", (dialog) => void dialog.accept());
  await page.setViewportSize(viewports[0]);
  await page.goto("/");
  await expect(page.getByRole("heading", { level: 1, name: "Convert" })).toBeVisible();

  for (const viewport of viewports) {
    await page.setViewportSize(viewport);
    const dimensions = `${viewport.width}x${viewport.height}`;
    for (const section of ["convert", "normalize", "compare", "library", "settings"]) {
      if (section === "settings") await page.locator(".sidebar-bottom .nav-item").click();
      else await page.locator(`.nav-item[data-section="${section}"]`).click();
      await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
      await page.waitForTimeout(280);
      const overflow = await page.evaluate(() => document.documentElement.scrollWidth > document.documentElement.clientWidth);
      expect(overflow, `horizontal window overflow on ${section} at ${dimensions}`).toBe(false);
      if (section === "library") {
        await expect(page.locator(".library-table-scroll tbody tr:not(.virtual-spacer)")).toHaveCount(3);
        const tableOverflow = await page.locator(".library-table-scroll").evaluate((element) => element.scrollWidth > element.clientWidth);
        expect(tableOverflow, `horizontal library overflow at ${dimensions}`).toBe(false);
        const tableBounds = await page.locator(".library-table-scroll").boundingBox();
        const taskbarBounds = await page.locator(".transport-bar").boundingBox();
        expect(tableBounds && taskbarBounds && tableBounds.y + tableBounds.height <= taskbarBounds.y, `task bar covers library rows at ${dimensions}`).toBe(true);
      }
      await page.screenshot({ path: join(auditDir, `${dimensions}-${section}-loaded-dark-en.png`) });
      await page.getByRole("button", { name: "Light", exact: true }).click();
      await page.waitForTimeout(180);
      await page.screenshot({ path: join(auditDir, `${dimensions}-${section}-loaded-light-en.png`) });
      await page.getByRole("button", { name: "Dark", exact: true }).click();
    }
  }

  for (const viewport of viewports) {
    await page.setViewportSize(viewport);
    const dimensions = `${viewport.width}x${viewport.height}`;
    const nav = page.getByRole("navigation");
    const groups = nav.locator(".sidebar-tool-group");
    for (let groupIndex = 0; groupIndex < await groups.count(); groupIndex += 1) {
      const group = groups.nth(groupIndex);
      if (await group.getAttribute("open") === null) await group.locator("summary").click();
      const items = group.locator(".nav-tool-item");
      let lastName = "tool";
      for (let itemIndex = 0; itemIndex < await items.count(); itemIndex += 1) {
        const item = items.nth(itemIndex);
        const name = safeName(await item.innerText());
        lastName = name;
        await item.click();
        await expect(page.locator(".workbench-active-operation strong")).toBeVisible();
        await page.waitForTimeout(180);
        const overflow = await page.evaluate(() => document.documentElement.scrollWidth > document.documentElement.clientWidth);
        expect(overflow, `horizontal window overflow on ${name} at ${dimensions}`).toBe(false);
        await page.screenshot({ path: join(auditDir, `${dimensions}-operation-${name}-options-dark-en.png`) });
        await page.getByRole("button", { name: "Light", exact: true }).click();
        await page.waitForTimeout(120);
        await page.screenshot({ path: join(auditDir, `${dimensions}-operation-${name}-options-light-en.png`) });
        await page.getByRole("button", { name: "Dark", exact: true }).click();

        if (viewport.width === 960 || viewport.width === 1600) {
          const analyze = page.getByRole("button", { name: "Analyze", exact: true });
          await analyze.click();
          await expect(page.locator(".preview-card")).toBeVisible();
          await page.waitForTimeout(160);
          const previewOverflow = await page.locator(".preview-table-scroll").evaluate((element) => element.scrollWidth > element.clientWidth);
          expect(previewOverflow, `horizontal preview overflow on ${name} at ${dimensions}`).toBe(false);
          await page.screenshot({ path: join(auditDir, `${dimensions}-operation-${name}-preview-dark-en.png`) });

          const apply = page.locator(".preview-actions .button-primary");
          if (await apply.count()) {
            await apply.click();
            await expect(page.locator(".apply-complete")).toBeVisible();
            await page.screenshot({ path: join(auditDir, `${dimensions}-operation-${name}-applied-dark-en.png`) });
          }

          await page.evaluate(() => { (window as Window & { __auditScenario?: "normal" | "empty" | "error" }).__auditScenario = "empty"; });
          await analyze.click();
          await expect(page.getByText("No changes found", { exact: true })).toBeVisible();
          await page.screenshot({ path: join(auditDir, `${dimensions}-operation-${name}-no-changes-dark-en.png`) });

        }
      }
      if (viewport.width === 960 || viewport.width === 1600) {
        await page.evaluate(() => { (window as Window & { __auditScenario?: "normal" | "empty" | "error" }).__auditScenario = "error"; });
        await page.getByRole("button", { name: "Analyze", exact: true }).click();
        await expect(page.locator(".toast-error")).toBeVisible();
        await page.screenshot({ path: join(auditDir, `${dimensions}-operation-${lastName}-error-dark-en.png`) });
        await page.locator(".toast-error").waitFor({ state: "detached", timeout: 9_000 });
        await page.evaluate(() => { (window as Window & { __auditScenario?: "normal" | "empty" | "error" }).__auditScenario = "normal"; });
      }
    }
  }
});

test("conversion task bar shows progress, pause, resume, cancel, success and error states", async ({ page }) => {
  test.setTimeout(120_000);
  await installVisualAuditFixtures(page);
  const task = {
    jobId: "visual-audit-job", task: "task.convert", done: 1, total: 2, percent: 50,
    current: "C:\\Audio\\Night Drive\\01 - Echos.wav", step: "task.inspecting",
    elapsedMs: 1800, speedPerSecond: 1.2, etaSeconds: 1, summary: null, undoAvailable: false,
  };
  const emit = async (event: string, payload: Record<string, unknown>) => {
    const listeners = await page.evaluate(({ eventName, eventPayload }) => {
      const browserWindow = window as Window & { __auditEmit?: (name: string, data: unknown) => number };
      return browserWindow.__auditEmit?.(eventName, eventPayload) ?? 0;
    }, { eventName: event, eventPayload: payload });
    expect(listeners, `no fixture listener for ${event}`).toBeGreaterThan(0);
  };

  for (const viewport of [{ width: 960, height: 640 }, { width: 1600, height: 900 }]) {
    await page.setViewportSize(viewport);
    const dimensions = `${viewport.width}x${viewport.height}`;
    await page.goto("/");
    await expect(page.getByRole("heading", { level: 1, name: "Convert" })).toBeVisible();
    await emit("task-progress", { ...task, stage: "running" });
    await expect(page.locator(".transport-bar.is-running")).toBeVisible();
    await page.screenshot({ path: join(auditDir, `${dimensions}-conversion-running-dark-en.png`) });

    await page.getByRole("button", { name: "Pause", exact: true }).click();
    await emit("task-control", { jobId: task.jobId, paused: true });
    await expect(page.locator(".transport-state.is-paused")).toBeVisible();
    await page.screenshot({ path: join(auditDir, `${dimensions}-conversion-paused-dark-en.png`) });

    await page.getByRole("button", { name: "Resume", exact: true }).click();
    await emit("task-control", { jobId: task.jobId, paused: false });
    await expect(page.locator(".transport-state.is-paused")).toHaveCount(0);
    await page.getByRole("button", { name: "Cancel", exact: true }).click();
    await expect(page.getByRole("button", { name: /cancelling/i })).toBeVisible();
    await page.screenshot({ path: join(auditDir, `${dimensions}-conversion-cancelling-dark-en.png`) });
    await emit("task-progress", { ...task, stage: "cancelled", summary: "Conversion cancelled" });
    await expect(page.locator(".toast-info")).toBeVisible();
    await page.screenshot({ path: join(auditDir, `${dimensions}-conversion-cancelled-dark-en.png`) });
    await page.locator(".toast-info").waitFor({ state: "detached", timeout: 9_000 });

    await emit("task-progress", { ...task, stage: "running" });
    await expect(page.locator(".transport-bar.is-running")).toBeVisible();
    await emit("task-progress", { ...task, stage: "finished", done: 2, percent: 100, summary: "Converted 2 files", undoAvailable: true, notice: "success" });
    await expect(page.locator(".transport-bar.is-finished")).toBeVisible();
    await page.screenshot({ path: join(auditDir, `${dimensions}-conversion-finished-dark-en.png`) });

    await emit("task-progress", { ...task, stage: "running" });
    await expect(page.locator(".transport-bar.is-running")).toBeVisible();
    await emit("task-progress", { ...task, stage: "error", summary: "Fixture conversion failure" });
    await expect(page.locator(".transport-bar.has-errors")).toBeVisible();
    await page.screenshot({ path: join(auditDir, `${dimensions}-conversion-error-dark-en.png`) });
  }
});

test("conversion report exposes the failed-file retry action without running audio work", async ({ page }) => {
  test.setTimeout(60_000);
  await installVisualAuditFixtures(page);
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto("/");
  await expect(page.locator(".transport-primary")).toBeEnabled();
  await page.locator(".transport-primary").click();
  const report = page.locator(".conversion-report");
  await expect(report).toBeVisible();
  await expect(report.getByRole("button", { name: "Retry failed" })).toBeVisible();
  await report.scrollIntoViewIfNeeded();
  await page.screenshot({ path: join(auditDir, "1280x800-conversion-report-failed-retry-dark-en.png") });
});
