import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import type { LibBook } from "../types";
import type { PageId } from "../App";

type Rapport = { imported: string[]; skipped: string[] };
type Filtre = "tous" | "nouveaux" | "nonlus" | "encours" | "lus" | "notes" | "seulement";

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
  const [dossiers, setDossiers] = useState<string[]>([]);
  const [dossier, setDossier] = useState<string | null>(null); // null = tous ; "" = sans dossier
  const [editRel, setEditRel] = useState<string | null>(null);
  const [fTitre, setFTitre] = useState("");
  const [fAuteur, setFAuteur] = useState("");
  const [fDossier, setFDossier] = useState("");
  const [nouveau, setNouveau] = useState<string | null>(null);
  const [renom, setRenom] = useState<string | null>(null);
  const [supprRel, setSupprRel] = useState<string | null>(null);

  function reload() {
    invoke<LibBook[]>("library_list").then(setBooks);
    invoke<string[]>("library_folders").then(setDossiers);
  }

  async function action(cmd: string, args: Record<string, unknown>): Promise<boolean> {
    setError(null);
    try {
      await invoke(cmd, args);
      reload();
      return true;
    } catch (e) {
      setError(String(e));
      return false;
    }
  }

  function ouvrirEdition(b: LibBook) {
    setEditRel(b.rel);
    setFTitre(b.title);
    setFAuteur(b.author ?? "");
    setFDossier(b.folder ?? "");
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
  const estNouveau = (b: LibBook) => b.added !== null && b.on_kobo === false;
  const nouveaux = (books ?? []).filter(estNouveau);
  const shown = (books ?? []).filter((b) => {
    if (filtre === "nouveaux") return estNouveau(b);
    if (dossier !== null && (b.folder ?? "") !== dossier) return false;
    if (q && !(b.title + " " + (b.author ?? "") + " " + b.rel).toLowerCase().includes(q.toLowerCase())) return false;
    if (filtre === "nonlus") return b.read_status === 0;
    if (filtre === "encours") return b.read_status === 1;
    if (filtre === "lus") return b.read_status === 2;
    if (filtre === "notes") return b.notes > 0;
    if (filtre === "seulement") return b.on_kobo === false;
    return true;
  }).sort((a, b) => Number(estNouveau(b)) - Number(estNouveau(a)) || (estNouveau(a) && estNouveau(b) ? (b.added ?? 0) - (a.added ?? 0) : 0));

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
      {nouveaux.length > 0 && (
        <div className="good">
          <strong>{nouveaux.length} nouveau(x) livre(s) prêt(s) à envoyer sur la liseuse.</strong>{" "}
          <button onClick={() => { setFiltre("nouveaux"); setChoisis(new Set(nouveaux.map((b) => b.rel))); setConfirm(false); }}>Les cocher pour l'envoi</button>
        </div>
      )}
      <input className="search" placeholder="Chercher un titre…" value={q} onChange={(e) => setQ(e.target.value)} />
      <div className="steps">
        {([["tous", "Tous"], ["nouveaux", "Nouveaux"], ["nonlus", "Non lus"], ["encours", "En cours"], ["lus", "Lus"], ["notes", "Avec des notes"], ["seulement", "Sauvegardés seulement"]] as const).map(([id, label]) => (
          <button key={id} className={"chip" + (filtre === id ? " on" : "")} onClick={() => setFiltre(id)}>{label}</button>
        ))}
      </div>
      <div className="steps">
        <button className={"chip" + (dossier === null ? " on" : "")} onClick={() => setDossier(null)}>Tous les dossiers</button>
        {dossiers.map((d) => (
          <button key={d} className={"chip" + (dossier === d ? " on" : "")} onClick={() => { setDossier(d); setRenom(null); }}>{d}</button>
        ))}
        <button className={"chip" + (dossier === "" ? " on" : "")} onClick={() => setDossier("")}>Sans dossier</button>
        {nouveau === null ? (
          <button className="chip" onClick={() => setNouveau("")}>+ Nouveau dossier</button>
        ) : (
          <span>
            <input autoFocus placeholder="Nom du dossier" value={nouveau} onChange={(e) => setNouveau(e.target.value)} />{" "}
            <button onClick={async () => { if (await action("folder_create", { name: nouveau })) setNouveau(null); }}>Créer</button>{" "}
            <button className="secondary" onClick={() => setNouveau(null)}>Annuler</button>
          </span>
        )}
      </div>
      {dossier && (
        <p className="soft">
          {renom === null ? (
            <>
              Dossier « {dossier} » :{" "}
              <a className="lien" onClick={() => setRenom(dossier)}>renommer</a>
              {" · "}
              <a className="lien" onClick={async () => { if (window.confirm(`Supprimer le dossier « ${dossier} » ? Les livres ne sont pas supprimés, ils passent « sans dossier ».`)) { if (await action("folder_delete", { name: dossier })) setDossier(null); } }}>supprimer</a>
            </>
          ) : (
            <>
              <input value={renom} onChange={(e) => setRenom(e.target.value)} />{" "}
              <button onClick={async () => { if (await action("folder_rename", { old: dossier, new: renom })) { setDossier(renom); setRenom(null); } }}>Enregistrer</button>{" "}
              <button className="secondary" onClick={() => setRenom(null)}>Annuler</button>
            </>
          )}
        </p>
      )}
      {books && books.length === 0 && <p>Aucun livre sauvegardé pour l'instant. Fais une sauvegarde depuis « Ma liseuse ».</p>}
      {filtre === "seulement" && !connected && <div className="warn">Branche la liseuse pour savoir quels livres n'y sont plus.</div>}
      {shown.map((b) => editRel === b.rel ? (
        <div className="row livre" key={b.rel} style={{ display: "block" }}>
          <p><label className="soft">Titre</label><br /><input style={{ width: "100%" }} value={fTitre} onChange={(e) => setFTitre(e.target.value)} /></p>
          <p><label className="soft">Auteur</label><br /><input style={{ width: "100%" }} value={fAuteur} onChange={(e) => setFAuteur(e.target.value)} /></p>
          <p>
            <label className="soft">Dossier</label><br />
            <select value={fDossier} onChange={(e) => setFDossier(e.target.value)}>
              <option value="">Sans dossier</option>
              {dossiers.map((d) => <option key={d} value={d}>{d}</option>)}
            </select>
          </p>
          <p className="soft">Dans Reliure, le titre et l'auteur changent tout de suite. Pour un livre pas encore sur la liseuse, ils seront aussi écrits dans le livre à l'envoi, donc la Kobo les affichera. Pour un livre déjà sur la liseuse, rien ne change là-bas (tes notes ne risquent rien).</p>
          <button onClick={async () => { if (await action("library_set_book", { rel: b.rel, title: fTitre, author: fAuteur, folder: fDossier })) setEditRel(null); }}>Enregistrer</button>{" "}
          <button className="secondary" onClick={() => setEditRel(null)}>Annuler</button>
        </div>
      ) : supprRel === b.rel ? (
        <div className="row livre" key={b.rel} style={{ display: "block" }}>
          <p><strong>Supprimer « {b.title} » ?</strong></p>
          {b.on_kobo === true ? (
            <p className="soft">Le livre sera supprimé de ta liseuse et de Reliure. Ses notes et surlignages déjà sauvegardés restent dans tes sauvegardes. Sur la liseuse, ceux qui n'ont pas été sauvegardés sont perdus : fais une sauvegarde avant si tu n'es pas sûr.</p>
          ) : (
            <p className="soft">
              Le livre sera supprimé de Reliure. Tes notes sauvegardées restent dans tes sauvegardes.
              {b.on_kobo === null && " La liseuse n'est pas branchée : s'il y est encore, il reviendra à la prochaine sauvegarde."}
            </p>
          )}
          <button onClick={async () => { if (await action("library_delete", { rels: [b.rel], fromKobo: b.on_kobo === true })) { setSupprRel(null); setMsg(`« ${b.title} » supprimé.`); } }}>
            {b.on_kobo === true ? "Supprimer de la liseuse et de Reliure" : "Supprimer de Reliure"}
          </button>{" "}
          <button className="secondary" onClick={() => setSupprRel(null)}>Annuler</button>
        </div>
      ) : (
        <div className="row livre" key={b.rel}>
          {b.on_kobo === false && (
            <input type="checkbox" className="case" checked={choisis.has(b.rel)} onChange={() => toggle(b.rel)} />
          )}
          <div style={{ flex: 1 }}>
            <strong>{b.title}</strong>
            <div className="soft">{[b.author, b.folder].filter(Boolean).join(" · ") || b.rel}</div>
          </div>
          <div className="droite">
            <a className="lien" onClick={() => ouvrirEdition(b)}>Modifier</a>
            <a className="lien" onClick={() => setSupprRel(b.rel)}>Supprimer</a>
            {etat(b) && <span className="soft">{etat(b)}</span>}
            {b.notes > 0 && <span className="soft">{b.notes} note(s)</span>}
            {b.on_kobo === true && <span className="pill ok">Sur la liseuse</span>}
            {estNouveau(b) && <span className="pill ok">Nouveau</span>}
            {b.on_kobo === false && !estNouveau(b) && <span className="pill off">Sauvegardé seulement</span>}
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
