export type ResolvedTheme = "dark" | "light";
export type SurfaceTone = "obsidian" | "graphite" | "ocean" | "forest" | "sand";
export type SidebarLayout = "expanded" | "compact";
export type Density = "comfortable" | "compact";
export type ContentWidth = "wide" | "focused";
export type RadiusStyle = "soft" | "crisp";

export interface Appearance {
  accent: string;
  surface: SurfaceTone;
  sidebar: SidebarLayout;
  density: Density;
  width: ContentWidth;
  radius: RadiusStyle;
  ambient: boolean;
}

export const accentPresets = [
  { id: "lime", color: "#c7f36b" },
  { id: "aqua", color: "#5eead4" },
  { id: "sky", color: "#60a5fa" },
  { id: "violet", color: "#a78bfa" },
  { id: "rose", color: "#fb7185" },
  { id: "amber", color: "#fbbf24" },
  { id: "coral", color: "#fb923c" },
  { id: "ice", color: "#cbd5e1" },
] as const;

export const surfacePresets = [
  { id: "obsidian", color: "#0b0d12" },
  { id: "graphite", color: "#171a21" },
  { id: "ocean", color: "#0c1a26" },
  { id: "forest", color: "#0e1c16" },
  { id: "sand", color: "#1f1a13" },
] as const;

export const defaultAppearance: Appearance = {
  accent: "#c7f36b",
  surface: "obsidian",
  sidebar: "expanded",
  density: "comfortable",
  width: "wide",
  radius: "soft",
  ambient: true,
};

const appearanceStorageKey = "opusmate.appearance";
const themeStorageKey = "opusmate.theme";
const accentPattern = /^#[0-9a-f]{6}$/i;

function isSurface(value: unknown): value is SurfaceTone {
  return surfacePresets.some((preset) => preset.id === value);
}

function normalizeAccent(value: unknown): string | null {
  return typeof value === "string" && accentPattern.test(value) ? value.toLowerCase() : null;
}

function hexToRgb(hex: string): [number, number, number] {
  return [
    Number.parseInt(hex.slice(1, 3), 16),
    Number.parseInt(hex.slice(3, 5), 16),
    Number.parseInt(hex.slice(5, 7), 16),
  ];
}

function relativeLuminance([red, green, blue]: [number, number, number]) {
  const channel = (value: number) => {
    const normalized = value / 255;
    return normalized <= 0.03928 ? normalized / 12.92 : ((normalized + 0.055) / 1.055) ** 2.4;
  };
  return 0.2126 * channel(red) + 0.7152 * channel(green) + 0.0722 * channel(blue);
}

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
  const stored = preference === "light" || preference === "system" ? preference : "dark";
  document.documentElement.dataset.theme = resolved;
  document.documentElement.dataset.themePreference = stored;
  if (typeof localStorage !== "undefined") {
    localStorage.setItem(themeStorageKey, stored);
  }
  syncThemeColor();
}

/** Pinta el tema recordado antes de que React monte para evitar destellos. */
export function applyCachedTheme() {
  const stored = typeof localStorage === "undefined" ? null : localStorage.getItem(themeStorageKey);
  applyTheme(stored ?? "dark");
}

export function systemThemeMedia(): MediaQueryList | null {
  if (typeof window === "undefined" || typeof window.matchMedia !== "function") return null;
  return window.matchMedia("(prefers-color-scheme: dark)");
}

export function loadAppearance(): Appearance {
  if (typeof localStorage === "undefined") return { ...defaultAppearance };
  try {
    const parsed = JSON.parse(localStorage.getItem(appearanceStorageKey) ?? "{}") as Partial<Appearance>;
    return {
      accent: normalizeAccent(parsed.accent) ?? defaultAppearance.accent,
      surface: isSurface(parsed.surface) ? parsed.surface : defaultAppearance.surface,
      sidebar: parsed.sidebar === "compact" ? "compact" : "expanded",
      density: parsed.density === "compact" ? "compact" : "comfortable",
      width: parsed.width === "focused" ? "focused" : "wide",
      radius: parsed.radius === "crisp" ? "crisp" : "soft",
      ambient: typeof parsed.ambient === "boolean" ? parsed.ambient : defaultAppearance.ambient,
    };
  } catch {
    return { ...defaultAppearance };
  }
}

export function saveAppearance(appearance: Appearance) {
  if (typeof localStorage === "undefined") return;
  localStorage.setItem(appearanceStorageKey, JSON.stringify(appearance));
}

/** Aplica color, ambiente y distribución sin recargar la interfaz. */
export function applyAppearance(appearance: Appearance) {
  const root = document.documentElement;
  const accent = normalizeAccent(appearance.accent) ?? defaultAppearance.accent;
  const rgb = hexToRgb(accent);
  root.style.setProperty("--accent", accent);
  root.style.setProperty("--accent-rgb", rgb.join(" "));
  root.style.setProperty("--accent-ink", relativeLuminance(rgb) > 0.55 ? "#0b0d10" : "#ffffff");
  root.dataset.surface = appearance.surface;
  root.dataset.sidebar = appearance.sidebar;
  root.dataset.density = appearance.density;
  root.dataset.width = appearance.width;
  root.dataset.radius = appearance.radius;
  root.dataset.ambient = appearance.ambient ? "on" : "off";
  syncThemeColor();
}

function syncThemeColor() {
  const meta = document.querySelector('meta[name="theme-color"]');
  if (!meta) return;
  const background = getComputedStyle(document.documentElement).getPropertyValue("--bg").trim();
  if (background) meta.setAttribute("content", background);
}
