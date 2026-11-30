//! Restauration sur une liseuse (règles 2, 3, 5, 6). Toute fonction `plan_*`
//! est une SIMULATION : elle n'écrit rien. Seules `apply_*` écrivent.
//!
//! Deux temps, car la Kobo efface les notes d'un livre supprimé :
//! 1. remettre les livres, éjecter, rebrancher (la liseuse les réimporte) ;
//! 2. remettre les notes.

use crate::backup;
use crate::kobo::{self, DB_RELATIVE};
use base64::Engine;
use rusqlite::{types::Value as SqlValue, Connection};
use serde::Serialize;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

// ───────────── Livres ─────────────

#[derive(Debug, Serialize, PartialEq)]
pub struct BooksPlan {
    pub in_backup: usize,
    pub already_on_kobo: usize,
    pub to_restore: Vec<String>,
}

fn mirror_books(backup_root: &Path) -> Vec<(PathBuf, PathBuf)> {
    kobo::iter_books(&backup_root.join("livres"))
}

pub fn plan_books(kobo_root: &Path, backup_root: &Path) -> BooksPlan {
    let all = mirror_books(backup_root);
    let missing: Vec<String> = all
        .iter()
        .filter(|(rel, _)| !kobo_root.join(rel).is_file())
        .map(|(rel, _)| rel.display().to_string())
        .collect();
    BooksPlan { in_backup: all.len(), already_on_kobo: all.len() - missing.len(), to_restore: missing }
}

/// Remet sur la liseuse les livres manquants, au MÊME chemin relatif.
/// Ne remplace jamais un fichier existant. Copie du contenu seul.
pub fn apply_books(kobo_root: &Path, backup_root: &Path) -> Result<usize, String> {
    let mut n = 0;
    for (rel, src) in mirror_books(backup_root) {
        let dst = kobo_root.join(&rel);
        if dst.is_file() {
            continue;
        }
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        fs::copy(&src, &dst).map_err(|e| format!("Copie de {} impossible : {e}", rel.display()))?;
        n += 1;
    }
    journal(backup_root, &format!("Restauration des livres : {n} livre(s) remis sur la liseuse"));
    Ok(n)
}

