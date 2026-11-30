import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import type { LibBook } from "../types";
import type { PageId } from "../App";

type Rapport = { imported: string[]; skipped: string[] };
type Filtre = "tous" | "nonlus" | "encours" | "lus" | "notes" | "seulement";

function etat(b: LibBook): string | null {
  if (b.read_status === 2) return "Lu";
  if (b.read_status === 1) return b.percent ? `En cours (${b.percent} %)` : "En cours";
  if (b.read_status === 0) return "Non lu";
  return null;
}

export default function Bibliotheque({ goTo }: { goTo: (p: PageId) => void }) {
  const [books, setBooks] = useState<LibBook[] | null>(null);
  const [q, setQ] = useState("");
  const [filtre, setFiltre] = useState<Filtre>("tous");

  const [choisis, setChoisis] = useState<Set<string>>(new Set());
  const [confirm, setConfirm] = useState(false);
  const [busy, setBusy] = useState(false);
  const [msg, setMsg] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  function reload() {
    invoke<LibBook[]>("library_list").then(setBooks);
  }
  useEffect(reload, []);

  async function importer() {
    setMsg(null);
    setError(null);
    const picked = await open({
      multiple: true,
      filters: [{ name: "Livres", extensions: ["epub", "kepub", "pdf", "cbz", "cbr", "mobi", "fb2", "txt"] }],
    });
    if (!picked) return;
    const paths = Array.isArray(picked) ? picked : [picked];
    try {
      const r = await invoke<Rapport>("library_import", { paths });
      setMsg(
        `${r.imported.length} livre(s) ajouté(s) à ta bibliothèque.` +
          (r.skipped.length ? ` Ignoré(s) : ${r.skipped.join(", ")}.` : "") +
          " Ils ne sont pas encore sur la liseuse : coche-les, puis envoie-les."
      );
      reload();
    } catch (e) {
      setError(String(e));
    }
  }

  function toggle(rel: string) {
    const n = new Set(choisis);
    n.has(rel) ? n.delete(rel) : n.add(rel);
    setChoisis(n);
    setConfirm(false);
  }

  async function envoyer() {
    setBusy(true);
    setError(null);
    try {
      const n = await invoke<number>("library_send", { rels: [...choisis] });
      setMsg(`${n} livre(s) envoyé(s) sur la liseuse. Éjecte-la pour que la Kobo les importe.`);
      setChoisis(new Set());
      setConfirm(false);
      reload();
    } catch (e) {
      setError(String(e));
    }
    setBusy(false);
  }

  const connected = books?.some((b) => b.on_kobo !== null) ?? false;
  const shown = (books ?? []).filter((b) => {
    if (q && !(b.title + " " + b.rel).toLowerCase().includes(q.toLowerCase())) return false;
    if (filtre === "nonlus") return b.read_status === 0;
    if (filtre === "encours") return b.read_status === 1;
    if (filtre === "lus") return b.read_status === 2;
    if (filtre === "notes") return b.notes > 0;
    if (filtre === "seulement") return b.on_kobo === false;
    return true;
  });

  return (
    <>
      <h1>Bibliothèque</h1>
      <p className="soft">
        {books ? `${books.length} livre(s) sauvegardé(s) sur ton ordinateur.` : "Chargement…"}
        {books && !connected && " Branche la liseuse pour voir lesquels y sont encore."}
      </p>
      <p className="actions">
        <button onClick={importer}>Importer des ePub</button>
      </p>
      {msg && <div className="good">{msg}</div>}
      {error && <div className="warn">{error}</div>}
      <input className="search" placeholder="Chercher un titre…" value={q} onChange={(e) => setQ(e.target.value)} />
      <div className="steps">
        {([["tous", "Tous"], ["nonlus", "Non lus"], ["encours", "En cours"], ["lus", "Lus"], ["notes", "Avec des notes"], ["seulement", "Sauvegardés seulement"]] as const).map(([id, label]) => (
          <button key={id} className={"chip" + (filtre === id ? " on" : "")} onClick={() => setFiltre(id)}>{label}</button>
        ))}
      </div>
      {books && books.length === 0 && <p>Aucun livre sauvegardé pour l'instant. Fais une sauvegarde depuis « Ma liseuse ».</p>}
      {filtre === "seulement" && !connected && <div className="warn">Branche la liseuse pour savoir quels livres n'y sont plus.</div>}
      {shown.map((b) => (
        <div className="row livre" key={b.rel}>
          {b.on_kobo === false && (
            <input type="checkbox" className="case" checked={choisis.has(b.rel)} onChange={() => toggle(b.rel)} />
          )}
          <div style={{ flex: 1 }}>
            <strong>{b.title}</strong>
            <div className="soft">{b.rel}</div>
          </div>
          <div className="droite">
            {etat(b) && <span className="soft">{etat(b)}</span>}
            {b.notes > 0 && <span className="soft">{b.notes} note(s)</span>}
            {b.on_kobo === true && <span className="pill ok">Sur la liseuse</span>}
            {b.on_kobo === false && <span className="pill off">Sauvegardé seulement</span>}
          </div>
        </div>
      ))}
      {choisis.size > 0 && (
        <div className="good">
          {!confirm ? (
            <>
              {choisis.size} livre(s) coché(s).{" "}
              <button onClick={() => setConfirm(true)}>Envoyer sur la liseuse</button>
            </>
          ) : (
            <>
              Envoyer {choisis.size} livre(s) sur la liseuse ? Rien n'est remplacé sur la Kobo.{" "}
              <button onClick={envoyer} disabled={busy}>{busy ? "Envoi…" : "Oui, envoyer"}</button>{" "}
              <button className="secondary" onClick={() => setConfirm(false)}>Annuler</button>
            </>
          )}
        </div>
      )}
      {books && books.some((b) => b.on_kobo === false) && (
        <p>
          <a className="lien" onClick={() => goTo("restauration")}>Remettre les livres manquants sur la liseuse</a>
        </p>
      )}
    </>
  );
}
