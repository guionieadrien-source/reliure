//! Bibliothèque et notes en lecture seule : tout vient du dossier de sauvegarde
//! (miroir des livres + notes de toutes les sauvegardes). Rien n'est écrit sur
//! la liseuse ; seul l'export Markdown écrit, dans `Documents/Reliure/notes`.

use crate::kobo;
use crate::restore::saved_bookmarks;
use serde::Serialize;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct LibBook {
    /// Chemin relatif, avec des « / » (identifiant stable du livre).
    pub rel: String,
    pub title: String,
    pub size: u64,
    /// `None` = liseuse non connectée (on ne sait pas).
    pub on_kobo: Option<bool>,
    pub notes: usize,
    /// État de lecture dans la Kobo : 0 = non lu, 1 = en cours, 2 = lu. `None` = inconnu.
    pub read_status: Option<i64>,
    pub percent: Option<i64>,
    pub author: Option<String>,
    pub folder: Option<String>,
    /// Date d'ajout dans Reliure (secondes Unix), pour les livres importés.
    pub added: Option<u64>,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct NoteItem {
    pub kind: String,
    pub text: String,
    pub annotation: String,
    pub date: String,
}

fn rel_string(p: &Path) -> String {
    p.components().map(|c| c.as_os_str().to_string_lossy().to_string()).collect::<Vec<_>>().join("/")
}

fn volume_id(rel: &str) -> String {
    format!("file:///mnt/onboard/{rel}")
}

fn stem(rel: &str) -> String {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    let name = name.strip_suffix(".kepub.epub").or_else(|| name.strip_suffix(".epub")).unwrap_or(name);
    Path::new(name).file_stem().map(|s| s.to_string_lossy().to_string()).filter(|_| name.contains('.') && !name.ends_with(".kepub")).unwrap_or_else(|| name.to_string())
}

/// État de lecture de chaque livre, lu dans la copie de la base de la DERNIÈRE sauvegarde.
/// Si les colonnes n'existent pas (autre firmware), on renvoie « inconnu » sans rien casser.
fn read_states(backup_root: &Path) -> HashMap<String, (i64, Option<i64>)> {
    let mut out = HashMap::new();
    let Some(last) = crate::backup::list_backups(backup_root).into_iter().next() else { return out };
    let db = backup_root.join(&last.folder).join("KoboReader.sqlite");
    let Ok(con) = rusqlite::Connection::open(&db) else { return out };
    let with_percent = con.prepare("SELECT ContentID, ReadStatus, ___PercentRead FROM content WHERE ContentType = 6");
    if let Ok(mut st) = with_percent {
        if let Ok(rows) = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<i64>>(1)?, r.get::<_, Option<i64>>(2)?))) {
            for (id, rs, pc) in rows.flatten() {
                out.insert(id, (rs.unwrap_or(0), pc));
            }
        }
    } else if let Ok(mut st) = con.prepare("SELECT ContentID, ReadStatus FROM content WHERE ContentType = 6") {
        if let Ok(rows) = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<i64>>(1)?))) {
            for (id, rs) in rows.flatten() {
                out.insert(id, (rs.unwrap_or(0), None));
            }
        }
    }
    out
}

pub fn list_library(backup_root: &Path, kobo_root: Option<&Path>) -> Vec<LibBook> {
    let (saved, titles) = saved_bookmarks(backup_root);
    let mut per_book: HashMap<String, usize> = HashMap::new();
    for r in &saved {
        if let Some(v) = r.get("VolumeID").and_then(|v| v.as_str()) {
            *per_book.entry(v.to_string()).or_default() += 1;
        }
    }
    let states = read_states(backup_root);
    let meta = crate::meta::load(backup_root);
    let mirror = backup_root.join("livres");
    let mut out: Vec<LibBook> = kobo::iter_books(&mirror)
        .into_iter()
        .map(|(rel, full)| {
            let rel_s = rel_string(&rel);
            let vol = volume_id(&rel_s);
            let bm = meta.books.get(&rel_s).cloned().unwrap_or_default();
            LibBook {
                title: bm.title.clone().or_else(|| titles.get(&vol).cloned().filter(|t| !t.trim().is_empty())).unwrap_or_else(|| stem(&rel_s)),
                author: bm.author.clone(),
                folder: bm.folder.clone(),
                added: bm.added,
                size: fs::metadata(&full).map(|m| m.len()).unwrap_or(0),
                on_kobo: kobo_root.map(|k| k.join(&rel).is_file()),
                notes: per_book.get(&vol).copied().unwrap_or(0),
                read_status: states.get(&vol).map(|x| x.0),
                percent: states.get(&vol).and_then(|x| x.1),
                rel: rel_s,
            }
        })
        .collect();
    out.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()));
    out
}

