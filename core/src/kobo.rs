use rusqlite::Connection;
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};

pub const BOOK_EXT: &[&str] = &["epub", "kepub", "pdf", "cbz", "cbr", "mobi", "fb2", "txt"];

pub const DB_RELATIVE: &str = ".kobo/KoboReader.sqlite";

/// Colonnes de `Bookmark` dont l'appli a besoin pour sauvegarder et restaurer.
/// Si l'une manque (autre firmware), on refuse d'écrire (règle 6).
pub const REQUIRED_BOOKMARK_COLUMNS: &[&str] = &[
    "BookmarkID",
    "VolumeID",
    "ContentID",
    "Text",
    "Annotation",
    "DateCreated",
    "Type",
];

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct KoboStatus {
    pub root: String,
    pub books: i64,
    pub highlights: i64,
    pub notes: i64,
    pub other_marks: i64,
    pub firmware: Option<String>,
    pub schema_ok: bool,
    pub schema_problem: Option<String>,
}

/// Dossiers où chercher la liseuse selon le système.
pub fn candidate_roots() -> Vec<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        (b'A'..=b'Z').map(|c| PathBuf::from(format!("{}:\\", c as char))).collect()
    }
    #[cfg(target_os = "macos")]
    {
        list_subdirs(Path::new("/Volumes"))
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let mut v = list_subdirs(Path::new("/media"));
        v.extend(list_subdirs(Path::new("/run/media")));
        v
    }
}

#[allow(dead_code)]
fn list_subdirs(dir: &Path) -> Vec<PathBuf> {
    match fs::read_dir(dir) {
        Ok(rd) => rd.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.is_dir()).collect(),
        Err(_) => vec![],
    }
}

/// Livres réellement présents sur la liseuse : (chemin relatif, chemin complet).
/// Ignore les fichiers et dossiers cachés (dont les `._*` créés par macOS).
pub fn iter_books(root: &Path) -> Vec<(PathBuf, PathBuf)> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(rd) = fs::read_dir(&dir) else { continue };
        for e in rd.filter_map(|e| e.ok()) {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                continue;
            }
            let path = e.path();
            if path.is_dir() {
                stack.push(path);
            } else if let Some(ext) = path.extension().and_then(|x| x.to_str()) {
                if BOOK_EXT.contains(&ext.to_lowercase().as_str()) {
                    if let Ok(rel) = path.strip_prefix(root) {
                        out.push((rel.to_path_buf(), path.clone()));
                    }
                }
            }
        }
    }
    out.sort();
    out
}

/// Premier dossier contenant `.kobo/KoboReader.sqlite`.
pub fn find_kobo(candidates: &[PathBuf]) -> Option<PathBuf> {
    candidates.iter().find(|c| c.join(DB_RELATIVE).is_file()).cloned()
}

pub fn detect() -> Option<PathBuf> {
    find_kobo(&candidate_roots())
}

/// Copie la base (et ses fichiers -wal / -shm) dans `tmp_dir`, puis renvoie le
/// chemin de la copie. Ouvrir directement la base de la liseuse échoue ; on
/// travaille donc toujours sur une copie. Copie du contenu seul (pas de
/// métadonnées) pour éviter l'erreur Errno 22 sur le disque de la Kobo.
pub fn copy_db_to_temp(root: &Path, tmp_dir: &Path) -> Result<PathBuf, String> {
    fs::create_dir_all(tmp_dir).map_err(|e| format!("Dossier temporaire : {e}"))?;
    let src = root.join(DB_RELATIVE);
    let dst = tmp_dir.join("KoboReader.sqlite");
    fs::copy(&src, &dst).map_err(|e| format!("Copie de la base impossible : {e}"))?;
    for suffix in ["-wal", "-shm"] {
        let s = PathBuf::from(format!("{}{}", src.display(), suffix));
        if s.is_file() {
            let d = PathBuf::from(format!("{}{}", dst.display(), suffix));
            fs::copy(&s, &d).map_err(|e| format!("Copie de {suffix} impossible : {e}"))?;
        }
    }
    Ok(dst)
}

fn table_columns(con: &Connection, table: &str) -> Result<Vec<String>, String> {
    let mut stmt = con
        .prepare(&format!("PRAGMA table_info({table})"))
        .map_err(|e| e.to_string())?;
    let cols = stmt
        .query_map([], |r| r.get::<_, String>(1))
        .map_err(|e| e.to_string())?
        .filter_map(|c| c.ok())
        .collect();
    Ok(cols)
}

/// Vérifie que la base a la structure attendue. `Err(message)` = on n'écrit pas.
pub fn check_schema(con: &Connection) -> Result<(), String> {
    let bm = table_columns(con, "Bookmark")?;
    if bm.is_empty() {
        return Err("La table des notes (Bookmark) est introuvable : cette liseuse n'est pas reconnue.".into());
    }
    let missing: Vec<&str> = REQUIRED_BOOKMARK_COLUMNS
        .iter()
        .copied()
        .filter(|c| !bm.iter().any(|b| b == c))
        .collect();
    if !missing.is_empty() {
        return Err(format!(
            "Colonnes absentes dans la table des notes : {}. Autre version du logiciel de la liseuse ?",
            missing.join(", ")
        ));
    }
    let ct = table_columns(con, "content")?;
    if !(ct.iter().any(|c| c == "ContentID") && ct.iter().any(|c| c == "ContentType")) {
        return Err("La table des livres (content) n'a pas la structure attendue.".into());
    }
    Ok(())
}

fn count(con: &Connection, sql: &str) -> i64 {
    con.query_row(sql, [], |r| r.get(0)).unwrap_or(0)
}

