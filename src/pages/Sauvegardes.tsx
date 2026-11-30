import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { Backup } from "../types";
import type { PageId } from "../App";

export default function Sauvegardes({ goTo }: { goTo: (p: PageId) => void }) {
  const [list, setList] = useState<Backup[]>([]);
  const [folder, setFolder] = useState("");

  useEffect(() => {
    invoke<Backup[]>("list_backups").then(setList);
    invoke<string>("backup_folder").then(setFolder);
  }, []);

  return (
    <>
      <h1>Sauvegardes</h1>
      <p className="soft">Dossier : {folder}</p>
      <p><button className="secondary" onClick={() => goTo("restauration")}>Restaurer sur une nouvelle liseuse</button></p>
      {list.length === 0 && <p>Aucune sauvegarde pour l'instant.</p>}
      {list.map((b) => (
        <div className="row" key={b.folder}>
          <div>
            <strong>{b.date}</strong>
            <div className="soft">
              {b.books_on_kobo} livres ({b.books_copied} nouveaux) · {b.bookmarks_total} notes, surlignages et marque-pages ({b.new_bookmarks} nouveaux)
            </div>
          </div>
        </div>
      ))}
    </>
  );
}
