import { useState } from "react";
import Liseuse from "./pages/Liseuse";
import Sauvegardes from "./pages/Sauvegardes";
import Bientot from "./pages/Bientot";
import Restauration from "./pages/Restauration";
import Bibliotheque from "./pages/Bibliotheque";
import Notes from "./pages/Notes";
import MiseAJour from "./MiseAJour";

const MENU = [
  { id: "liseuse", label: "Ma liseuse", icon: "M7 2h10a1 1 0 0 1 1 1v18a1 1 0 0 1-1 1H7a1 1 0 0 1-1-1V3a1 1 0 0 1 1-1z M10 18h4" },
  { id: "bibliotheque", label: "Bibliothèque", icon: "M4 5a2 2 0 0 1 2-2h13v16H6a2 2 0 0 0-2 2z M4 21V5" },
  { id: "notes", label: "Notes et surlignages", icon: "M4 20h4L19 9l-4-4L4 16z M13 7l4 4" },
  { id: "sauvegardes", label: "Sauvegardes", icon: "M7 18a4 4 0 0 1-.5-8A6 6 0 0 1 18 8.5 4.5 4.5 0 0 1 17.5 18z" },
  { id: "reglages", label: "Réglages", icon: "M12 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6z M12 2v3 M12 19v3 M2 12h3 M19 12h3" },
] as const;

export type PageId = (typeof MENU)[number]["id"] | "restauration";

export default function App() {
  const [page, setPage] = useState<PageId>("liseuse");
  return (
    <div className="layout">
      <nav className="sidebar">
        <div className="logo">Reliure</div>
        {MENU.map((m) => (
          <button key={m.id} className={"nav" + (page === m.id ? " active" : "")} onClick={() => setPage(m.id)}>
            <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
              <path d={m.icon} />
            </svg>
            {m.label}
          </button>
        ))}
      </nav>
      <main>
        <MiseAJour />
        {page === "liseuse" && <Liseuse goTo={setPage} />}
        {page === "sauvegardes" && <Sauvegardes goTo={setPage} />}
        {page === "restauration" && <Restauration goTo={setPage} />}
        {page === "bibliotheque" && <Bibliotheque goTo={setPage} />}
        {page === "notes" && <Notes />}
        {page === "reglages" && <Bientot titre="Réglages" />}
      </main>
    </div>
  );
}
