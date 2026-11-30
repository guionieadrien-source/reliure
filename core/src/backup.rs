//! Sauvegarde : la liseuse n'est que LUE. Tout est écrit dans le dossier de
//! sauvegarde sur l'ordinateur. Règle 4 : une sauvegarde par date, jamais
//! écrasée ; le miroir des livres n'est jamais purgé.

use crate::kobo::{self, DB_RELATIVE};
use base64::Engine;
use rusqlite::{types::ValueRef, Connection};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct BackupSummary {
    pub folder: String,
    pub date: String,
    pub books_on_kobo: i64,
    pub books_copied: i64,
    pub notes: i64,
    pub highlights: i64,
    pub bookmarks_total: i64,
    pub new_bookmarks: i64,
}

/// Dossier par défaut : Documents/Reliure.
pub fn default_backup_root() -> PathBuf {
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    home.join("Documents").join("Reliure")
}

fn journal(backup_root: &Path, line: &str) {
    let stamp = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(backup_root.join("journal.txt")) {
        let _ = writeln!(f, "[{stamp}] {line}");
    }
}

fn value_to_json(v: ValueRef) -> Value {
    match v {
        ValueRef::Null => Value::Null,
        ValueRef::Integer(i) => json!(i),
        ValueRef::Real(f) => json!(f),
        ValueRef::Text(t) => json!(String::from_utf8_lossy(t)),
        ValueRef::Blob(b) => json!({ "__b64__": base64::engine::general_purpose::STANDARD.encode(b) }),
    }
}

fn export_table(con: &Connection, sql: &str) -> Result<Vec<Map<String, Value>>, String> {
    let mut stmt = con.prepare(sql).map_err(|e| e.to_string())?;
    let names: Vec<String> = stmt.column_names().iter().map(|s| s.to_string()).collect();
    let rows = stmt
        .query_map([], |r| {
            let mut m = Map::new();
            for (i, n) in names.iter().enumerate() {
                m.insert(n.clone(), value_to_json(r.get_ref(i)?));
            }
            Ok(m)
        })
        .map_err(|e| e.to_string())?
        .filter_map(|r| r.ok())
        .collect();
    Ok(rows)
}

fn unique_folder(backup_root: &Path, stamp: &str) -> PathBuf {
    let mut p = backup_root.join(stamp);
    let mut n = 2;
    while p.exists() {
        p = backup_root.join(format!("{stamp}_{n}"));
        n += 1;
    }
    p
}

/// Lit les ids de notes de la sauvegarde la plus récente (pour compter les nouvelles).
fn previous_ids(backup_root: &Path) -> std::collections::HashSet<String> {
    let mut set = std::collections::HashSet::new();
    if let Some(last) = list_backups(backup_root).first() {
        if let Ok(txt) = fs::read_to_string(backup_root.join(&last.folder).join("bookmarks.json")) {
            if let Ok(Value::Array(rows)) = serde_json::from_str::<Value>(&txt) {
                for r in rows {
                    if let Some(id) = r.get("BookmarkID").and_then(|v| v.as_str()) {
                        set.insert(id.to_string());
                    }
                }
            }
        }
    }
    set
}

