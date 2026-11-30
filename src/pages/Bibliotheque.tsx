import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { LibBook } from "../types";
import type { PageId } from "../App";

type Filtre = "tous" | "notes" | "seulement";

export default function Bibliotheque({ goTo }: { goTo: (p: PageId) => void }) {
  const [books, setBooks] = useState<LibBook[] | null>(null);
  const [q, setQ] = useState("");
  const [filtre, setFiltre] = useState<Filtre>("tous");

  useEffect(() => {
    invoke<LibBook[]>("library_list").then(setBooks);
  }, []);

  const connected = books?.some((b) => b.on_kobo !== null) ?? false;
  const shown = (books ?? []).filter((b) => {
    if (q && !(b.title + " " + b.rel).toLowerCase().includes(q.toLowerCase())) return false;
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
      <input className="search" placeholder="Chercher un titre…" value={q} onChange={(e) => setQ(e.target.value)} />
      <div className="steps">
        {([["tous", "Tous"], ["notes", "Avec des notes"], ["seulement", "Sauvegardés seulement"]] as const).map(([id, label]) => (
          <button key={id} className={"chip" + (filtre === id ? " on" : "")} onClick={() => setFiltre(id)}>{label}</button>
        ))}
      </div>
      {books && books.length === 0 && <p>Aucun livre sauvegardé pour l'instant. Fais une sauvegarde depuis « Ma liseuse ».</p>}
      {filtre === "seulement" && !connected && <div className="warn">Branche la liseuse pour savoir quels livres n'y sont plus.</div>}
      {shown.map((b) => (
        <div className="row livre" key={b.rel}>
          <div>
            <strong>{b.title}</strong>
            <div className="soft">{b.rel}</div>
          </div>
          <div className="droite">
            {b.notes > 0 && <span className="soft">{b.notes} note(s)</span>}
            {b.on_kobo === true && <span className="pill ok">Sur la liseuse</span>}
            {b.on_kobo === false && <span className="pill off">Sauvegardé seulement</span>}
          </div>
        </div>
      ))}
      {books && books.some((b) => b.on_kobo === false) && (
        <p>
          <a className="lien" onClick={() => goTo("restauration")}>Remettre les livres manquants sur la liseuse</a>
        </p>
      )}
    </>
  );
}
