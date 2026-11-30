import { getVersion } from "@tauri-apps/api/app";
import { useEffect, useState } from "react";

export default function Reglages() {
  const [version, setVersion] = useState("");
  useEffect(() => { getVersion().then(setVersion).catch(() => {}); }, []);
  return (
    <div>
      <h1>Réglages</h1>
      <p>Version de Reliure : <strong>{version}</strong></p>
      <p>Les mises à jour sont proposées automatiquement au démarrage.</p>
    </div>
  );
}
