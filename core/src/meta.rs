//! Classement de la bibliothèque propre à Reliure : dossiers, titre et auteur affichés.
//! Tout vit dans `bibliotheque.json` (dossier de sauvegarde). Rien n'est écrit sur la Kobo
//! et aucun fichier de livre n'est renommé ni déplacé (ça ferait perdre les notes).

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

#[derive(Debug, Default, Serialize, Deserialize, Clone, PartialEq)]
pub struct BookMeta {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    /// Date d'ajout (secondes Unix) pour les livres importés dans Reliure : sert à les mettre en avant.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub added: Option<u64>,
}

#[derive(Debug, Default, Serialize, Deserialize, Clone, PartialEq)]
pub struct LibMeta {
    #[serde(default)]
    pub folders: Vec<String>,
    #[serde(default)]
    pub books: BTreeMap<String, BookMeta>,
}

const FILE: &str = "bibliotheque.json";

fn clean(s: &str) -> Option<String> {
    let t = s.trim();
    if t.is_empty() { None } else { Some(t.to_string()) }
}

pub fn load(backup_root: &Path) -> LibMeta {
    fs::read_to_string(backup_root.join(FILE))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_all(backup_root: &Path, m: &LibMeta) -> Result<(), String> {
    save(backup_root, m)
}

fn save(backup_root: &Path, m: &LibMeta) -> Result<(), String> {
    fs::create_dir_all(backup_root).map_err(|e| e.to_string())?;
    let json = serde_json::to_string_pretty(m).map_err(|e| e.to_string())?;
    fs::write(backup_root.join(FILE), json).map_err(|e| e.to_string())
}

pub fn folders(backup_root: &Path) -> Vec<String> {
    let mut f = load(backup_root).folders;
    f.sort_by_key(|x| x.to_lowercase());
    f
}

pub fn set_book(backup_root: &Path, rel: &str, title: &str, author: &str, folder: &str) -> Result<(), String> {
    let mut m = load(backup_root);
    let folder = clean(folder);
    if let Some(f) = &folder {
        if !m.folders.contains(f) {
            return Err("Ce dossier n'existe pas.".into());
        }
    }
    let added = m.books.get(rel).and_then(|b| b.added);
    let bm = BookMeta { title: clean(title), author: clean(author), folder, added };
    if bm == BookMeta::default() {
        m.books.remove(rel);
    } else {
        m.books.insert(rel.to_string(), bm);
    }
    save(backup_root, &m)
}

/// Note les livres qui viennent d'être importés (pour les mettre en avant dans la Bibliothèque).
pub fn mark_added(backup_root: &Path, rels: &[String]) -> Result<(), String> {
    let mut m = load(backup_root);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    for r in rels {
        m.books.entry(r.clone()).or_default().added = Some(now);
    }
    save(backup_root, &m)
}

pub fn create_folder(backup_root: &Path, name: &str) -> Result<(), String> {
    let name = clean(name).ok_or("Donne un nom au dossier.")?;
    let mut m = load(backup_root);
    if m.folders.iter().any(|f| f.to_lowercase() == name.to_lowercase()) {
        return Err("Ce dossier existe déjà.".into());
    }
    m.folders.push(name);
    save(backup_root, &m)
}

pub fn rename_folder(backup_root: &Path, old: &str, new: &str) -> Result<(), String> {
    let new = clean(new).ok_or("Donne un nom au dossier.")?;
    let mut m = load(backup_root);
    if !m.folders.iter().any(|f| f == old) {
        return Err("Ce dossier n'existe plus.".into());
    }
    if new != old && m.folders.iter().any(|f| f.to_lowercase() == new.to_lowercase()) {
        return Err("Ce dossier existe déjà.".into());
    }
    for f in m.folders.iter_mut() {
        if f == old { *f = new.clone(); }
    }
    for b in m.books.values_mut() {
        if b.folder.as_deref() == Some(old) { b.folder = Some(new.clone()); }
    }
    save(backup_root, &m)
}

/// Supprime le dossier ; ses livres repassent « sans dossier » (aucun livre n'est supprimé).
pub fn delete_folder(backup_root: &Path, name: &str) -> Result<(), String> {
    let mut m = load(backup_root);
    m.folders.retain(|f| f != name);
    for b in m.books.values_mut() {
        if b.folder.as_deref() == Some(name) { b.folder = None; }
    }
    m.books.retain(|_, b| *b != BookMeta::default());
    save(backup_root, &m)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dossiers_et_titres() {
        let d = tempfile::tempdir().unwrap();
        let r = d.path();
        create_folder(r, "Romans").unwrap();
        assert!(create_folder(r, "romans").is_err());
        assert!(set_book(r, "a.epub", "", "", "Inconnu").is_err());
        set_book(r, "a.epub", " Mon titre ", "Moi", "Romans").unwrap();
        let m = load(r);
        assert_eq!(m.books["a.epub"].title.as_deref(), Some("Mon titre"));
        rename_folder(r, "Romans", "Fictions").unwrap();
        assert_eq!(load(r).books["a.epub"].folder.as_deref(), Some("Fictions"));
        delete_folder(r, "Fictions").unwrap();
        let m = load(r);
        assert!(m.folders.is_empty());
        assert_eq!(m.books["a.epub"].folder, None);
        mark_added(r, &["a.epub".to_string()]).unwrap();
        set_book(r, "a.epub", "", "", "").unwrap();
        assert!(load(r).books["a.epub"].added.is_some()); // la date d'ajout survit aux modifications
        delete_folder(r, "Inconnu").unwrap();
    }
}