pub fn notes_for_book(backup_root: &Path, rel: &str) -> Vec<NoteItem> {
    let vol = volume_id(rel);
    let (saved, _) = saved_bookmarks(backup_root);
    let s = |r: &crate::restore::Row, k: &str| r.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
    let mut v: Vec<NoteItem> = saved
        .iter()
        .filter(|r| r.get("VolumeID").and_then(|x| x.as_str()) == Some(vol.as_str()))
        .map(|r| NoteItem { kind: s(r, "Type"), text: s(r, "Text"), annotation: s(r, "Annotation"), date: s(r, "DateCreated") })
        .collect();
    v.sort_by(|a, b| a.date.cmp(&b.date));
    v
}

fn safe_name(s: &str) -> String {
    let cleaned: String = s.chars().map(|c| if "/\\:*?\"<>|".contains(c) || c.is_control() { ' ' } else { c }).collect();
    let cleaned = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    cleaned.chars().take(80).collect::<String>().trim().to_string()
}

pub fn markdown_for(title: &str, notes: &[NoteItem]) -> String {
    let mut md = format!("# {title}\n\n");
    for n in notes {
        if n.kind == "dogear" {
            continue; // marque-page : rien à citer
        }
        if !n.text.trim().is_empty() {
            for line in n.text.trim().lines() {
                md.push_str(&format!("> {}\n", line.trim()));
            }
            md.push('\n');
        }
        if !n.annotation.trim().is_empty() {
            md.push_str(&format!("**Ma note :** {}\n\n", n.annotation.trim()));
        }
        if !n.date.is_empty() {
            md.push_str(&format!("*{}*\n\n", n.date.chars().take(10).collect::<String>()));
        }
        md.push_str("---\n\n");
    }
    md
}

/// Écrit `Documents/Reliure/notes/<titre>.md` et renvoie son chemin.
pub fn export_markdown(backup_root: &Path, rel: &str) -> Result<PathBuf, String> {
    let book = list_library(backup_root, None).into_iter().find(|b| b.rel == rel).ok_or("Livre introuvable dans la sauvegarde.")?;
    let notes = notes_for_book(backup_root, rel);
    if notes.is_empty() {
        return Err("Ce livre n'a ni note ni surlignage.".into());
    }
    let dir = backup_root.join("notes");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(format!("{}.md", safe_name(&book.title)));
    fs::write(&path, markdown_for(&book.title, &notes)).map_err(|e| e.to_string())?;
    Ok(path)
}

#[derive(Debug, Serialize, PartialEq)]
pub struct ImportReport {
    pub imported: Vec<String>,
    pub skipped: Vec<String>,
}

fn is_book(p: &Path) -> bool {
    p.extension()
        .and_then(|e| e.to_str())
        .map(|e| kobo::BOOK_EXT.contains(&e.to_lowercase().as_str()))
        .unwrap_or(false)
}

/// Nom libre dans `livres/` : si le nom existe déjà, on ajoute « (2) », « (3) »…
/// (jamais d'écrasement, règle 4).
fn free_name(dir: &Path, name: &str) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    let (stem, ext) = match name.rfind('.') {
        Some(i) => (&name[..i], &name[i..]),
        None => (name, ""),
    };
    let mut n = 2;
    loop {
        let p = dir.join(format!("{stem} ({n}){ext}"));
        if !p.exists() {
            return p;
        }
        n += 1;
    }
}

