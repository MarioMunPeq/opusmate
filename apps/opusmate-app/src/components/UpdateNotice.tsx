import { motion } from "framer-motion";
import { Download, ExternalLink, X } from "lucide-react";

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
          <span className="update-eyebrow">ACTUALIZACIÓN DISPONIBLE</span>
          <strong>Hay una versión nueva ({version})</strong>
        </div>
        <button className="update-close" onClick={onLater} aria-label="Recordar más tarde">
          <X size={15} />
        </button>
      </div>

      {notes.trim() && <p className="update-notes">{notes.trim()}</p>}

      {portable && (
        <p className="update-portable">
          Estás usando la versión portátil. Descarga el nuevo paquete y sustituye la carpeta cuando
          OpusMate no esté abierto; tus datos de <code>./data</code> se conservan.
        </p>
      )}

      {downloading ? (
        <div className="update-progress">
          <div className="update-progress-track">
            <i style={{ width: `${percent}%` }} />
          </div>
          <span>{percent} % · descargando e instalando…</span>
        </div>
      ) : (
        <div className="update-actions">
          <button className="button-primary" onClick={onInstall}>
            {portable ? <ExternalLink size={15} /> : <Download size={15} />}
            {portable ? "Ver Release" : "Actualizar"}
          </button>
          <button className="button-secondary" onClick={onLater}>
            Más tarde
          </button>
        </div>
      )}
    </motion.aside>
  );
}