/// Sauvegarde complète. Ne modifie RIEN sur la liseuse.
pub fn run_backup(kobo_root: &Path, backup_root: &Path, tmp_dir: &Path) -> Result<BackupSummary, String> {
    fs::create_dir_all(backup_root).map_err(|e| format!("Dossier de sauvegarde inaccessible : {e}"))?;
    let stamp = chrono::Local::now().format("%Y-%m-%d_%H%M").to_string();
    let seen = previous_ids(backup_root);
    let dest = unique_folder(backup_root, &stamp);
    fs::create_dir_all(&dest).map_err(|e| e.to_string())?;

    // 1. Copie de la base de la liseuse (copie du contenu seul).
    let copy = kobo::copy_db_to_temp(kobo_root, tmp_dir)?;
    fs::copy(&copy, dest.join("KoboReader.sqlite")).map_err(|e| e.to_string())?;
    for suffix in ["-wal", "-shm"] {
        let s = PathBuf::from(format!("{}{}", copy.display(), suffix));
        if s.is_file() {
            let _ = fs::copy(&s, dest.join(format!("KoboReader.sqlite{suffix}")));
        }
    }

    // 2. Export des notes et de la liste des livres.
    let con = Connection::open(dest.join("KoboReader.sqlite")).map_err(|e| format!("Base illisible : {e}"))?;
    let bookmarks = export_table(&con, "SELECT * FROM Bookmark")
        .map_err(|e| format!("Table des notes illisible : {e}"))?;
    let titles = export_table(&con, "SELECT ContentID, Title FROM content WHERE ContentType = 6").unwrap_or_default();
    let mut livres = Map::new();
    for t in &titles {
        if let (Some(Value::String(id)), Some(title)) = (t.get("ContentID"), t.get("Title")) {
            livres.insert(id.clone(), title.clone());
        }
    }
    drop(con);
    fs::write(dest.join("bookmarks.json"), serde_json::to_string_pretty(&bookmarks).unwrap())
        .map_err(|e| e.to_string())?;
    fs::write(dest.join("livres.json"), serde_json::to_string_pretty(&livres).unwrap())
        .map_err(|e| e.to_string())?;

    // 3. Miroir des livres : on ne copie que les nouveaux ou modifiés (même taille = déjà fait).
    let mirror = backup_root.join("livres");
    let mut on_kobo = 0;
    let mut copied = 0;
    for (rel, full) in kobo::iter_books(kobo_root) {
        on_kobo += 1;
        let dst = mirror.join(&rel);
        let same = fs::metadata(&dst).map(|m| m.len()).ok() == fs::metadata(&full).map(|m| m.len()).ok();
        if dst.is_file() && same {
            continue;
        }
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        fs::copy(&full, &dst).map_err(|e| format!("Copie de {} impossible : {e}", rel.display()))?;
        copied += 1;
    }

    let count_type = |t: &str| bookmarks.iter().filter(|b| b.get("Type").and_then(|v| v.as_str()) == Some(t)).count() as i64;
    let new_bookmarks = bookmarks
        .iter()
        .filter(|b| !b.get("BookmarkID").and_then(|v| v.as_str()).map(|id| seen.contains(id)).unwrap_or(false))
        .count() as i64;
    let summary = BackupSummary {
        folder: dest.file_name().unwrap().to_string_lossy().to_string(),
        date: chrono::Local::now().format("%Y-%m-%d %H:%M").to_string(),
        books_on_kobo: on_kobo,
        books_copied: copied,
        notes: count_type("note"),
        highlights: count_type("highlight"),
        bookmarks_total: bookmarks.len() as i64,
        new_bookmarks,
    };
    fs::write(dest.join("resume.json"), serde_json::to_string_pretty(&summary).unwrap()).map_err(|e| e.to_string())?;
    journal(
        backup_root,
        &format!(
            "Sauvegarde {} : {} livres sur la liseuse ({} copiés), {} notes et surlignages ({} nouveaux)",
            summary.folder, on_kobo, copied, summary.bookmarks_total, new_bookmarks
        ),
    );
    let _ = DB_RELATIVE;
    Ok(summary)
}