/// Ajoute des livres choisis par l'utilisatrice à la bibliothèque (miroir) sur l'ordinateur.
/// Ne touche pas à la liseuse. Les fichiers qui ne sont pas des livres sont ignorés.
pub fn import_books(backup_root: &Path, sources: &[PathBuf]) -> Result<ImportReport, String> {
    let dir = backup_root.join("livres");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut rep = ImportReport { imported: vec![], skipped: vec![] };
    for src in sources {
        let name = src.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        if !src.is_file() || !is_book(src) || name.starts_with('.') {
            rep.skipped.push(name);
            continue;
        }
        let dst = free_name(&dir, &name);
        fs::copy(src, &dst).map_err(|e| format!("Copie de {name} impossible : {e}"))?;
        rep.imported.push(dst.file_name().unwrap().to_string_lossy().to_string());
    }
    crate::meta::mark_added(backup_root, &rep.imported)?;
    Ok(rep)
}

/// Envoie sur la liseuse les livres choisis (identifiés par leur chemin relatif),
/// au même chemin, sans jamais remplacer un fichier existant.
pub fn send_books(kobo_root: &Path, backup_root: &Path, rels: &[String]) -> Result<usize, String> {
    let mirror = backup_root.join("livres");
    let meta = crate::meta::load(backup_root);
    let mut n = 0;
    for rel in rels {
        let rp = Path::new(rel);
        // Pas de chemin absolu ni de « .. » : on reste dans la bibliothèque.
        if rp.is_absolute() || rp.components().any(|c| matches!(c, std::path::Component::ParentDir)) {
            return Err(format!("Chemin refusé : {rel}"));
        }
        let src = mirror.join(rp);
        let dst = kobo_root.join(rp);
        if !src.is_file() || dst.exists() {
            continue;
        }
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        // Titre/auteur choisis dans Reliure : écrits dans la copie envoyée (jamais dans la sauvegarde).
        let bm = meta.books.get(rel.as_str());
        let t = bm.and_then(|b| b.title.as_deref());
        let a = bm.and_then(|b| b.author.as_deref());
        let is_epub = rp.extension().map(|e| e.eq_ignore_ascii_case("epub")).unwrap_or(false);
        if is_epub && (t.is_some() || a.is_some()) {
            if crate::epub::rewrite(&src, &dst, t, a).is_err() {
                let _ = fs::remove_file(&dst);
                fs::copy(&src, &dst).map_err(|e| format!("Copie de {rel} impossible : {e}"))?;
            }
        } else {
            fs::copy(&src, &dst).map_err(|e| format!("Copie de {rel} impossible : {e}"))?;
        }
        n += 1;
    }
    Ok(n)
}

