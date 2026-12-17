export type ThemePreference = "dark" | "light" | "system";
export type ResolvedTheme = "dark" | "light";

const themeStorageKey = "opusmate.theme";
const legacyAppearanceStorageKey = "opusmate.appearance";

export function resolveTheme(preference: string | null | undefined): ResolvedTheme {
  if (preference === "light") return "light";
  if (preference === "system" && typeof window !== "undefined" && typeof window.matchMedia === "function") {
    return window.matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light";
  }
  return "dark";
}

export function applyTheme(preference: string | null | undefined) {
  const stored: ThemePreference = preference === "light" || preference === "system" ? preference : "dark";
  document.documentElement.dataset.theme = resolveTheme(stored);
  document.documentElement.dataset.themePreference = stored;
  if (typeof localStorage !== "undefined") localStorage.setItem(themeStorageKey, stored);
  syncThemeColor();
}

export function applyCachedTheme() {
  const stored = typeof localStorage === "undefined" ? null : localStorage.getItem(themeStorageKey);
  applyTheme(stored ?? "system");
}

/** Silently discard the one-time v0.8.5 visual settings payload. */
export function cleanLegacyAppearance() {
  if (typeof localStorage === "undefined") return;
  try {
    localStorage.removeItem(legacyAppearanceStorageKey);
  } catch {
    // Storage can be unavailable in restricted browser contexts.
  }
}

export function systemThemeMedia(): MediaQueryList | null {
  if (typeof window === "undefined" || typeof window.matchMedia !== "function") return null;
  return window.matchMedia("(prefers-color-scheme: dark)");
}

function syncThemeColor() {
  const meta = document.querySelector('meta[name="theme-color"]');
  if (!meta) return;
  const background = getComputedStyle(document.documentElement).getPropertyValue("--bg").trim();
  if (background) meta.setAttribute("content", background);
}
