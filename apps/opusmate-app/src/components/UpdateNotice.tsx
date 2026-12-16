import { motion } from "framer-motion";
import { Download, ExternalLink, X } from "lucide-react";
import { useI18n } from "../i18n";

interface UpdateNoticeProps {
  version: string;
  notes: string;
  portable: boolean;
  downloading: boolean;
  progress: number;
  onInstall: () => void;
  onLater: () => void;
}

export function UpdateNotice({
  version,
  notes,
  portable,
  downloading,
  progress,
  onInstall,
  onLater,
}: UpdateNoticeProps) {
  const { t, formatNumber } = useI18n();
  const percent = Math.round(Math.min(100, Math.max(0, progress)));
  return (
    <motion.aside
      className="update-notice"
      role="status"
      aria-live="polite"
      initial={{ opacity: 0, y: -8 }}
      animate={{ opacity: 1, y: 0 }}
      exit={{ opacity: 0, y: -8 }}
    >
      <div className="update-notice-head">
        <div>
          <span className="update-eyebrow">{t("update.eyebrow")}</span>
          <strong>{t("update.title", { version })}</strong>
        </div>
        <button className="update-close" onClick={onLater} aria-label={t("update.laterAria")}>
          <X size={15} />
        </button>
      </div>

      {notes.trim() && <p className="update-notes">{notes.trim()}</p>}

      {portable && (
        <p className="update-portable">{t("update.portable", { path: "./data" })}</p>
      )}

      {downloading ? (
        <div className="update-progress">
          <div className="update-progress-track">
            <i style={{ width: `${percent}%` }} />
          </div>
          <span>{t("update.downloading", { percent: formatNumber(percent) })}</span>
        </div>
      ) : (
        <div className="update-actions">
          <button className="button-primary" onClick={onInstall}>
            {portable ? <ExternalLink size={15} /> : <Download size={15} />}
            {portable ? t("update.viewRelease") : t("update.install")}
          </button>
          <button className="button-secondary" onClick={onLater}>
            {t("update.later")}
          </button>
        </div>
      )}
    </motion.aside>
  );
}
