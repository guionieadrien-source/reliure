import { useEffect, useState } from "react";
import { check, type Update } from "@tauri-apps/plugin-updater";
import { relaunch } from "@tauri-apps/plugin-process";

/// Bandeau « nouvelle version disponible ». Vérifie au démarrage ; ne télécharge
/// rien sans que tu cliques. Seule la version est demandée : rien de toi n'est envoyé.
export default function MiseAJour() {
  const [update, setUpdate] = useState<Update | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    check().then(setUpdate).catch(() => {
      /* pas de réseau ou pas de nouvelle version : on ne dérange pas */
    });
  }, []);

  async function install() {
    if (!update) return;
    setBusy(true);
    setError(null);
    try {
      await update.downloadAndInstall();
      await relaunch();
    } catch (e) {
      setError(String(e));
      setBusy(false);
    }
  }

  if (!update) return null;
  return (
    <div className="maj">
      <span>Une nouvelle version de Reliure est disponible ({update.version}).</span>
      <button onClick={install} disabled={busy}>{busy ? "Mise à jour…" : "Mettre à jour"}</button>
      {error && <span className="warn">{error}</span>}
    </div>
  );
}
