import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useState,
  type ReactNode,
} from "react";
import en from "./locales/en.json";
import es from "./locales/es.json";

export type Locale = "es" | "en";
export type LanguagePreference = "auto" | Locale;

/** Mensaje estructurado que devuelve el núcleo (clave + parámetros). */
export interface Message {
  key: string;
  params?: Record<string, string>;
  count?: number;
}

export function isMessage(value: unknown): value is Message {
  return (
    typeof value === "object" &&
    value !== null &&
    typeof (value as { key?: unknown }).key === "string" &&
    (value as { key: string }).key.length > 0
  );
}

const dictionaries: Record<Locale, Record<string, string>> = {
  es: es as Record<string, string>,
  en: en as Record<string, string>,
};

const fallbackLocale: Locale = "es";

/** Parámetros que nunca deben reinterpretarse como números. */
const rawParams = new Set([
  "path",
  "detail",
  "tool",
  "format",
  "theme",
  "language",
  "name",
  "performer",
  "album",
  "summary",
  "duration",
  "message",
]);

function detectSystemLocale(): Locale {
  if (typeof navigator === "undefined") return "es";
  const candidates = [navigator.language, ...(navigator.languages ?? [])];
  return candidates.some((language) => language?.toLocaleLowerCase().startsWith("en")) ? "en" : "es";
}

function pluralTemplate(
  dictionary: Record<string, string>,
  key: string,
  count: number,
  locale: Locale,
): string | undefined {
  const category = new Intl.PluralRules(locale).select(count);
  return dictionary[`${key}.${category}`] ?? dictionary[`${key}.other`] ?? dictionary[key];
}

/** Parámetros que representan bytes y deben formatearse como tamaño. */
const byteParams = new Set(["bytes", "size"]);

function formatParam(name: string, value: string, locale: Locale): string {
  if (rawParams.has(name)) return value;
  if (!/^-?\d+(?:[.,]\d+)?$/.test(value)) return value;
  return new Intl.NumberFormat(locale, { maximumFractionDigits: 3 }).format(
    Number(value.replace(",", ".")),
  );
}

export interface I18nValue {
  locale: Locale;
  preference: LanguagePreference;
  setPreference: (preference: string) => void;
  t: (key: string, params?: Record<string, string | number>, count?: number) => string;
  translateMessage: (message: unknown) => string;
  formatNumber: (value: number, options?: Intl.NumberFormatOptions) => string;
  formatBytes: (bytes: number) => string;
  formatDate: (value: Date | number, options?: Intl.DateTimeFormatOptions) => string;
  formatDuration: (seconds: number) => string;
}

const I18nContext = createContext<I18nValue | null>(null);

export function I18nProvider({ children }: { children: ReactNode }) {
  const [systemLocale] = useState<Locale>(detectSystemLocale);
  const [preference, setPreferenceState] = useState<LanguagePreference>("auto");
  const locale = preference === "auto" ? systemLocale : preference;

  const setPreference = useCallback((next: string) => {
    setPreferenceState(next === "es" || next === "en" ? next : "auto");
  }, []);

  const formatNumber = useCallback(
    (value: number, options?: Intl.NumberFormatOptions) =>
      new Intl.NumberFormat(locale, options).format(value),
    [locale],
  );

  const formatDate = useCallback(
    (value: Date | number, options?: Intl.DateTimeFormatOptions) =>
      new Intl.DateTimeFormat(locale, options).format(value),
    [locale],
  );

  const formatBytes = useCallback(
    (bytes: number) => {
      if (!Number.isFinite(bytes)) return "—";
      const units = ["B", "kB", "MB", "GB", "TB"];
      let value = Math.max(0, bytes);
      let unit = 0;
      while (value >= 1000 && unit < units.length - 1) {
        value /= 1000;
        unit += 1;
      }
      const digits = unit === 0 ? 0 : value >= 10 ? 1 : 2;
      return `${new Intl.NumberFormat(locale, { maximumFractionDigits: digits }).format(value)} ${units[unit]}`;
    },
    [locale],
  );

  const formatDuration = useCallback(
    (seconds: number) => {
      if (seconds < 60) {
        return `${formatNumber(Math.max(1, Math.round(seconds)))} s`;
      }
      const minutes = Math.floor(seconds / 60);
      const rest = Math.round(seconds % 60);
      return rest > 0
        ? `${formatNumber(minutes)} min ${formatNumber(rest)} s`
        : `${formatNumber(minutes)} min`;
    },
    [formatNumber],
  );

  const t = useCallback(
    (key: string, params: Record<string, string | number> = {}, count?: number) => {
      const dictionary = dictionaries[locale];
      const template =
        (count !== undefined ? pluralTemplate(dictionary, key, count, locale) : dictionary[key]) ??
        (count !== undefined
          ? pluralTemplate(dictionaries[fallbackLocale], key, count, locale)
          : dictionaries[fallbackLocale][key]);
      if (template === undefined) return key;
      return template.replace(/\{(\w+)\}/g, (placeholder, name: string) => {
        const raw = params[name] ?? (name === "count" && count !== undefined ? count : undefined);
        if (raw === undefined) return placeholder;
        if (byteParams.has(name)) {
          const bytes = Number(raw);
          return Number.isFinite(bytes) ? formatBytes(bytes) : String(raw);
        }
        return formatParam(name, String(raw), locale);
      });
    },
    [formatBytes, locale],
  );

  const translateMessage = useCallback(
    (message: unknown) => {
      if (message === null || message === undefined) return "";
      if (typeof message === "string") return message;
      if (isMessage(message)) {
        return t(message.key, message.params, message.count);
      }
      return String(message);
    },
    [t],
  );

  useEffect(() => {
    document.documentElement.lang = locale;
  }, [locale]);

  const value = useMemo<I18nValue>(
    () => ({
      locale,
      preference,
      setPreference,
      t,
      translateMessage,
      formatNumber,
      formatBytes,
      formatDate,
      formatDuration,
    }),
    [formatBytes, formatDate, formatDuration, formatNumber, locale, preference, setPreference, t, translateMessage],
  );

  return <I18nContext.Provider value={value}>{children}</I18nContext.Provider>;
}

export function useI18n(): I18nValue {
  const context = useContext(I18nContext);
  if (!context) {
    throw new Error("useI18n must be used inside I18nProvider");
  }
  return context;
}