/// Historique : une entrée par sauvegarde, la plus récente d'abord.
pub fn list_backups(backup_root: &Path) -> Vec<BackupSummary> {
    let mut v: Vec<BackupSummary> = fs::read_dir(backup_root)
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .filter_map(|e| fs::read_to_string(e.path().join("resume.json")).ok())
                .filter_map(|t| serde_json::from_str(&t).ok())
                .collect()
        })
        .unwrap_or_default();
    v.sort_by(|a, b| b.folder.cmp(&a.folder));
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    fn fake_kobo(dir: &Path) {
        fs::create_dir_all(dir.join(".kobo")).unwrap();
        let con = Connection::open(dir.join(DB_RELATIVE)).unwrap();
        con.execute_batch(
            "CREATE TABLE content (ContentID TEXT, ContentType TEXT, Title TEXT);
             CREATE TABLE Bookmark (BookmarkID TEXT, VolumeID TEXT, ContentID TEXT, Text TEXT, Annotation TEXT, DateCreated TEXT, Type TEXT, ExtraAnnotationData BLOB);
             INSERT INTO content VALUES ('file:///mnt/onboard/a.epub','6','Livre A');
             INSERT INTO Bookmark VALUES ('n1','file:///mnt/onboard/a.epub','c','Un passage','', 'd','highlight', x'0102');
             INSERT INTO Bookmark VALUES ('n2','file:///mnt/onboard/a.epub','c','Un autre','Ma note','d','note', NULL);",
        )
        .unwrap();
        fs::write(dir.join("a.epub"), b"livre a").unwrap();
        fs::create_dir_all(dir.join("Dossier")).unwrap();
        fs::write(dir.join("Dossier/b, c & d.kepub.epub"), b"livre b").unwrap();
        fs::write(dir.join("._a.epub"), b"parasite").unwrap();
    }

    #[test]
    fn sauvegarde_complete_sans_toucher_la_liseuse() {
        let t = tempdir().unwrap();
        let k = t.path().join("KOBO");
        let b = t.path().join("Reliure");
        fake_kobo(&k);
        let avant = fs::read(k.join(DB_RELATIVE)).unwrap();
        let s = run_backup(&k, &b, &t.path().join("tmp")).unwrap();
        assert_eq!(s.books_on_kobo, 2);
        assert_eq!(s.books_copied, 2);
        assert_eq!((s.highlights, s.notes, s.bookmarks_total), (1, 1, 2));
        assert!(b.join("livres/a.epub").is_file());
        assert!(b.join("livres/Dossier/b, c & d.kepub.epub").is_file()); // nom compliqué (scénario 5)
        assert!(!b.join("livres/._a.epub").exists());
        let dossier = b.join(&s.folder);
        assert!(dossier.join("KoboReader.sqlite").is_file());
        let json: Value = serde_json::from_str(&fs::read_to_string(dossier.join("bookmarks.json")).unwrap()).unwrap();
        assert_eq!(json[0]["ExtraAnnotationData"]["__b64__"], "AQI="); // binaire en base64
        // Règle 1
        assert_eq!(avant, fs::read(k.join(DB_RELATIVE)).unwrap());
    }

    #[test]
    fn deuxieme_sauvegarde_ne_recopie_rien_et_garde_l_historique() {
        let t = tempdir().unwrap();
        let k = t.path().join("KOBO");
        let b = t.path().join("Reliure");
        fake_kobo(&k);
        let s1 = run_backup(&k, &b, &t.path().join("tmp")).unwrap();
        let s2 = run_backup(&k, &b, &t.path().join("tmp")).unwrap();
        // Scénario 6
        assert_eq!(s2.books_copied, 0);
        assert_eq!(s2.new_bookmarks, 0);
        assert_ne!(s1.folder, s2.folder); // règle 4 : jamais écrasée
        assert_eq!(list_backups(&b).len(), 2);
        assert!(b.join("journal.txt").is_file());
    }

    #[test]
    fn un_livre_supprime_de_la_liseuse_reste_dans_la_sauvegarde() {
        let t = tempdir().unwrap();
        let k = t.path().join("KOBO");
        let b = t.path().join("Reliure");
        fake_kobo(&k);
        run_backup(&k, &b, &t.path().join("tmp")).unwrap();
        fs::remove_file(k.join("a.epub")).unwrap();
        run_backup(&k, &b, &t.path().join("tmp")).unwrap();
        assert!(b.join("livres/a.epub").is_file()); // règle 4 : miroir jamais purgé
    }
}
