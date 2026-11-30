import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";

type Status = {
  root: string;
  books: number;
  highlights: number;
  notes: number;
  other_marks: number;
  firmware: string | null;
  schema_ok: boolean;
  schema_problem: string | null;
};

export default function App() {
  const [status, setStatus] = useState<Status | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);

  async function refresh() {
    setLoading(true);
    setError(null);
    try {
      setStatus(await invoke<Status | null>("kobo_status"));
    } catch (e) {
      setError(String(e));
      setStatus(null);
    }
    setLoading(false);
  }

  useEffect(() => {
    refresh();
  }, []);

  return (
    <main>
      <h1>Ma liseuse</h1>
      {status ? (
        <>
          <span className="pill ok">Kobo connectée</span>
          <div className="cards">
            <div className="card"><b>{status.books}</b>livres</div>
            <div className="card"><b>{status.highlights + status.notes}</b>surlignages et notes</div>
            <div className="card"><b>{status.firmware ?? "?"}</b>version de la liseuse</div>
          </div>
          {!status.schema_ok && (
            <div className="warn">
              Cette liseuse ne peut pas être modifiée par Reliure : {status.schema_problem}
            </div>
          )}
        </>
      ) : (
        <>
          <span className="pill off">Liseuse non détectée</span>
          <p>Branche ta liseuse en USB, puis appuie sur « Se connecter » sur son écran.</p>
        </>
      )}
      {error && <div className="warn">{error}</div>}
      <p><button onClick={refresh} disabled={loading}>{loading ? "Recherche…" : "Chercher la liseuse"}</button></p>
    </main>
  );
}
