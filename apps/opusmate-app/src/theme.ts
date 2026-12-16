export type ResolvedTheme = "dark" | "light";

/** Resuelve la preferencia guardada (`dark`, `light` o `system`). */
export function resolveTheme(preference: string | null | undefined): ResolvedTheme {
  if (preference === "light") return "light";
  if (preference === "system") {
    if (typeof window !== "undefined" && typeof window.matchMedia === "function") {
      return window.matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light";
    }
    return "dark";
  }
  return "dark";
}

/** Aplica el tema resuelto al documento; `system` se resuelve en cada momento. */
export function applyTheme(preference: string | null | undefined) {
  const resolved = resolveTheme(preference);
  document.documentElement.dataset.theme = resolved;
  document.documentElement.dataset.themePreference =
    preference === "light" || preference === "system" ? preference : "dark";
}

export function systemThemeMedia(): MediaQueryList | null {
  if (typeof window === "undefined" || typeof window.matchMedia !== "function") return null;
  return window.matchMedia("(prefers-color-scheme: dark)");
}
