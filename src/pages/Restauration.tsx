import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { BooksPlan, NotesPlan } from "../types";
import type { PageId } from "../App";

const STEPS = ["Livres", "Éjecter", "Notes", "Terminé"];

export default function Restauration({ goTo }: { goTo: (p: PageId) => void }) {
  const [step, setStep] = useState(1);
  const [books, setBooks] = useState<BooksPlan | null>(null);
  const [notes, setNotes] = useState<NotesPlan | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [booksDone, setBooksDone] = useState<number | null>(null);
  const [notesDone, setNotesDone] = useState<number | null>(null);
  const [ejected, setEjected] = useState(false);
  const [present, setPresent] = useState(true);

  async function run<T>(f: () => Promise<T>): Promise<T | null> {
    setBusy(true);
    setError(null);
    try {
      return await f();
    } catch (e) {
      setError(String(e));
      return null;
    } finally {
      setBusy(false);
    }
  }

  // Étape 1 : simulation des livres
  useEffect(() => {
    if (step === 1) run(() => invoke<BooksPlan>("restore_plan_books")).then((p) => p && setBooks(p));
  }, [step]);

  // Étape 3 : simulation des notes
  useEffect(() => {
    if (step === 3) run(() => invoke<NotesPlan>("restore_plan_notes")).then((p) => p && setNotes(p));
  }, [step]);

  // Étape 2 : on attend que la liseuse soit rebranchée
  useEffect(() => {
    if (step !== 2) return;
    const t = setInterval(async () => {
      const p = await invoke<boolean>("kobo_present");
      setPresent(p);
      // Éjectée par un autre moyen (Finder, bouton de la liseuse…) : ça compte aussi.
      if (!p) setEjected(true);
    }, 2000);
    return () => clearInterval(t);
  }, [step]);

  async function applyBooks() {
    const n = await run(() => invoke<number>("restore_apply_books"));
    if (n !== null) {
      setBooksDone(n);
      setStep(2);
    }
  }
  async function applyNotes() {
    const n = await run(() => invoke<number>("restore_apply_notes"));
    if (n !== null) {
      setNotesDone(n);
      setStep(4);
    }
  }
  async function eject() {
    // Tauri renvoie « null » quand la commande réussit sans valeur : on renvoie donc `true` nous-mêmes.
    const ok = await run(async () => {
      await invoke("eject_kobo");
      return true;
    });
    if (ok) {
      setEjected(true);
      setPresent(false);
    }
  }

  return (
    <>
      <h1>Restaurer sur une nouvelle liseuse</h1>
      <div className="steps">
        {STEPS.map((s, i) => (
          <span key={s} className={"step" + (step === i + 1 ? " on" : step > i + 1 ? " past" : "")}>
            {i + 1}. {s}
          </span>
        ))}
      </div>

      {step === 1 && (
        <>
          <h2 className="big">D'abord, les livres</h2>
          {books && (
            <>
              <p>
                {books.to_restore.length === 0
                  ? "Tous les livres de ta sauvegarde sont déjà sur la liseuse."
                  : `${books.to_restore.length} livre(s) manquent sur la liseuse (${books.already_on_kobo} sont déjà dessus).`}
              </p>
              {books.to_restore.length > 0 && (
                <div className="liste">{books.to_restore.map((b) => <div key={b}>{b}</div>)}</div>
              )}
              <p className="soft">Rien n'est écrit tant que tu ne confirmes pas. Les livres reviennent exactement au même endroit.</p>
              {books.to_restore.length > 0 ? (
                <button onClick={applyBooks} disabled={busy}>{busy ? "Copie en cours…" : "Remettre ces livres sur la liseuse"}</button>
              ) : (
                <button onClick={() => setStep(3)}>Passer aux notes</button>
              )}
            </>
          )}
        </>
      )}

      {step === 2 && (
        <>
          <h2 className="big">Maintenant, éjecte la liseuse</h2>
          <p>{booksDone} livre(s) remis. La Kobo doit les « réimporter » avant qu'on remette les notes :</p>
          <ol>
            <li>Clique sur « Éjecter la liseuse », puis débranche-la.</li>
            <li>Attends que les livres réapparaissent sur son écran (jusqu'à une minute).</li>
            <li>Rebranche-la et appuie sur « Se connecter ».</li>
          </ol>
          <p className="actions">
            <button onClick={eject} disabled={busy || !present}>Éjecter la liseuse</button>
            <button className="secondary" onClick={() => setStep(3)} disabled={!ejected || !present}>
              La liseuse est rebranchée, continuer
            </button>
          </p>
          {ejected && !present && <div className="good">La liseuse est éjectée : tu peux la débrancher.</div>}
        </>
      )}

      {step === 3 && (
        <>
          <h2 className="big">Ensuite, les notes</h2>
          {notes && !notes.schema_ok && (
            <div className="warn">
              Cette liseuse ne peut pas être modifiée par Reliure : {notes.schema_problem}. Rien n'est écrit.
            </div>
          )}
          {notes && notes.schema_ok && (
            <>
              <p>
                {notes.to_restore.length === 0
                  ? "Aucune note à remettre : tout est déjà sur la liseuse."
                  : `${notes.to_restore.length} note(s), surlignage(s) ou marque-page(s) à remettre (${notes.already_on_kobo} sont déjà sur la liseuse).`}
              </p>
              {notes.to_restore.length > 0 && (
                <div className="liste">
                  {notes.to_restore.map((n, i) => (
                    <div key={i}>
                      <strong>{n.book}</strong>
                      <div className="soft">{n.text || n.kind}</div>
                    </div>
                  ))}
                </div>
              )}
              {notes.impossible > 0 && (
                <div className="warn">
                  {notes.impossible} note(s) concernent des livres absents de la liseuse ({notes.impossible_books.join(", ")}). On n'y
                  touche pas : remets d'abord ces livres.
                </div>
              )}
              <p className="soft">Une copie de sécurité de la base actuelle est faite avant, dans ton dossier de sauvegarde.</p>
              {notes.to_restore.length > 0 ? (
                <button onClick={applyNotes} disabled={busy}>{busy ? "En cours…" : "Remettre ces notes"}</button>
              ) : (
                <button onClick={() => { setNotesDone(0); setStep(4); }}>Terminer</button>
              )}
            </>
          )}
        </>
      )}

      {step === 4 && (
        <>
          <h2 className="big">C'est terminé</h2>
          <div className="good">{notesDone} note(s), surlignage(s) ou marque-page(s) remis.</div>
          <p>Éjecte la liseuse, débranche-la, puis ouvre un livre pour vérifier que tes notes sont revenues.</p>
          <p className="actions">
            <button onClick={eject} disabled={busy || !present}>Éjecter la liseuse</button>
            <button className="secondary" onClick={() => goTo("liseuse")}>Retour à Ma liseuse</button>
          </p>
          {ejected && !present && <div className="good">La liseuse est éjectée : tu peux la débrancher.</div>}
        </>
      )}

      {error && <div className="warn">{error}</div>}
    </>
  );
}