// ───────────── Notes ─────────────

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct NotePreview {
    pub book: String,
    pub kind: String,
    pub text: String,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct NotesPlan {
    pub in_backup: usize,
    pub already_on_kobo: usize,
    pub to_restore: Vec<NotePreview>,
    /// Notes dont le livre n'est pas (encore) sur la liseuse : on ne les touche pas.
    pub impossible: usize,
    pub impossible_books: Vec<String>,
    pub schema_ok: bool,
    pub schema_problem: Option<String>,
}

pub(crate) type Row = serde_json::Map<String, Value>;

/// Toutes les notes de TOUTES les sauvegardes, dédoublonnées par BookmarkID
/// (la plus récente l'emporte). Ainsi une sauvegarde faite après une perte
/// n'efface pas ce que les précédentes avaient gardé (règle 4).
pub(crate) fn saved_bookmarks(backup_root: &Path) -> (Vec<Row>, HashMap<String, String>) {
    let mut folders: Vec<String> = backup::list_backups(backup_root).into_iter().map(|b| b.folder).collect();
    folders.sort(); // anciennes d'abord : les récentes écrasent
    let mut by_id: HashMap<String, Row> = HashMap::new();
    let mut order: Vec<String> = Vec::new();
    let mut titles: HashMap<String, String> = HashMap::new();
    for f in folders {
        let dir = backup_root.join(&f);
        if let Ok(txt) = fs::read_to_string(dir.join("bookmarks.json")) {
            if let Ok(Value::Array(rows)) = serde_json::from_str::<Value>(&txt) {
                for r in rows {
                    if let Value::Object(m) = r {
                        if let Some(id) = m.get("BookmarkID").and_then(|v| v.as_str()) {
                            if !by_id.contains_key(id) {
                                order.push(id.to_string());
                            }
                            by_id.insert(id.to_string(), m);
                        }
                    }
                }
            }
        }
        if let Ok(txt) = fs::read_to_string(dir.join("livres.json")) {
            if let Ok(Value::Object(m)) = serde_json::from_str::<Value>(&txt) {
                for (k, v) in m {
                    if let Some(t) = v.as_str() {
                        titles.insert(k, t.to_string());
                    }
                }
            }
        }
    }
    let rows = order.into_iter().filter_map(|id| by_id.remove(&id)).collect();
    (rows, titles)
}

fn book_label(volume: &str, titles: &HashMap<String, String>) -> String {
    titles
        .get(volume)
        .cloned()
        .unwrap_or_else(|| volume.rsplit('/').next().unwrap_or(volume).to_string())
}

fn truncate(s: &str, n: usize) -> String {
    let s = s.trim();
    if s.chars().count() <= n {
        s.to_string()
    } else {
        format!("{}…", s.chars().take(n).collect::<String>())
    }
}

pub fn plan_notes(kobo_root: &Path, backup_root: &Path, tmp_dir: &Path) -> Result<NotesPlan, String> {
    let copy = kobo::copy_db_to_temp(kobo_root, tmp_dir)?;
    let con = Connection::open(&copy).map_err(|e| format!("Base illisible : {e}"))?;
    let schema = kobo::check_schema(&con);
    let (saved, titles) = saved_bookmarks(backup_root);
    let have: HashSet<String> = if schema.is_ok() {
        let mut st = con.prepare("SELECT BookmarkID FROM Bookmark").map_err(|e| e.to_string())?;
        let v = st.query_map([], |r| r.get::<_, String>(0)).map_err(|e| e.to_string())?.filter_map(|r| r.ok()).collect();
        v
    } else {
        HashSet::new()
    };
    let books: HashSet<String> = if schema.is_ok() {
        let mut st = con.prepare("SELECT ContentID FROM content").map_err(|e| e.to_string())?;
        let v = st.query_map([], |r| r.get::<_, String>(0)).map_err(|e| e.to_string())?.filter_map(|r| r.ok()).collect();
        v
    } else {
        HashSet::new()
    };
    let mut to_restore = Vec::new();
    let mut already = 0;
    let mut impossible = 0;
    let mut imp_books: Vec<String> = Vec::new();
    for r in &saved {
        let id = r.get("BookmarkID").and_then(|v| v.as_str()).unwrap_or("");
        if have.contains(id) {
            already += 1;
            continue;
        }
        let vol = r.get("VolumeID").and_then(|v| v.as_str()).unwrap_or("");
        let label = book_label(vol, &titles);
        if !books.contains(vol) {
            impossible += 1;
            if !imp_books.contains(&label) {
                imp_books.push(label);
            }
            continue;
        }
        let text = r.get("Annotation").and_then(|v| v.as_str()).filter(|s| !s.trim().is_empty())
            .or_else(|| r.get("Text").and_then(|v| v.as_str()))
            .unwrap_or("");
        to_restore.push(NotePreview {
            book: label,
            kind: r.get("Type").and_then(|v| v.as_str()).unwrap_or("").to_string(),
            text: truncate(text, 160),
        });
    }
    Ok(NotesPlan {
        in_backup: saved.len(),
        already_on_kobo: already,
        to_restore,
        impossible,
        impossible_books: imp_books,
        schema_ok: schema.is_ok(),
        schema_problem: schema.err(),
    })
}

fn json_to_sql(v: &Value) -> SqlValue {
    match v {
        Value::Null => SqlValue::Null,
        Value::Bool(b) => SqlValue::Integer(*b as i64),
        Value::Number(n) => n.as_i64().map(SqlValue::Integer).unwrap_or_else(|| SqlValue::Real(n.as_f64().unwrap_or(0.0))),
        Value::String(s) => SqlValue::Text(s.clone()),
        Value::Object(m) => match m.get("__b64__").and_then(|x| x.as_str()) {
            Some(b) => SqlValue::Blob(base64::engine::general_purpose::STANDARD.decode(b).unwrap_or_default()),
            None => SqlValue::Null,
        },
        Value::Array(_) => SqlValue::Null,
    }
}

/// Remet les notes manquantes. Refuse si la structure de la base est inconnue.
/// Écrit une copie de sécurité de la base actuelle DANS le dossier de sauvegarde
/// (jamais sur la liseuse) avant toute modification.
pub fn apply_notes(kobo_root: &Path, backup_root: &Path, tmp_dir: &Path) -> Result<usize, String> {
    let plan = plan_notes(kobo_root, backup_root, tmp_dir)?;
    if !plan.schema_ok {
        return Err(plan.schema_problem.unwrap_or_else(|| "Structure de la liseuse inconnue.".into()));
    }
    if plan.to_restore.is_empty() {
        return Ok(0);
    }
    // Règle 3 : copie de sécurité, hors de la liseuse.
    let stamp = chrono_stamp();
    let safe_dir = backup_root.join(format!("avant-restauration_{stamp}"));
    fs::create_dir_all(&safe_dir).map_err(|e| e.to_string())?;
    let dev = kobo_root.join(DB_RELATIVE);
    fs::copy(&dev, safe_dir.join("KoboReader.sqlite")).map_err(|e| format!("Copie de sécurité impossible : {e}"))?;
    for suffix in ["-wal", "-shm"] {
        let s = PathBuf::from(format!("{}{}", dev.display(), suffix));
        if s.is_file() {
            let _ = fs::copy(&s, safe_dir.join(format!("KoboReader.sqlite{suffix}")));
        }
    }

    let (saved, _) = saved_bookmarks(backup_root);
    let con = Connection::open(&dev).map_err(|e| format!("Base de la liseuse illisible : {e}"))?;
    let cols: Vec<String> = {
        let mut st = con.prepare("PRAGMA table_info(Bookmark)").map_err(|e| e.to_string())?;
        let v = st.query_map([], |r| r.get::<_, String>(1)).map_err(|e| e.to_string())?.filter_map(|r| r.ok()).collect();
        v
    };
    let have: HashSet<String> = {
        let mut st = con.prepare("SELECT BookmarkID FROM Bookmark").map_err(|e| e.to_string())?;
        let v = st.query_map([], |r| r.get::<_, String>(0)).map_err(|e| e.to_string())?.filter_map(|r| r.ok()).collect();
        v
    };
    let books: HashSet<String> = {
        let mut st = con.prepare("SELECT ContentID FROM content").map_err(|e| e.to_string())?;
        let v = st.query_map([], |r| r.get::<_, String>(0)).map_err(|e| e.to_string())?.filter_map(|r| r.ok()).collect();
        v
    };
    let mut done = 0;
    let tx = con.unchecked_transaction().map_err(|e| e.to_string())?;
    for r in &saved {
        let id = r.get("BookmarkID").and_then(|v| v.as_str()).unwrap_or("");
        let vol = r.get("VolumeID").and_then(|v| v.as_str()).unwrap_or("");
        if id.is_empty() || have.contains(id) || !books.contains(vol) {
            continue;
        }
        // Colonnes communes seulement.
        let keys: Vec<&String> = r.keys().filter(|k| cols.contains(k)).collect();
        let sql = format!(
            "INSERT OR IGNORE INTO Bookmark ({}) VALUES ({})",
            keys.iter().map(|k| k.as_str()).collect::<Vec<_>>().join(","),
            vec!["?"; keys.len()].join(",")
        );
        let vals: Vec<SqlValue> = keys.iter().map(|k| json_to_sql(&r[k.as_str()])).collect();
        tx.execute(&sql, rusqlite::params_from_iter(vals)).map_err(|e| e.to_string())?;
        done += 1;
    }
    tx.commit().map_err(|e| e.to_string())?;
    drop(con); // règle 7 : base fermée avant la fin de l'opération
    journal(backup_root, &format!("Restauration des notes : {done} note(s) remise(s) (copie de sécurité : {})", safe_dir.display()));
    Ok(done)
}

fn chrono_stamp() -> String {
    // Même format que les sauvegardes, avec les secondes pour éviter tout écrasement.
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    format!("{t}")
}

fn journal(backup_root: &Path, line: &str) {
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(backup_root.join("journal.txt")) {
        let _ = writeln!(f, "[restauration] {line}");
    }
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
             CREATE TABLE Bookmark (BookmarkID TEXT PRIMARY KEY, VolumeID TEXT, ContentID TEXT, Text TEXT, Annotation TEXT, DateCreated TEXT, Type TEXT, ExtraAnnotationData BLOB);
             INSERT INTO content VALUES ('file:///mnt/onboard/a.epub','6','Livre A');
             INSERT INTO content VALUES ('file:///mnt/onboard/Dossier/b.epub','6','Livre B');
             INSERT INTO Bookmark VALUES ('n1','file:///mnt/onboard/a.epub','c','Un passage','','d','highlight', x'0102');
             INSERT INTO Bookmark VALUES ('n2','file:///mnt/onboard/a.epub','c','Autre','Ma note','d','note', NULL);
             INSERT INTO Bookmark VALUES ('n3','file:///mnt/onboard/Dossier/b.epub','c','Chez B','','d','highlight', NULL);",
        )
        .unwrap();
        fs::write(dir.join("a.epub"), b"livre a").unwrap();
        fs::create_dir_all(dir.join("Dossier")).unwrap();
        fs::write(dir.join("Dossier/b.epub"), b"livre b").unwrap();
    }

    fn count_notes(k: &Path) -> i64 {
        Connection::open(k.join(DB_RELATIVE)).unwrap().query_row("SELECT COUNT(*) FROM Bookmark", [], |r| r.get(0)).unwrap()
    }

    #[test]
    fn scenario_3_notes_supprimees_puis_restaurees_a_l_identique() {
        let t = tempdir().unwrap();
        let (k, b, tmp) = (t.path().join("K"), t.path().join("R"), t.path().join("tmp"));
        fake_kobo(&k);
        backup::run_backup(&k, &b, &tmp).unwrap();
        Connection::open(k.join(DB_RELATIVE)).unwrap().execute("DELETE FROM Bookmark WHERE VolumeID LIKE '%a.epub'", []).unwrap();
        assert_eq!(count_notes(&k), 1);
        // Simulation : n'écrit rien
        let avant = fs::read(k.join(DB_RELATIVE)).unwrap();
        let plan = plan_notes(&k, &b, &tmp).unwrap();
        assert_eq!(plan.to_restore.len(), 2);
        assert_eq!(plan.to_restore[0].book, "Livre A");
        assert_eq!(avant, fs::read(k.join(DB_RELATIVE)).unwrap());
        // Application
        assert_eq!(apply_notes(&k, &b, &tmp).unwrap(), 2);
        assert_eq!(count_notes(&k), 3);
        let blob: Vec<u8> = Connection::open(k.join(DB_RELATIVE)).unwrap()
            .query_row("SELECT ExtraAnnotationData FROM Bookmark WHERE BookmarkID='n1'", [], |r| r.get(0)).unwrap();
        assert_eq!(blob, vec![1u8, 2]); // binaire restauré à l'identique
        // Copie de sécurité hors de la liseuse (règle 3)
        let safes: Vec<_> = fs::read_dir(&b).unwrap().filter_map(|e| e.ok()).filter(|e| e.file_name().to_string_lossy().starts_with("avant-restauration")).collect();
        assert_eq!(safes.len(), 1);
        // Rejouer ne fait rien (idempotent)
        assert_eq!(apply_notes(&k, &b, &tmp).unwrap(), 0);
    }

    #[test]
    fn scenario_4_livre_supprime_livres_d_abord_puis_notes() {
        let t = tempdir().unwrap();
        let (k, b, tmp) = (t.path().join("K"), t.path().join("R"), t.path().join("tmp"));
        fake_kobo(&k);
        backup::run_backup(&k, &b, &tmp).unwrap();
        // La Kobo efface le livre ET ses notes, comme à la déconnexion.
        fs::remove_file(k.join("Dossier/b.epub")).unwrap();
        let c = Connection::open(k.join(DB_RELATIVE)).unwrap();
        c.execute("DELETE FROM Bookmark WHERE VolumeID LIKE '%b.epub'", []).unwrap();
        c.execute("DELETE FROM content WHERE ContentID LIKE '%b.epub'", []).unwrap();
        drop(c);
        // Étape 1 : les notes de B sont impossibles tant que le livre n'est pas réimporté.
        let plan = plan_notes(&k, &b, &tmp).unwrap();
        assert_eq!(plan.impossible, 1);
        assert_eq!(apply_notes(&k, &b, &tmp).unwrap(), 0);
        let pb = plan_books(&k, &b);
        assert_eq!(pb.to_restore.len(), 1);
        assert_eq!(apply_books(&k, &b).unwrap(), 1);
        assert_eq!(fs::read(k.join("Dossier/b.epub")).unwrap(), b"livre b"); // même chemin
        // La liseuse réimporte le livre (simulé), puis étape 2.
        Connection::open(k.join(DB_RELATIVE)).unwrap().execute("INSERT INTO content VALUES ('file:///mnt/onboard/Dossier/b.epub','6','Livre B')", []).unwrap();
        assert_eq!(apply_notes(&k, &b, &tmp).unwrap(), 1);
    }

    #[test]
    fn une_sauvegarde_faite_apres_la_perte_n_efface_pas_les_anciennes_notes() {
        let t = tempdir().unwrap();
        let (k, b, tmp) = (t.path().join("K"), t.path().join("R"), t.path().join("tmp"));
        fake_kobo(&k);
        backup::run_backup(&k, &b, &tmp).unwrap();
        Connection::open(k.join(DB_RELATIVE)).unwrap().execute("DELETE FROM Bookmark", []).unwrap();
        backup::run_backup(&k, &b, &tmp).unwrap(); // sauvegarde APRÈS la perte : 0 note
        let plan = plan_notes(&k, &b, &tmp).unwrap();
        assert_eq!(plan.to_restore.len(), 3); // règle 4 : les notes de la 1re sauvegarde sont retrouvées
    }

    #[test]
    fn structure_inconnue_refus_d_ecrire() {
        let t = tempdir().unwrap();
        let (k, b, tmp) = (t.path().join("K"), t.path().join("R"), t.path().join("tmp"));
        fake_kobo(&k);
        backup::run_backup(&k, &b, &tmp).unwrap();
        let c = Connection::open(k.join(DB_RELATIVE)).unwrap();
        c.execute_batch("DROP TABLE Bookmark; CREATE TABLE Bookmark (BookmarkID TEXT, VolumeID TEXT);").unwrap();
        drop(c);
        let avant = fs::read(k.join(DB_RELATIVE)).unwrap();
        assert!(apply_notes(&k, &b, &tmp).is_err());
        assert_eq!(avant, fs::read(k.join(DB_RELATIVE)).unwrap()); // règle 6 : rien d'écrit
    }

    #[test]
    fn les_livres_existants_ne_sont_jamais_remplaces() {
        let t = tempdir().unwrap();
        let (k, b, tmp) = (t.path().join("K"), t.path().join("R"), t.path().join("tmp"));
        fake_kobo(&k);
        backup::run_backup(&k, &b, &tmp).unwrap();
        fs::write(k.join("a.epub"), b"version plus recente").unwrap();
        assert_eq!(apply_books(&k, &b).unwrap(), 0);
        assert_eq!(fs::read(k.join("a.epub")).unwrap(), b"version plus recente");
    }
}
