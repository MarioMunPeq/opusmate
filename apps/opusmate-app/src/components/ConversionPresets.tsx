import { BookmarkPlus, ChevronDown, Trash2 } from "lucide-react";
import { useState } from "react";
import { useI18n } from "../i18n";

export interface ConversionPresetValues {
  format: string;
  bitrate: string;
  customBitrate: number;
  normalize: boolean;
  cleanTags: boolean;
  copyCovers: boolean;
  targetLufs: number;
  filenameTemplate: string;
  sameFolder: boolean;
  outputFolder: string;
  preserveSubfolders: boolean;
  syncOnlyNew: boolean;
}

interface ConversionPreset extends ConversionPresetValues {
  name: string;
}

const storageKey = "opusmate.conversionPresets";

function readPresets(): ConversionPreset[] {
  try {
    const stored: unknown = JSON.parse(localStorage.getItem(storageKey) ?? "[]");
    if (!Array.isArray(stored)) return [];
    return stored.filter((item): item is ConversionPreset =>
      typeof item === "object" && item !== null &&
      typeof item.name === "string" && item.name.trim().length > 0 &&
      ["opus", "mp3", "aac", "flac"].includes(item.format) &&
      ["auto", "custom", "64", "96", "128", "160", "192", "256"].includes(item.bitrate) &&
      typeof item.customBitrate === "number" && Number.isInteger(item.customBitrate) && item.customBitrate >= 64 && item.customBitrate <= 256 &&
      typeof item.normalize === "boolean" && typeof item.cleanTags === "boolean" &&
      typeof item.copyCovers === "boolean" && typeof item.targetLufs === "number" && item.targetLufs >= -30 && item.targetLufs <= -5 &&
      typeof item.filenameTemplate === "string" && typeof item.sameFolder === "boolean" &&
      typeof item.outputFolder === "string" && typeof item.preserveSubfolders === "boolean" &&
      (item.syncOnlyNew === undefined || typeof item.syncOnlyNew === "boolean"),
    ).map((item) => ({ ...item, syncOnlyNew: item.syncOnlyNew === true })).slice(0, 20);
  } catch {
    return [];
  }
}

function equalValues(left: ConversionPresetValues, right: ConversionPresetValues): boolean {
  return left.format === right.format && left.bitrate === right.bitrate &&
    left.customBitrate === right.customBitrate && left.normalize === right.normalize &&
    left.cleanTags === right.cleanTags && left.copyCovers === right.copyCovers &&
    left.targetLufs === right.targetLufs && left.filenameTemplate === right.filenameTemplate &&
    left.sameFolder === right.sameFolder && left.outputFolder === right.outputFolder &&
    left.preserveSubfolders === right.preserveSubfolders && left.syncOnlyNew === right.syncOnlyNew;
}

export function ConversionPresets({ value, onApply }: {
  value: ConversionPresetValues;
  onApply: (preset: ConversionPresetValues) => void;
}) {
  const { t } = useI18n();
  const [presets, setPresets] = useState(readPresets);
  const [naming, setNaming] = useState(false);
  const [name, setName] = useState("");

  function persist(next: ConversionPreset[]) {
    localStorage.setItem(storageKey, JSON.stringify(next));
    setPresets(next);
  }

  function save() {
    const cleanName = name.trim().slice(0, 40);
    if (!cleanName) return;
    const next = [
      ...presets.filter((preset) => preset.name.toLocaleLowerCase() !== cleanName.toLocaleLowerCase()),
      { ...value, name: cleanName },
    ].slice(-20);
    persist(next);
    setName("");
    setNaming(false);
  }

  return (
    <details className="conversion-presets">
      <summary>{t("convert.savedProfiles")}<ChevronDown size={14} aria-hidden="true" /></summary>
      <div className="conversion-presets-content">
        {presets.length > 0 ? (
          <div className="template-presets" role="group" aria-label={t("convert.savedProfiles")}>
            {presets.map((preset) => (
              <span className="saved-template-preset" key={preset.name}>
                <button type="button" aria-pressed={equalValues(value, preset)} onClick={() => onApply(preset)}>{preset.name}</button>
                <button className="remove-template-preset" type="button" aria-label={t("convert.removeSavedProfile", { name: preset.name })} title={t("convert.removeSavedProfile", { name: preset.name })} onClick={() => persist(presets.filter((item) => item.name !== preset.name))}>
                  <Trash2 size={12} aria-hidden="true" />
                </button>
              </span>
            ))}
          </div>
        ) : <p>{t("convert.noSavedProfiles")}</p>}
        {naming ? (
          <form className="save-template-preset" onSubmit={(event) => { event.preventDefault(); save(); }}>
            <input autoFocus maxLength={40} value={name} onChange={(event) => setName(event.target.value)} placeholder={t("convert.profileNamePlaceholder")} aria-label={t("convert.profileNamePlaceholder")} />
            <button className="button-secondary" type="submit" disabled={!name.trim()}>{t("convert.saveProfile")}</button>
            <button className="icon-button" type="button" aria-label={t("convert.cancel")} onClick={() => { setNaming(false); setName(""); }}>×</button>
          </form>
        ) : (
          <button className="save-template-trigger" type="button" onClick={() => setNaming(true)}>
            <BookmarkPlus size={14} aria-hidden="true" />{t("convert.saveProfile")}
          </button>
        )}
      </div>
    </details>
  );
}
