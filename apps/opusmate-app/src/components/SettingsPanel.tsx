import { invoke, isTauri } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { RefreshCw, RotateCcw, Save, Settings2 } from "lucide-react";
import { useEffect, useState } from "react";
import { useI18n } from "../i18n";

export interface AppSettings {
  bitrate_kbps: number;
  format: string;
  output_directory: string | null;
  filename_template: string;
  target_lufs: number;
  normalize: boolean;
  clean_tags: boolean;
  copy_covers: boolean;
  theme: string;
  ffmpeg_path: string | null;
  rules_path: string | null;
  language: string;
  check_updates: boolean;
}

interface SettingsPanelProps {
  onNotice: (kind: "success" | "error" | "info", text: string) => void;
  onSettingsSaved: (settings: AppSettings) => void;
  onCheckUpdates: () => Promise<void>;
}

const defaults: AppSettings = {
  bitrate_kbps: 128,
  format: "opus",
  output_directory: null,
  filename_template: "{artist} - {title}",
  target_lufs: -18,
  normalize: true,
  clean_tags: true,
  copy_covers: true,
  theme: "dark",
  ffmpeg_path: null,
  rules_path: null,
  language: "auto",
  check_updates: true,
};

export function SettingsPanel({ onNotice, onSettingsSaved, onCheckUpdates }: SettingsPanelProps) {
  const { t, translateMessage, setPreference } = useI18n();
  const [settings, setSettings] = useState(defaults);
  const [busy, setBusy] = useState(false);
  const [checkingUpdates, setCheckingUpdates] = useState(false);

  useEffect(() => {
    if (!isTauri()) return;
    void invoke<AppSettings>("load_app_settings")
      .then((loaded) => {
        setSettings(loaded);
        setPreference(loaded.language);
      })
      .catch((error: unknown) => onNotice("error", t("notice.settingsLoadError", { detail: translateMessage(error) })));
    // Solo al montar: recargar al cambiar de idioma devolvería el idioma guardado.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  function update<K extends keyof AppSettings>(key: K, value: AppSettings[K]) {
    setSettings((current) => ({ ...current, [key]: value }));
  }

  async function changeLanguage(language: string) {
    const next = { ...settings, language };
    setSettings(next);
    setPreference(language);
    if (!isTauri()) return;
    // El idioma se guarda al momento: debe conservarse aunque no se pulse Guardar.
    try {
      await invoke("save_app_settings", { config: next });
      onSettingsSaved(next);
    } catch (error) {
      onNotice("error", t("notice.settingsSaveError", { detail: translateMessage(error) }));
    }
  }

  async function choosePath(key: "output_directory" | "ffmpeg_path" | "rules_path", directory: boolean, extensions?: string[]) {
    if (!isTauri()) {
      onNotice("info", t("settings.desktopNotice"));
      return;
    }
    try {
      const selected = await open({
        multiple: false,
        directory,
        filters: extensions?.length ? [{ name: t("settings.compatibleFiles"), extensions }] : undefined,
      });
      if (typeof selected === "string") update(key, selected);
    } catch (error) {
      onNotice("error", t("notice.pickPathError", { detail: translateMessage(error) }));
    }
  }

  async function saveSettings() {
    if (!isTauri()) {
      onNotice("info", t("settings.desktopSave"));
      return;
    }
    setBusy(true);
    try {
      await invoke("save_app_settings", { config: settings });
      document.documentElement.dataset.theme = settings.theme;
      setPreference(settings.language);
      onSettingsSaved(settings);
      onNotice("success", t("notice.settingsSaved"));
    } catch (error) {
      onNotice("error", t("notice.settingsSaveError", { detail: translateMessage(error) }));
    } finally {
      setBusy(false);
    }
  }

  async function checkUpdates() {
    setCheckingUpdates(true);
    try {
      await onCheckUpdates();
    } finally {
      setCheckingUpdates(false);
    }
  }

  async function resetSettings() {
    setSettings(defaults);
    setPreference(defaults.language);
    if (!isTauri()) {
      onNotice("info", t("settings.desktopReset"));
      return;
    }
    setBusy(true);
    try {
      await invoke("save_app_settings", { config: defaults });
      document.documentElement.dataset.theme = defaults.theme;
      onSettingsSaved(defaults);
      onNotice("success", t("notice.settingsReset"));
    } catch (error) {
      onNotice("error", t("notice.settingsResetError", { detail: translateMessage(error) }));
    } finally {
      setBusy(false);
    }
  }

  return (
    <section className="settings-card">
      <div className="workbench-heading">
        <div>
          <div className="eyebrow">{t("settings.eyebrow")}</div>
          <h2>{t("settings.title")}</h2>
          <p>{t("settings.subtitle")}</p>
        </div>
        <Settings2 size={21} />
      </div>
      <div className="settings-grid">
        <label>
          {t("settings.format")}
          <select value={settings.format} onChange={(event) => update("format", event.target.value)}>
            <option value="opus">Opus</option>
            <option value="mp3">MP3</option>
            <option value="aac">AAC</option>
            <option value="flac">FLAC</option>
          </select>
        </label>
        <label>
          {t("settings.bitrate")}
          <select value={settings.bitrate_kbps} onChange={(event) => update("bitrate_kbps", Number(event.target.value))}>
            {[64, 96, 128, 160, 192, 256].map((rate) => <option key={rate} value={rate}>{rate} kbps</option>)}
          </select>
        </label>
        <label>
          {t("settings.lufs")}
          <input type="number" min={-30} max={-5} step={1} value={settings.target_lufs} onChange={(event) => update("target_lufs", Number(event.target.value))} />
        </label>
        <label>
          {t("settings.template")}
          <input value={settings.filename_template} onChange={(event) => update("filename_template", event.target.value)} />
        </label>
        <SettingsPath label={t("settings.outputFolder")} value={settings.output_directory ?? ""} onChange={(value) => update("output_directory", value || null)} onChoose={() => void choosePath("output_directory", true)} />
        <SettingsPath label={t("settings.ffmpeg")} value={settings.ffmpeg_path ?? ""} onChange={(value) => update("ffmpeg_path", value || null)} onChoose={() => void choosePath("ffmpeg_path", false, ["exe"])} />
        <SettingsPath label={t("settings.rules")} value={settings.rules_path ?? ""} onChange={(value) => update("rules_path", value || null)} onChoose={() => void choosePath("rules_path", false, ["toml"])} />
        <label>
          {t("settings.theme")}
          <select value={settings.theme} onChange={(event) => update("theme", event.target.value)}>
            <option value="dark">{t("settings.theme.dark")}</option>
            <option value="light">{t("settings.theme.light")}</option>
            <option value="system">{t("settings.theme.system")}</option>
          </select>
        </label>
        <label>
          {t("settings.language")}
          <select
            value={settings.language}
            onChange={(event) => {
              void changeLanguage(event.target.value);
            }}
          >
            <option value="auto">{t("settings.language.auto")}</option>
            <option value="es">{t("settings.language.es")}</option>
            <option value="en">{t("settings.language.en")}</option>
          </select>
        </label>
      </div>
      <div className="settings-toggles">
        <CheckSetting label={t("settings.normalize")} checked={settings.normalize} onChange={(value) => update("normalize", value)} />
        <CheckSetting label={t("settings.cleanTags")} checked={settings.clean_tags} onChange={(value) => update("clean_tags", value)} />
        <CheckSetting label={t("settings.copyCovers")} checked={settings.copy_covers} onChange={(value) => update("copy_covers", value)} />
        <CheckSetting label={t("settings.checkUpdates")} checked={settings.check_updates} onChange={(value) => update("check_updates", value)} />
      </div>
      <div className="settings-update-row">
        <button className="button-secondary" onClick={() => void checkUpdates()} disabled={checkingUpdates} aria-busy={checkingUpdates}>
          <RefreshCw size={15} className={checkingUpdates ? "spin" : undefined} />
          {checkingUpdates ? t("settings.checkingUpdates") : t("settings.checkUpdatesButton")}
        </button>
        <span>{t("settings.updateNote")}</span>
      </div>
      <div className="settings-actions">
        <button className="button-secondary" onClick={() => void resetSettings()} disabled={busy}>
          <RotateCcw size={15} /> {t("settings.reset")}
        </button>
        <button className="button-primary" onClick={() => void saveSettings()} disabled={busy}>
          <Save size={15} /> {busy ? t("settings.saving") : t("settings.save")}
        </button>
      </div>
    </section>
  );
}

function SettingsPath({ label, value, onChange, onChoose }: { label: string; value: string; onChange: (value: string) => void; onChoose: () => void }) {
  const { t } = useI18n();
  return (
    <label>
      {label}
      <div className="settings-path">
        <input value={value} onChange={(event) => onChange(event.target.value)} />
        <button className="icon-button" type="button" aria-label={t("settings.choosePath", { label })} onClick={onChoose}>
          <Settings2 size={15} />
        </button>
      </div>
    </label>
  );
}

function CheckSetting({ label, checked, onChange }: { label: string; checked: boolean; onChange: (value: boolean) => void }) {
  return <label><input type="checkbox" checked={checked} onChange={(event) => onChange(event.target.checked)} />{label}</label>;
}
