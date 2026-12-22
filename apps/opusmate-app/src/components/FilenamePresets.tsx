import { BookmarkPlus, Trash2 } from "lucide-react";
import { useState } from "react";
import { useI18n } from "../i18n";

interface FilenamePreset {
  name: string;
  template: string;
}

const storageKey = "opusmate.filenamePresets";
const builtInPresets = [
  ["title", "{title}"],
  ["trackTitle", "{track:02} - {title}"],
  ["trackArtistTitle", "{track:02} - {artist} - {title}"],
  ["artistTitle", "{artist} - {title}"],
  ["artistAlbumTitle", "{artist} - {album} - {title}"],
] as const;

function readPresets(): FilenamePreset[] {
  try {
    const stored: unknown = JSON.parse(localStorage.getItem(storageKey) ?? "[]");
    if (!Array.isArray(stored)) return [];
    return stored.filter((item): item is FilenamePreset =>
      typeof item === "object" && item !== null &&
      typeof item.name === "string" && item.name.trim().length > 0 &&
      typeof item.template === "string" && item.template.trim().length > 0,
    ).slice(0, 20);
  } catch {
    return [];
  }
}

export function FilenamePresets({ value, onChange }: { value: string; onChange: (template: string) => void }) {
  const { t } = useI18n();
  const [presets, setPresets] = useState(readPresets);
  const [isNaming, setIsNaming] = useState(false);
  const [name, setName] = useState("");

  function persist(next: FilenamePreset[]) {
    setPresets(next);
    localStorage.setItem(storageKey, JSON.stringify(next));
  }

  function save() {
    const cleanName = name.trim().slice(0, 40);
    const cleanTemplate = value.trim();
    if (!cleanName || !cleanTemplate) return;
    const next = [
      ...presets.filter((preset) => preset.name.toLocaleLowerCase() !== cleanName.toLocaleLowerCase()),
      { name: cleanName, template: cleanTemplate },
    ].slice(-20);
    persist(next);
    setName("");
    setIsNaming(false);
  }

  return (
    <div className="filename-presets">
      <div className="template-presets" role="group" aria-label={t("convert.namePresets")}>
        {builtInPresets.map(([key, template]) => (
          <button key={key} type="button" aria-pressed={value === template} onClick={() => onChange(template)}>
            {t(`convert.namePreset.${key}`)}
          </button>
        ))}
        {presets.map((preset) => (
          <span className="saved-template-preset" key={preset.name}>
            <button type="button" aria-pressed={value === preset.template} onClick={() => onChange(preset.template)} title={preset.template}>{preset.name}</button>
            <button className="remove-template-preset" type="button" aria-label={t("convert.removeNamePreset", { name: preset.name })} title={t("convert.removeNamePreset", { name: preset.name })} onClick={() => persist(presets.filter((item) => item.name !== preset.name))}>
              <Trash2 size={12} aria-hidden="true" />
            </button>
          </span>
        ))}
      </div>
      {isNaming ? (
        <form className="save-template-preset" onSubmit={(event) => { event.preventDefault(); save(); }}>
          <input autoFocus maxLength={40} value={name} onChange={(event) => setName(event.target.value)} placeholder={t("convert.namePresetPlaceholder")} aria-label={t("convert.namePresetPlaceholder")} />
          <button className="button-secondary" type="submit" disabled={!name.trim() || !value.trim()}>{t("convert.saveNamePreset")}</button>
            <button className="icon-button" type="button" aria-label={t("convert.cancel")} onClick={() => { setIsNaming(false); setName(""); }}>×</button>
        </form>
      ) : (
        <button className="save-template-trigger" type="button" disabled={!value.trim()} onClick={() => setIsNaming(true)}>
          <BookmarkPlus size={14} aria-hidden="true" />{t("convert.saveNamePreset")}
        </button>
      )}
    </div>
  );
}