/// Lit l'état de la liseuse (lecture seule : travaille sur une copie).
pub fn read_status(root: &Path, tmp_dir: &Path) -> Result<KoboStatus, String> {
    let copy = copy_db_to_temp(root, tmp_dir)?;
    let con = Connection::open(&copy).map_err(|e| format!("Base illisible : {e}"))?;
    let schema = check_schema(&con);
    let books = iter_books(root).len() as i64;
    let (highlights, notes, other) = if schema.is_ok() {
        (
            count(&con, "SELECT COUNT(*) FROM Bookmark WHERE Type = 'highlight'"),
            count(&con, "SELECT COUNT(*) FROM Bookmark WHERE Type = 'note'"),
            count(&con, "SELECT COUNT(*) FROM Bookmark WHERE Type NOT IN ('highlight','note')"),
        )
    } else {
        (0, 0, 0)
    };
    let firmware = fs::read_to_string(root.join(".kobo").join("version"))
        .ok()
        .and_then(|s| s.split(',').nth(2).map(|v| v.trim().to_string()));
    Ok(KoboStatus {
        root: root.display().to_string(),
        books,
        highlights,
        notes,
        other_marks: other,
        firmware,
        schema_ok: schema.is_ok(),
        schema_problem: schema.err(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    /// Fabrique une fausse liseuse : .kobo/KoboReader.sqlite (+ version).
    pub fn fake_kobo(dir: &Path, with_bookmark_cols: &[&str]) {
        fs::create_dir_all(dir.join(".kobo")).unwrap();
        let con = Connection::open(dir.join(DB_RELATIVE)).unwrap();
        con.execute_batch("CREATE TABLE content (ContentID TEXT, ContentType TEXT, Title TEXT);").unwrap();
        if !with_bookmark_cols.is_empty() {
            let cols: Vec<String> = with_bookmark_cols.iter().map(|c| format!("{c} TEXT")).collect();
            con.execute_batch(&format!("CREATE TABLE Bookmark ({});", cols.join(", "))).unwrap();
        }
        con.execute("INSERT INTO content VALUES ('file:///mnt/onboard/a.epub','6','Livre A')", []).unwrap();
        con.execute("INSERT INTO content VALUES ('file:///mnt/onboard/b.epub','6','Livre B')", []).unwrap();
        con.execute("INSERT INTO content VALUES ('file:///mnt/onboard/a.epub!ch1','9','Chap')", []).unwrap();
        if with_bookmark_cols.contains(&"Type") {
            for (id, t) in [("1", "highlight"), ("2", "highlight"), ("3", "note"), ("4", "dogear")] {
                con.execute(
                    "INSERT INTO Bookmark (BookmarkID, VolumeID, ContentID, Text, Annotation, DateCreated, Type) VALUES (?1,'v','c','t','a','d',?2)",
                    [id, t],
                )
                .unwrap();
            }
        }
        fs::write(dir.join(".kobo/version"), "N0000,3.0.0,4.45.23655,x,y,z").unwrap();
        fs::write(dir.join("a.epub"), b"livre a").unwrap();
        fs::create_dir_all(dir.join("Dossier")).unwrap();
        fs::write(dir.join("Dossier/b, c & d.kepub.epub"), b"livre b").unwrap();
        fs::write(dir.join("._a.epub"), b"parasite").unwrap();
        fs::write(dir.join("notes.docx"), b"pas un livre").unwrap();
    }

    const FULL: &[&str] = &["BookmarkID", "VolumeID", "ContentID", "Text", "Annotation", "DateCreated", "Type"];

    #[test]
    fn detecte_la_liseuse_ou_rien() {
        let tmp = tempdir().unwrap();
        let k = tmp.path().join("KOBOeReader");
        let vide = tmp.path().join("AUTRE");
        fs::create_dir_all(&vide).unwrap();
        // Scénario 1 : non connectée -> None
        assert_eq!(find_kobo(&[vide.clone()]), None);
        fake_kobo(&k, FULL);
        assert_eq!(find_kobo(&[vide, k.clone()]), Some(k));
    }

    #[test]
    fn lit_les_chiffres_sans_toucher_a_la_liseuse() {
        let tmp = tempdir().unwrap();
        let k = tmp.path().join("KOBO");
        fake_kobo(&k, FULL);
        let avant = fs::read(k.join(DB_RELATIVE)).unwrap();
        let st = read_status(&k, &tmp.path().join("tmp")).unwrap();
        assert_eq!(st.books, 2);
        assert_eq!(st.highlights, 2);
        assert_eq!(st.notes, 1);
        assert_eq!(st.other_marks, 1);
        assert_eq!(st.firmware.as_deref(), Some("4.45.23655"));
        assert!(st.schema_ok);
        // Règle 1 : la base de la liseuse est strictement inchangée.
        assert_eq!(avant, fs::read(k.join(DB_RELATIVE)).unwrap());
    }

    #[test]
    fn refuse_une_structure_inconnue() {
        let tmp = tempdir().unwrap();
        let k = tmp.path().join("KOBO");
        fake_kobo(&k, &["BookmarkID", "VolumeID"]); // colonnes manquantes
        let st = read_status(&k, &tmp.path().join("tmp")).unwrap();
        assert!(!st.schema_ok);
        assert!(st.schema_problem.unwrap().contains("Colonnes absentes"));
    }

    #[test]
    fn refuse_sans_table_bookmark() {
        let tmp = tempdir().unwrap();
        let k = tmp.path().join("KOBO");
        fake_kobo(&k, &[]);
        let st = read_status(&k, &tmp.path().join("tmp")).unwrap();
        assert!(!st.schema_ok);
    }
}