/// Supprime des livres de la bibliothèque de Reliure (copie sauvegardée) et, si demandé, de la liseuse.
/// Les notes déjà sauvegardées ne sont jamais touchées. Renvoie le nombre de livres supprimés de Reliure.
pub fn delete_books(kobo_root: Option<&Path>, backup_root: &Path, rels: &[String], from_kobo: bool) -> Result<usize, String> {
    if from_kobo && kobo_root.is_none() {
        return Err("Branche la liseuse (touche « Se connecter ») pour supprimer aussi dessus.".into());
    }
    let mirror = backup_root.join("livres");
    let mut meta = crate::meta::load(backup_root);
    let mut n = 0;
    for rel in rels {
        let rp = Path::new(rel);
        if rp.is_absolute() || rp.components().any(|c| matches!(c, std::path::Component::ParentDir)) {
            return Err(format!("Chemin refusé : {rel}"));
        }
        if from_kobo {
            if let Some(k) = kobo_root {
                let f = k.join(rp);
                if f.is_file() {
                    fs::remove_file(&f).map_err(|e| format!("Suppression sur la liseuse impossible ({rel}) : {e}"))?;
                }
            }
        }
        let m = mirror.join(rp);
        if m.is_file() {
            fs::remove_file(&m).map_err(|e| format!("Suppression de {rel} impossible : {e}"))?;
            n += 1;
            // nettoie les sous-dossiers devenus vides (sans jamais toucher au dossier « livres » lui-même)
            let mut dir = m.parent().map(Path::to_path_buf);
            while let Some(d) = dir {
                if d == mirror || !d.starts_with(&mirror) || fs::remove_dir(&d).is_err() {
                    break;
                }
                dir = d.parent().map(Path::to_path_buf);
            }
        }
        meta.books.remove(rel.as_str());
    }
    crate::meta::save_all(backup_root, &meta)?;
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backup;
    use rusqlite::Connection;
    use tempfile::tempdir;

    fn fake_kobo(dir: &Path) {
        fs::create_dir_all(dir.join(".kobo")).unwrap();
        let con = Connection::open(dir.join(kobo::DB_RELATIVE)).unwrap();
        con.execute_batch(
            "CREATE TABLE content (ContentID TEXT, ContentType TEXT, Title TEXT, ReadStatus INTEGER, ___PercentRead INTEGER);
             CREATE TABLE Bookmark (BookmarkID TEXT, VolumeID TEXT, ContentID TEXT, Text TEXT, Annotation TEXT, DateCreated TEXT, Type TEXT);
             INSERT INTO content VALUES ('file:///mnt/onboard/a.epub','6','Le Livre A',1,42);
             INSERT INTO Bookmark VALUES ('n1','file:///mnt/onboard/a.epub','c','Un beau passage','','2026-11-02T10:00:00Z','highlight');
             INSERT INTO Bookmark VALUES ('n2','file:///mnt/onboard/a.epub','c','Autre passage','Ma réflexion','2026-11-03T10:00:00Z','note');
             INSERT INTO Bookmark VALUES ('n3','file:///mnt/onboard/a.epub','c','','','2026-11-04T10:00:00Z','dogear');",
        )
        .unwrap();
        fs::write(dir.join("a.epub"), b"livre a").unwrap();
        fs::create_dir_all(dir.join("Dossier")).unwrap();
        fs::write(dir.join("Dossier/Sans titre connu, & co.epub"), b"livre b").unwrap();
    }

    #[test]
    fn liste_les_livres_avec_etat_et_notes() {
        let t = tempdir().unwrap();
        let (k, b, tmp) = (t.path().join("K"), t.path().join("R"), t.path().join("tmp"));
        fake_kobo(&k);
        backup::run_backup(&k, &b, &tmp).unwrap();
        let lib = list_library(&b, Some(&k));
        assert_eq!(lib.len(), 2);
        let a = lib.iter().find(|x| x.rel == "a.epub").unwrap();
        assert_eq!((a.title.as_str(), a.notes, a.on_kobo), ("Le Livre A", 3, Some(true)));
        assert_eq!((a.read_status, a.percent), (Some(1), Some(42))); // en cours, 42 %
        let c0 = lib.iter().find(|x| x.rel.starts_with("Dossier/")).unwrap();
        assert_eq!(c0.read_status, None); // livre inconnu de la base : état inconnu
        let c = lib.iter().find(|x| x.rel.starts_with("Dossier/")).unwrap();
        assert_eq!(c.title, "Sans titre connu, & co"); // repli sur le nom du fichier
        // Livre supprimé de la liseuse : « sauvegardé seulement »
        fs::remove_file(k.join("a.epub")).unwrap();
        assert_eq!(list_library(&b, Some(&k)).iter().find(|x| x.rel == "a.epub").unwrap().on_kobo, Some(false));
        // Liseuse absente : on ne prétend rien
        assert_eq!(list_library(&b, None)[0].on_kobo, None);
    }

    #[test]
    fn export_markdown_lisible() {
        let t = tempdir().unwrap();
        let (k, b, tmp) = (t.path().join("K"), t.path().join("R"), t.path().join("tmp"));
        fake_kobo(&k);
        backup::run_backup(&k, &b, &tmp).unwrap();
        let p = export_markdown(&b, "a.epub").unwrap();
        let md = fs::read_to_string(p).unwrap();
        assert!(md.starts_with("# Le Livre A"));
        assert!(md.contains("> Un beau passage"));
        assert!(md.contains("**Ma note :** Ma réflexion"));
        assert!(!md.contains("dogear"));
        assert!(export_markdown(&b, "Dossier/Sans titre connu, & co.epub").is_err()); // pas de notes
    }
    #[test]
    fn import_puis_envoi_sans_ecrasement() {
        let t = tempdir().unwrap();
        let (k, b) = (t.path().join("K"), t.path().join("R"));
        fs::create_dir_all(&k).unwrap();
        let src = t.path().join("Téléchargements");
        fs::create_dir_all(&src).unwrap();
        fs::write(src.join("Nouveau, livre & co.epub"), b"nouveau").unwrap();
        fs::write(src.join("notes.docx"), b"pas un livre").unwrap();
        let rep = import_books(&b, &[src.join("Nouveau, livre & co.epub"), src.join("notes.docx")]).unwrap();
        assert_eq!(rep.imported, vec!["Nouveau, livre & co.epub".to_string()]);
        assert_eq!(rep.skipped, vec!["notes.docx".to_string()]);
        // Même nom : jamais d'écrasement
        let rep2 = import_books(&b, &[src.join("Nouveau, livre & co.epub")]).unwrap();
        assert_eq!(rep2.imported, vec!["Nouveau, livre & co (2).epub".to_string()]);
        // Envoi sur la liseuse
        assert_eq!(send_books(&k, &b, &["Nouveau, livre & co.epub".to_string()]).unwrap(), 1);
        assert_eq!(fs::read(k.join("Nouveau, livre & co.epub")).unwrap(), b"nouveau");
        // Rejouer ne remplace rien
        fs::write(k.join("Nouveau, livre & co.epub"), b"modifie sur la liseuse").unwrap();
        assert_eq!(send_books(&k, &b, &["Nouveau, livre & co.epub".to_string()]).unwrap(), 0);
        assert_eq!(fs::read(k.join("Nouveau, livre & co.epub")).unwrap(), b"modifie sur la liseuse");
        // Chemin dangereux refusé
        assert!(send_books(&k, &b, &["../evil.epub".to_string()]).is_err());
    }

    #[test]
    fn suppression_reliure_et_liseuse() {
        let d = tempdir().unwrap();
        let (kobo, bk) = (d.path().join("k"), d.path().join("b"));
        fs::create_dir_all(kobo.join("Doss")).unwrap();
        fs::create_dir_all(bk.join("livres/Doss")).unwrap();
        fs::write(kobo.join("Doss/x.epub"), b"x").unwrap();
        fs::write(bk.join("livres/Doss/x.epub"), b"x").unwrap();
        fs::write(kobo.join("y.epub"), b"y").unwrap();
        fs::write(bk.join("livres/y.epub"), b"y").unwrap();
        // Reliure seulement : la liseuse garde le livre
        assert_eq!(delete_books(Some(&kobo), &bk, &["y.epub".into()], false).unwrap(), 1);
        assert!(kobo.join("y.epub").is_file() && !bk.join("livres/y.epub").exists());
        // Reliure + liseuse, sous-dossier vide nettoyé
        assert_eq!(delete_books(Some(&kobo), &bk, &["Doss/x.epub".into()], true).unwrap(), 1);
        assert!(!kobo.join("Doss/x.epub").exists() && !bk.join("livres/Doss").exists() && bk.join("livres").is_dir());
        // sans liseuse : refusé ; chemin dangereux : refusé
        assert!(delete_books(None, &bk, &["z.epub".into()], true).is_err());
        assert!(delete_books(Some(&kobo), &bk, &["../k/y.epub".into()], false).is_err());
        assert!(kobo.join("y.epub").is_file());
    }
}
