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

pub fn list_library(backup_root: &Path, kobo_root: Option<&Path>) -> Vec<LibBook> {
    let (saved, titles) = saved_bookmarks(backup_root);
    let mut per_book: HashMap<String, usize> = HashMap::new();
    for r in &saved {
        if let Some(v) = r.get("VolumeID").and_then(|v| v.as_str()) {
            *per_book.entry(v.to_string()).or_default() += 1;
        }
    }
    let mirror = backup_root.join("livres");
    let mut out: Vec<LibBook> = kobo::iter_books(&mirror)
        .into_iter()
        .map(|(rel, full)| {
            let rel_s = rel_string(&rel);
            let vol = volume_id(&rel_s);
            LibBook {
                title: titles.get(&vol).cloned().filter(|t| !t.trim().is_empty()).unwrap_or_else(|| stem(&rel_s)),
                size: fs::metadata(&full).map(|m| m.len()).unwrap_or(0),
                on_kobo: kobo_root.map(|k| k.join(&rel).is_file()),
                notes: per_book.get(&vol).copied().unwrap_or(0),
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
            "CREATE TABLE content (ContentID TEXT, ContentType TEXT, Title TEXT);
             CREATE TABLE Bookmark (BookmarkID TEXT, VolumeID TEXT, ContentID TEXT, Text TEXT, Annotation TEXT, DateCreated TEXT, Type TEXT);
             INSERT INTO content VALUES ('file:///mnt/onboard/a.epub','6','Le Livre A');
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
}
