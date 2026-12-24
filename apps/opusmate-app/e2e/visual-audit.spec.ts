import { mkdirSync } from "node:fs";
import { join } from "node:path";
import { expect, test } from "@playwright/test";

const auditDir = "../../docs/design/visual-audit";
mkdirSync(auditDir, { recursive: true });

const viewports = [
  { width: 960, height: 640 },
  { width: 1280, height: 800 },
  { width: 1600, height: 900 },
  { width: 1920, height: 1080 },
];

test("desktop visual audit captures the main screens and checks horizontal overflow", async ({ page }) => {
  test.setTimeout(180_000);
  await page.addInitScript(() => localStorage.setItem("opusmate.seenOnboarding", "true"));
  for (const viewport of viewports) {
    await page.setViewportSize(viewport);
    await page.goto("/");
    const dimensions = `${viewport.width}x${viewport.height}`;

    for (const section of ["convert", "normalize", "compare", "library", "settings"]) {
      if (section === "settings") await page.locator(".sidebar-bottom .nav-item").click();
      else await page.locator(`.nav-item[data-section="${section}"]`).click();
      await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
      await page.waitForTimeout(300);
      const overflow = await page.evaluate(() => document.documentElement.scrollWidth > document.documentElement.clientWidth);
      expect(overflow, `horizontal overflow on ${section} at ${dimensions}`).toBe(false);
      if (section === "library") {
        const tableOverflow = await page.locator(".library-table-scroll").evaluate((element) => element.scrollWidth > element.clientWidth);
        expect(tableOverflow, `horizontal table overflow at ${dimensions}`).toBe(false);
      }
      await page.screenshot({ path: join(auditDir, `${dimensions}-${section}-dark-en.png`) });
      await page.getByRole("button", { name: "Light", exact: true }).click();
      await page.waitForTimeout(300);
      await page.screenshot({ path: join(auditDir, `${dimensions}-${section}-light-en.png`) });
      await page.getByRole("button", { name: "Dark", exact: true }).click();
    }

    if (viewport.width === 960 || viewport.width === 1600) {
      const nav = page.getByRole("navigation");
      const groups = nav.locator(".sidebar-tool-group");
      for (const groupIndex of [0, 1, 2, 3]) {
        const group = groups.nth(groupIndex);
        if (await group.getAttribute("open") === null) {
          await group.locator("summary").click();
        }
        const items = group.locator(".nav-tool-item");
        for (let itemIndex = 0; itemIndex < await items.count(); itemIndex += 1) {
          await items.nth(itemIndex).click();
          const overflow = await page.evaluate(() => document.documentElement.scrollWidth > document.documentElement.clientWidth);
          expect(overflow, `horizontal overflow in tool group ${groupIndex}, item ${itemIndex}`).toBe(false);
          await page.waitForTimeout(300);
          await page.screenshot({ path: join(auditDir, `${dimensions}-tool-${groupIndex}-${itemIndex}-dark-en.png`) });
        }
      }
      await page.locator(".sidebar-bottom .nav-item").click();
      await page.waitForTimeout(300);
      await page.screenshot({ path: join(auditDir, `${dimensions}-settings-dark-en.png`) });
    }
  }
});
