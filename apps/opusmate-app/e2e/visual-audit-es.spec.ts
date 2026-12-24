import { mkdirSync } from "node:fs";
import { join } from "node:path";
import { expect, test } from "@playwright/test";
import { installVisualAuditFixtures } from "./visual-audit-fixtures";

const auditDir = "../../docs/design/visual-audit";
mkdirSync(auditDir, { recursive: true });

test.use({ locale: "es-ES", viewport: { width: 1600, height: 900 } });

test("Spanish desktop screens are captured in both themes", async ({ page }) => {
  test.setTimeout(60_000);
  await page.addInitScript(() => localStorage.setItem("opusmate.seenOnboarding", "true"));
  await page.goto("/");

  for (const section of ["convert", "normalize", "compare", "library", "settings"]) {
    if (section === "settings") await page.locator(".sidebar-bottom .nav-item").click();
    else await page.locator(`.nav-item[data-section="${section}"]`).click();
    await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
    await page.waitForTimeout(300);
    const overflow = await page.evaluate(() => document.documentElement.scrollWidth > document.documentElement.clientWidth);
    expect(overflow, `horizontal overflow on ${section} (es-ES)`).toBe(false);
    await page.screenshot({ path: join(auditDir, `1600x900-${section}-dark-es.png`) });
    await page.getByRole("button", { name: "Claro", exact: true }).click();
    await page.waitForTimeout(300);
    await page.screenshot({ path: join(auditDir, `1600x900-${section}-light-es.png`) });
    await page.getByRole("button", { name: "Oscuro", exact: true }).click();
  }
});

test("Spanish desktop screens with realistic content are captured at every target size", async ({ page }) => {
  test.setTimeout(120_000);
  await installVisualAuditFixtures(page, "es");
  await page.setViewportSize({ width: 960, height: 640 });
  await page.goto("/");
  await expect(page.getByRole("heading", { level: 1, name: "Convertir" })).toBeVisible();
  for (const viewport of [
    { width: 960, height: 640 },
    { width: 1280, height: 800 },
    { width: 1600, height: 900 },
    { width: 1920, height: 1080 },
  ]) {
    await page.setViewportSize(viewport);
    const dimensions = `${viewport.width}x${viewport.height}`;
    for (const section of ["convert", "normalize", "compare", "library", "settings"]) {
      if (section === "settings") await page.locator(".sidebar-bottom .nav-item").click();
      else await page.locator(`.nav-item[data-section="${section}"]`).click();
      await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
      await page.waitForTimeout(160);
      const overflow = await page.evaluate(() => document.documentElement.scrollWidth > document.documentElement.clientWidth);
      expect(overflow, `desbordamiento horizontal en ${section} a ${dimensions}`).toBe(false);
      await page.screenshot({ path: join(auditDir, `${dimensions}-${section}-loaded-dark-es.png`) });
      await page.getByRole("button", { name: "Claro", exact: true }).click();
      await page.waitForTimeout(120);
      await page.screenshot({ path: join(auditDir, `${dimensions}-${section}-loaded-light-es.png`) });
      await page.getByRole("button", { name: "Oscuro", exact: true }).click();
    }
  }
});

test("Spanish tool screens remain readable at narrow and wide desktop sizes", async ({ page }) => {
  test.setTimeout(300_000);
  await installVisualAuditFixtures(page, "es");
  await page.setViewportSize({ width: 960, height: 640 });
  await page.goto("/");
  for (const viewport of [{ width: 960, height: 640 }, { width: 1600, height: 900 }]) {
    await page.setViewportSize(viewport);
    const dimensions = `${viewport.width}x${viewport.height}`;
    const groups = page.getByRole("navigation").locator(".sidebar-tool-group");
    for (let groupIndex = 0; groupIndex < await groups.count(); groupIndex += 1) {
      const group = groups.nth(groupIndex);
      if (await group.getAttribute("open") === null) await group.locator("summary").click();
      const items = group.locator(".nav-tool-item");
      for (let itemIndex = 0; itemIndex < await items.count(); itemIndex += 1) {
        const item = items.nth(itemIndex);
        const name = (await item.innerText()).trim().toLocaleLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "");
        await item.click();
        await expect(page.locator(".workbench-active-operation strong")).toBeVisible();
        await page.waitForTimeout(120);
        await page.screenshot({ path: join(auditDir, `${dimensions}-operation-${name}-options-dark-es.png`) });
        await page.getByRole("button", { name: "Claro", exact: true }).click();
        await page.waitForTimeout(100);
        await page.screenshot({ path: join(auditDir, `${dimensions}-operation-${name}-options-light-es.png`) });
        await page.getByRole("button", { name: "Oscuro", exact: true }).click();
      }
    }
  }
});
