import { invoke, isTauri } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { RefreshCw, RotateCcw, Save, Settings2 } from "lucide-react";
import { useEffect, useState } from "react";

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
  language: "es",
  check_updates: true,
};

export function SettingsPanel({ onNotice, onSettingsSaved, onCheckUpdates }: SettingsPanelProps) {
  const [settings, setSettings] = useState(defaults);
  const [busy, setBusy] = useState(false);
  const [checkingUpdates, setCheckingUpdates] = useState(false);

  useEffect(() => {
    if (!isTauri()) return;
    void invoke<AppSettings>("load_app_settings")
      .then((loaded) => setSettings(loaded))
      .catch((error: unknown) => onNotice("error", `No se pudieron cargar los ajustes: ${String(error)}`));
  }, [onNotice]);

  function update<K extends keyof AppSettings>(key: K, value: AppSettings[K]) {
    setSettings((current) => ({ ...current, [key]: value }));
  }

  async function choosePath(key: "output_directory" | "ffmpeg_path" | "rules_path", directory: boolean, extensions?: string[]) {
    if (!isTauri()) {
      onNotice("info", "El selector de rutas está disponible en la aplicación de escritorio.");
      return;
    }
    try {
      const selected = await open({
        multiple: false,
        directory,
        filters: extensions?.length ? [{ name: "Archivos compatibles", extensions }] : undefined,
      });
      if (typeof selected === "string") update(key, selected);
    } catch (error) {
      onNotice("error", `No se pudo elegir la ruta: ${String(error)}`);
    }
  }

  async function saveSettings() {
    if (!isTauri()) {
      onNotice("info", "Los ajustes persistentes requieren OpusMate de escritorio.");
      return;
    }
    setBusy(true);
    try {
      await invoke("save_app_settings", { config: settings });
      document.documentElement.dataset.theme = settings.theme;
      onSettingsSaved(settings);
      onNotice("success", "Ajustes guardados.");
    } catch (error) {
      onNotice("error", `No se pudieron guardar los ajustes: ${String(error)}`);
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
    if (!isTauri()) {
      onNotice("info", "Se restauraron los valores predeterminados en esta sesión.");
      return;
    }
    setBusy(true);
    try {
      await invoke("save_app_settings", { config: defaults });
      document.documentElement.dataset.theme = defaults.theme;
      onSettingsSaved(defaults);
      onNotice("success", "Se restablecieron los ajustes predeterminados.");
    } catch (error) {
      onNotice("error", `No se pudieron restablecer los ajustes: ${String(error)}`);
    } finally {
      setBusy(false);
    }
  }

  return (
    <section className="settings-card">
      <div className="workbench-heading">
        <div><div className="eyebrow">PREFERENCIAS LOCALES</div><h2>Comportamiento de OpusMate</h2><p>Se guardan en la configuración de usuario de esta aplicación.</p></div>
        <Settings2 size={21} />
      </div>
      <div className="settings-grid">
        <label>Formato predeterminado<select value={settings.format} onChange={(event) => update("format", event.target.value)}><option value="opus">Opus</option><option value="mp3">MP3</option><option value="aac">AAC</option><option value="flac">FLAC</option></select></label>
        <label>Calidad predeterminada<select value={settings.bitrate_kbps} onChange={(event) => update("bitrate_kbps", Number(event.target.value))}>{[64, 96, 128, 160, 192, 256].map((rate) => <option key={rate} value={rate}>{rate} kbps</option>)}</select></label>
        <label>Objetivo LUFS<input type="number" min={-30} max={-5} step={1} value={settings.target_lufs} onChange={(event) => update("target_lufs", Number(event.target.value))} /></label>
        <label>Plantilla de nombre<input value={settings.filename_template} onChange={(event) => update("filename_template", event.target.value)} /></label>
        <SettingsPath label="Carpeta de salida" value={settings.output_directory ?? ""} onChange={(value) => update("output_directory", value || null)} onChoose={() => void choosePath("output_directory", true)} />
        <SettingsPath label="Ejecutable FFmpeg" value={settings.ffmpeg_path ?? ""} onChange={(value) => update("ffmpeg_path", value || null)} onChoose={() => void choosePath("ffmpeg_path", false, ["exe"])} />
        <SettingsPath label="Reglas TOML" value={settings.rules_path ?? ""} onChange={(value) => update("rules_path", value || null)} onChoose={() => void choosePath("rules_path", false, ["toml"])} />
        <label>Tema<select value={settings.theme} onChange={(event) => update("theme", event.target.value)}><option value="dark">Oscuro</option><option value="light">Claro</option><option value="system">Sistema</option></select></label>
        <label>Idioma<select value={settings.language} onChange={(event) => update("language", event.target.value)}><option value="es">Español</option></select></label>
      </div>
      <div className="settings-toggles">
        <CheckSetting label="Normalizar Opus (R128)" checked={settings.normalize} onChange={(value) => update("normalize", value)} />
        <CheckSetting label="Limpiar etiquetas en conversiones" checked={settings.clean_tags} onChange={(value) => update("clean_tags", value)} />
        <CheckSetting label="Copiar carátulas al convertir" checked={settings.copy_covers} onChange={(value) => update("copy_covers", value)} />
        <CheckSetting label="Comprobar actualizaciones al arrancar" checked={settings.check_updates} onChange={(value) => update("check_updates", value)} />
      </div>
      <div className="settings-update-row">
        <button className="button-secondary" onClick={() => void checkUpdates()} disabled={checkingUpdates} aria-busy={checkingUpdates}>
          <RefreshCw size={15} className={checkingUpdates ? "spin" : undefined} />
          {checkingUpdates ? "Buscando…" : "Buscar actualizaciones"}
        </button>
        <span>
          La versión instalada descarga e instala la actualización. En modo portátil solo se muestra
          el aviso con el enlace a la Release.
        </span>
      </div>
      <div className="settings-actions">
        <button className="button-secondary" onClick={() => void resetSettings()} disabled={busy}><RotateCcw size={15} /> Restablecer</button>
        <button className="button-primary" onClick={() => void saveSettings()} disabled={busy}><Save size={15} /> {busy ? "Guardando…" : "Guardar ajustes"}</button>
      </div>
    </section>
  );
}

function SettingsPath({ label, value, onChange, onChoose }: { label: string; value: string; onChange: (value: string) => void; onChoose: () => void }) {
  return <label>{label}<div className="settings-path"><input value={value} onChange={(event) => onChange(event.target.value)} /><button className="icon-button" type="button" aria-label={`Elegir ${label}`} onClick={onChoose}><Settings2 size={15} /></button></div></label>;
}

function CheckSetting({ label, checked, onChange }: { label: string; checked: boolean; onChange: (value: boolean) => void }) {
  return <label><input type="checkbox" checked={checked} onChange={(event) => onChange(event.target.checked)} />{label}</label>;
}
