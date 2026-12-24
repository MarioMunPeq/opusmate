import { expect, test } from "@playwright/test";

test("main sections open and keep their heading visible", async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem("opusmate.seenOnboarding", "true"));
  await page.goto("/");
  await expect(page.getByRole("heading", { level: 1 })).toBeVisible();

  const navigation = page.getByRole("navigation", { name: /main sections|secciones principales/i });
  const libraryButton = navigation.getByRole("button", { name: /biblioteca|library/i, exact: true });
  await libraryButton.click();
  await expect(page.getByRole("heading", { level: 1, name: /biblioteca|library/i })).toBeVisible();

  const settingsButton = page.getByRole("complementary").getByRole("button", { name: /ajustes|settings/i, exact: true });
  await settingsButton.click();
  await expect(page.getByRole("heading", { level: 1, name: /ajustes|settings/i })).toBeVisible();
});

test("theme controls remain keyboard accessible", async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem("opusmate.seenOnboarding", "true"));
  await page.goto("/");
  const lightTheme = page.getByRole("button", { name: /claro|light/i });
  await expect(lightTheme).toBeVisible();
  await lightTheme.focus();
  await expect(lightTheme).toBeFocused();
  await lightTheme.click();
  await expect(page.locator("html")).toHaveAttribute("data-theme", "light");
});

test("command palette returns keyboard focus to its opener", async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem("opusmate.seenOnboarding", "true"));
  await page.goto("/");
  const trigger = page.locator(".command-trigger");
  await trigger.focus();
  await trigger.press("Control+k");
  const input = page.locator(".command-palette input");
  await expect(input).toBeFocused();
  await input.press("Escape");
  await expect(trigger).toBeFocused();
});

test("reduced-motion preference disables the screen entrance animation", async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.addInitScript(() => localStorage.setItem("opusmate.seenOnboarding", "true"));
  await page.goto("/");
  const duration = await page.locator(".stage > .page-heading").evaluate((element) => Number.parseFloat(getComputedStyle(element).animationDuration));
  expect(duration).toBeLessThan(0.001);
});

test("online lyrics and cover search are direct left navigation entries", async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem("opusmate.seenOnboarding", "true"));
  await page.goto("/");
  const lyrics = page.getByRole("button", { name: /buscar letras|find lyrics/i });
  const covers = page.getByRole("button", { name: /buscar carátulas|find covers/i });
  await expect(lyrics).toBeVisible();
  await expect(covers).toBeVisible();

  await lyrics.click();
  await expect(page.getByRole("heading", { level: 1, name: /buscar letras|find lyrics/i })).toBeVisible();
});
