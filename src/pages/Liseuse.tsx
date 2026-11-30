import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { Backup, Status } from "../types";
import type { PageId } from "../App";

export default function Liseuse({ goTo }: { goTo: (p: PageId) => void }) {
  const [status, setStatus] = useState<Status | null>(null);
  const [last, setLast] = useState<Backup | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);
  const [saving, setSaving] = useState(false);
  const [done, setDone] = useState<Backup | null>(null);
  const [ejected, setEjected] = useState(false);

  async function refresh() {
    setLoading(true);
    setError(null);
    try {
      setStatus(await invoke<Status | null>("kobo_status"));
    } catch (e) {
      setError(String(e));
      setStatus(null);
    }
    const list = await invoke<Backup[]>("list_backups");
    setLast(list[0] ?? null);
    setLoading(false);
  }

  async function save() {
    setSaving(true);
    setError(null);
    setDone(null);
    try {
      const r = await invoke<Backup>("backup_now");
      setDone(r);
      setLast(r);
    } catch (e) {
      setError(String(e));
    }
    setSaving(false);
  }

  async function eject() {
    setError(null);
    try {
      await invoke("eject_kobo");
      setEjected(true);
      setStatus(null);
      setDone(null);
    } catch (e) {
      setError(String(e));
    }
  }

  // Détection automatique : on vérifie toutes les 3 s si la liseuse est là,
  // et on relit son état seulement quand la situation change.
  useEffect(() => {
    refresh();
    let was: boolean | null = null;
    const t = setInterval(async () => {
      const now = await invoke<boolean>("kobo_present");
      if (was !== null && now !== was) {
        if (now) setEjected(false);
        refresh();
      }
      was = now;
    }, 3000);
    return () => clearInterval(t);
  }, []);

  return (
    <>
      <h1>Ma liseuse</h1>
      {status ? (
        <>
          <span className="pill ok">Kobo connectée</span>
          <h2 className="big">{last ? "Ta dernière sauvegarde date du " + last.date + "." : "Pas encore de sauvegarde."}</h2>
          <div className="cards">
            <div className="card"><b>{status.books}</b>livres</div>
            <div className="card"><b>{status.highlights + status.notes + status.other_marks}</b>notes, surlignages et marque-pages</div>
            <div className="card"><b>{status.firmware ?? "?"}</b>version de la liseuse</div>
          </div>
          {!status.schema_ok && (
            <div className="warn">
              Cette liseuse ne peut pas être modifiée par Reliure (la sauvegarde reste possible) : {status.schema_problem}
            </div>
          )}
          <p className="actions">
            <button onClick={save} disabled={saving}>{saving ? "Sauvegarde en cours…" : "Sauvegarder maintenant"}</button>
            <button className="secondary" onClick={eject} disabled={saving}>Éjecter la liseuse</button>
          </p>
          {done && (
            <div className="good">
              Sauvegarde terminée : {done.books_on_kobo} livres ({done.books_copied} nouveaux copiés), {done.bookmarks_total} notes, surlignages et marque-pages
              ({done.new_bookmarks} nouveaux).{" "}
              <a onClick={() => goTo("sauvegardes")}>Voir l'historique</a>
            </div>
          )}
        </>
      ) : (
        <>
          <span className="pill off">Liseuse non détectée</span>
          {ejected && <div className="good">La liseuse est éjectée : tu peux la débrancher.</div>}
          <p>Branche ta liseuse en USB, puis appuie sur « Se connecter » sur son écran.</p>
        </>
      )}
      {error && <div className="warn">{error}</div>}
      <p className="soft">
        Liseuse neuve ou vidée ? <a className="lien" onClick={() => goTo("restauration")}>Restaurer sur une nouvelle liseuse</a>
      </p>
      {!status && (
        <p>
          <button className="secondary" onClick={refresh} disabled={loading}>{loading ? "Recherche…" : "Chercher la liseuse"}</button>
        </p>
      )}
    </>
  );
}
