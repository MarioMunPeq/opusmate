import { Check, Palette, RotateCcw } from "lucide-react";
import type { CSSProperties } from "react";
import { useI18n } from "../i18n";
import {
  accentPresets,
  surfacePresets,
  type Appearance,
  type ContentWidth,
  type Density,
  type RadiusStyle,
  type SidebarLayout,
} from "../theme";

interface AppearanceStudioProps {
  appearance: Appearance;
  theme: string;
  onChange: (patch: Partial<Appearance>) => void;
  onThemeChange: (theme: string) => void;
  onReset: () => void;
}

const themeOptions = [
  { id: "dark", labelKey: "settings.theme.dark" },
  { id: "light", labelKey: "settings.theme.light" },
  { id: "system", labelKey: "settings.theme.system" },
] as const;

export function AppearanceStudio({ appearance, theme, onChange, onThemeChange, onReset }: AppearanceStudioProps) {
  const { t } = useI18n();

  return (
    <section className="appearance-studio" aria-labelledby="appearance-title">
      <div className="appearance-header">
        <div className="appearance-icon"><Palette size={20} /></div>
        <div className="appearance-copy">
          <div className="eyebrow">{t("settings.appearance.eyebrow")}</div>
          <h3 id="appearance-title">{t("settings.appearance.title")}</h3>
          <p>{t("settings.appearance.subtitle")}</p>
        </div>
        <button className="appearance-reset" type="button" onClick={onReset} title={t("settings.appearance.resetHint")}>
          <RotateCcw size={14} />
          {t("settings.appearance.reset")}
        </button>
      </div>

      <div className="appearance-layout">
        <div className="appearance-main">
          <div className="appearance-field">
            <span className="appearance-label">{t("settings.appearance.theme")}</span>
            <div className="theme-picker" role="group" aria-label={t("settings.appearance.theme")}>
              {themeOptions.map((option) => (
                <button
                  key={option.id}
                  type="button"
                  className={`theme-option ${theme === option.id ? "active" : ""}`}
                  aria-pressed={theme === option.id}
                  onClick={() => onThemeChange(option.id)}
                >
                  <span className={`theme-thumb theme-thumb-${option.id}`} aria-hidden="true">
                    <i /><i /><i />
                  </span>
                  <span className="theme-option-label">
                    {t(option.labelKey)}
                    {theme === option.id ? <Check size={13} /> : null}
                  </span>
                </button>
              ))}
            </div>
          </div>

          <div className="appearance-field">
            <span className="appearance-label">{t("settings.appearance.accent")}</span>
            <div className="accent-picker">
              {accentPresets.map((preset) => (
                <button
                  key={preset.id}
                  type="button"
                  className={`accent-dot ${appearance.accent.toLowerCase() === preset.color ? "active" : ""}`}
                  style={{ "--dot": preset.color } as CSSProperties}
                  title={t(`settings.appearance.accent.${preset.id}`)}
                  aria-label={t(`settings.appearance.accent.${preset.id}`)}
                  aria-pressed={appearance.accent.toLowerCase() === preset.color}
                  onClick={() => onChange({ accent: preset.color })}
                >
                  {appearance.accent.toLowerCase() === preset.color ? <Check size={14} /> : null}
                </button>
              ))}
              <label className="accent-custom">
                <input
                  type="color"
                  value={appearance.accent}
                  aria-label={t("settings.appearance.accent.custom")}
                  onChange={(event) => onChange({ accent: event.target.value })}
                />
                <span>{t("settings.appearance.accent.custom")}</span>
                <code>{appearance.accent.toUpperCase()}</code>
              </label>
            </div>
          </div>

          <div className="appearance-field">
            <span className="appearance-label">{t("settings.appearance.surface")}</span>
            <div className="surface-picker" role="group" aria-label={t("settings.appearance.surface")}>
              {surfacePresets.map((preset) => (
                <button
                  key={preset.id}
                  type="button"
                  className={`surface-option ${appearance.surface === preset.id ? "active" : ""}`}
                  aria-pressed={appearance.surface === preset.id}
                  onClick={() => onChange({ surface: preset.id })}
                >
                  <span className="surface-swatch" data-tone={preset.id} aria-hidden="true" />
                  <span>{t(`settings.appearance.surface.${preset.id}`)}</span>
                </button>
              ))}
            </div>
          </div>

          <div className="appearance-grid">
            <Segmented<SidebarLayout>
              label={t("settings.appearance.layout")}
              value={appearance.sidebar}
              onChange={(sidebar) => onChange({ sidebar })}
              options={[
                { value: "expanded", label: t("settings.appearance.layout.expanded") },
                { value: "compact", label: t("settings.appearance.layout.compact") },
              ]}
            />
            <Segmented<Density>
              label={t("settings.appearance.density")}
              value={appearance.density}
              onChange={(density) => onChange({ density })}
              options={[
                { value: "comfortable", label: t("settings.appearance.density.comfortable") },
                { value: "compact", label: t("settings.appearance.density.compact") },
              ]}
            />
            <Segmented<ContentWidth>
              label={t("settings.appearance.width")}
              value={appearance.width}
              onChange={(width) => onChange({ width })}
              options={[
                { value: "wide", label: t("settings.appearance.width.wide") },
                { value: "focused", label: t("settings.appearance.width.focused") },
              ]}
            />
            <Segmented<RadiusStyle>
              label={t("settings.appearance.radius")}
              value={appearance.radius}
              onChange={(radius) => onChange({ radius })}
              options={[
                { value: "soft", label: t("settings.appearance.radius.soft") },
                { value: "crisp", label: t("settings.appearance.radius.crisp") },
              ]}
            />
            <label className="appearance-switch">
              <span>
                <strong>{t("settings.appearance.ambient")}</strong>
                <small>{t("settings.appearance.ambientHint")}</small>
              </span>
              <input
                type="checkbox"
                checked={appearance.ambient}
                onChange={(event) => onChange({ ambient: event.target.checked })}
              />
              <span className="appearance-switch-track" aria-hidden="true" />
            </label>
          </div>
        </div>

        <aside
          className={`appearance-preview ${appearance.sidebar === "compact" ? "is-compact" : ""} ${appearance.density === "compact" ? "is-dense" : ""}`}
          aria-label={t("settings.appearance.preview")}
        >
          <div className="preview-chrome">
            <i /><i /><i />
            <span>{t("settings.appearance.preview")}</span>
          </div>
          <div className="preview-body">
            <div className="preview-side">
              <span className="preview-logo" />
              <span className="preview-nav active" />
              <span className="preview-nav" />
              <span className="preview-nav" />
              <span className="preview-nav short" />
            </div>
            <div className="preview-content">
              <span className="preview-kicker" />
              <span className="preview-title" />
              <span className="preview-subtitle" />
              <div className="preview-cards"><span /><span /><span /></div>
              <span className="preview-row" />
              <span className="preview-row short" />
              <span className="preview-button" />
            </div>
          </div>
        </aside>
      </div>
    </section>
  );
}

function Segmented<T extends string>({ label, value, options, onChange }: {
  label: string;
  value: T;
  options: Array<{ value: T; label: string }>;
  onChange: (value: T) => void;
}) {
  return (
    <div className="appearance-field">
      <span className="appearance-label">{label}</span>
      <div className="segmented" role="group" aria-label={label}>
        {options.map((option) => (
          <button
            key={option.value}
            type="button"
            className={value === option.value ? "active" : ""}
            aria-pressed={value === option.value}
            onClick={() => onChange(option.value)}
          >
            {option.label}
          </button>
        ))}
      </div>
    </div>
  );
}
