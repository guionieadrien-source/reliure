import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { LibBook, NoteItem } from "../types";

export default function Notes() {
  const [books, setBooks] = useState<LibBook[]>([]);
  const [sel, setSel] = useState<LibBook | null>(null);
  const [notes, setNotes] = useState<NoteItem[]>([]);
  const [exported, setExported] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    invoke<LibBook[]>("library_list").then((l) => {
      const withNotes = l.filter((b) => b.notes > 0);
      setBooks(withNotes);
      if (withNotes[0]) choose(withNotes[0]);
    });
  }, []);

  async function choose(b: LibBook) {
    setSel(b);
    setExported(null);
    setError(null);
    setNotes(await invoke<NoteItem[]>("library_notes", { rel: b.rel }));
  }

  async function exportMd() {
    if (!sel) return;
    try {
      setExported(await invoke<string>("library_export", { rel: sel.rel }));
      setError(null);
    } catch (e) {
      setError(String(e));
    }
  }

  const shown = notes.filter((n) => n.kind !== "dogear");
  const marks = notes.length - shown.length;

  return (
    <>
      <h1>Notes et surlignages</h1>
      {books.length === 0 ? (
        <p className="soft">Aucune note sauvegardée pour l'instant.</p>
      ) : (
        <div className="deux">
          <div className="liste gauche">
            {books.map((b) => (
              <div key={b.rel} className={"choix" + (sel?.rel === b.rel ? " on" : "")} onClick={() => choose(b)}>
                <strong>{b.title}</strong>
                <div className="soft">{b.notes} note(s)</div>
              </div>
            ))}
          </div>
          <div className="detail">
            {sel && (
              <>
                <h2 className="big">{sel.title}</h2>
                <p className="actions">
                  <button className="secondary" onClick={exportMd}>Exporter en Markdown</button>
                </p>
                {exported && (
                  <div className="good">
                    Fichier créé : {exported}{" "}
                    <a className="lien" onClick={() => invoke("open_folder", { path: exported })}>Ouvrir le dossier</a>
                  </div>
                )}
                {error && <div className="warn">{error}</div>}
                {shown.map((n, i) => (
                  <div className="note" key={i}>
                    {n.text && <div className="surligne">{n.text}</div>}
                    {n.annotation && <div className="perso">Ma note : {n.annotation}</div>}
                    <div className="soft">{n.date.slice(0, 10)}</div>
                  </div>
                ))}
                {marks > 0 && <p className="soft">+ {marks} marque-page(s)</p>}
              </>
            )}
          </div>
        </div>
      )}
    </>
  );
}
