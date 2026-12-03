#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use reliure_core::backup::{self, BackupSummary};
use reliure_core::kobo::{self, KoboStatus};
use reliure_core::library::{self, ImportReport, LibBook, NoteItem};
use reliure_core::restore::{self, BooksPlan, NotesPlan};

fn tmp_dir() -> std::path::PathBuf {
    std::env::temp_dir().join("reliure-lecture")
}

/// Cherche la liseuse et lit son état (lecture seule). `None` = non branchée.
#[tauri::command]
async fn kobo_status() -> Result<Option<KoboStatus>, String> {
    tauri::async_runtime::spawn_blocking(|| match kobo::detect() {
        None => Ok(None),
        Some(root) => kobo::read_status(&root, &tmp_dir()).map(Some),
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Sauvegarde complète (ne modifie rien sur la liseuse).
#[tauri::command]
async fn backup_now() -> Result<BackupSummary, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let root = kobo::detect().ok_or("Liseuse introuvable. Branche-la et appuie sur « Se connecter ».")?;
        backup::run_backup(&root, &backup::default_backup_root(), &tmp_dir())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// La liseuse est-elle branchée et connectée ? (test léger, sans copier la base)
#[tauri::command]
fn kobo_present() -> bool {
    kobo::detect().is_some()
}

/// Éjecte proprement la liseuse.
#[tauri::command]
async fn eject_kobo() -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(|| {
        let root = kobo::detect().ok_or("La liseuse n'est plus connectée.")?;
        reliure_core::eject::eject(&root)
    })
    .await
    .map_err(|e| e.to_string())?
}

fn kobo_or_err() -> Result<std::path::PathBuf, String> {
    kobo::detect().ok_or_else(|| "Liseuse introuvable. Branche-la et appuie sur « Se connecter ».".to_string())
}

/// Restauration, étape 1 (simulation) : livres manquants sur la liseuse.
#[tauri::command]
async fn restore_plan_books() -> Result<BooksPlan, String> {
    tauri::async_runtime::spawn_blocking(|| Ok(restore::plan_books(&kobo_or_err()?, &backup::default_backup_root())))
        .await
        .map_err(|e| e.to_string())?
}

/// Restauration, étape 1 : remet les livres manquants (même chemin).
#[tauri::command]
async fn restore_apply_books() -> Result<usize, String> {
    tauri::async_runtime::spawn_blocking(|| restore::apply_books(&kobo_or_err()?, &backup::default_backup_root()))
        .await
        .map_err(|e| e.to_string())?
}

/// Restauration, étape 3 (simulation) : notes manquantes.
#[tauri::command]
async fn restore_plan_notes() -> Result<NotesPlan, String> {
    tauri::async_runtime::spawn_blocking(|| restore::plan_notes(&kobo_or_err()?, &backup::default_backup_root(), &tmp_dir()))
        .await
        .map_err(|e| e.to_string())?
}

/// Restauration, étape 3 : remet les notes manquantes.
#[tauri::command]
async fn restore_apply_notes() -> Result<usize, String> {
    tauri::async_runtime::spawn_blocking(|| restore::apply_notes(&kobo_or_err()?, &backup::default_backup_root(), &tmp_dir()))
        .await
        .map_err(|e| e.to_string())?
}

/// Bibliothèque sauvegardée ; l'état « sur la liseuse » n'est connu que si elle est branchée.
#[tauri::command]
async fn library_list() -> Vec<LibBook> {
    tauri::async_runtime::spawn_blocking(|| {
        let k = kobo::detect();
        library::list_library(&backup::default_backup_root(), k.as_deref())
    })
    .await
    .unwrap_or_default()
}

/// Surlignages et notes d'un livre, d'après toutes les sauvegardes.
#[tauri::command]
fn library_notes(rel: String) -> Vec<NoteItem> {
    library::notes_for_book(&backup::default_backup_root(), &rel)
}

/// Écrit le fichier Markdown des notes d'un livre et renvoie son chemin.
#[tauri::command]
fn library_export(rel: String) -> Result<String, String> {
    library::export_markdown(&backup::default_backup_root(), &rel).map(|p| p.display().to_string())
}

/// Montre un fichier ou un dossier dans le Finder / l'Explorateur
/// (sans l'ouvrir : aucune autre appli ne se lance).
#[tauri::command]
fn open_folder(path: String) -> Result<(), String> {
    let p = std::path::Path::new(&path);
    #[cfg(target_os = "macos")]
    let mut cmd = {
        let mut c = std::process::Command::new("open");
        c.arg("-R").arg(p); // « révéler dans le Finder »
        c
    };
    #[cfg(target_os = "windows")]
    let mut cmd = {
        let mut c = std::process::Command::new("explorer");
        c.arg(format!("/select,{}", p.display()));
        c
    };
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let mut cmd = {
        let mut c = std::process::Command::new("xdg-open");
        c.arg(if p.is_dir() { p } else { p.parent().unwrap_or(p) });
        c
    };
    cmd.spawn().map(|_| ()).map_err(|e| e.to_string())
}

/// Ajoute des ePub (choisis par l'utilisatrice) à la bibliothèque sur l'ordinateur.
#[tauri::command]
fn library_import(paths: Vec<String>) -> Result<ImportReport, String> {
    let list: Vec<std::path::PathBuf> = paths.into_iter().map(Into::into).collect();
    library::import_books(&backup::default_backup_root(), &list)
}

/// Envoie sur la liseuse les livres choisis (jamais d'écrasement, même chemin).
#[tauri::command]
async fn library_send(rels: Vec<String>) -> Result<usize, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let root = kobo_or_err()?;
        library::send_books(&root, &backup::default_backup_root(), &rels)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Historique des sauvegardes, la plus récente d'abord.
#[tauri::command]
fn list_backups() -> Vec<BackupSummary> {
    backup::list_backups(&backup::default_backup_root())
}

/// Dossier où sont rangées les sauvegardes (affiché à l'écran).
#[tauri::command]
fn backup_folder() -> String {
    backup::default_backup_root().display().to_string()
}

#[tauri::command]
fn library_folders() -> Vec<String> {
    reliure_core::meta::folders(&backup::default_backup_root())
}

#[tauri::command]
fn library_set_book(rel: String, title: String, author: String, folder: String) -> Result<(), String> {
    reliure_core::meta::set_book(&backup::default_backup_root(), &rel, &title, &author, &folder)
}

#[tauri::command]
fn folder_create(name: String) -> Result<(), String> {
    reliure_core::meta::create_folder(&backup::default_backup_root(), &name)
}

#[tauri::command]
fn folder_rename(old: String, new: String) -> Result<(), String> {
    reliure_core::meta::rename_folder(&backup::default_backup_root(), &old, &new)
}

#[tauri::command]
fn folder_delete(name: String) -> Result<(), String> {
    reliure_core::meta::delete_folder(&backup::default_backup_root(), &name)
}

#[tauri::command]
async fn library_delete(rels: Vec<String>, from_kobo: bool) -> Result<usize, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let k = kobo::detect();
        library::delete_books(k.as_deref(), &backup::default_backup_root(), &rels, from_kobo)
    })
    .await
    .map_err(|e| e.to_string())?
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .invoke_handler(tauri::generate_handler![kobo_status, backup_now, list_backups, backup_folder, kobo_present, eject_kobo, restore_plan_books, restore_apply_books, restore_plan_notes, restore_apply_notes, library_list, library_notes, library_export, open_folder, library_import, library_send, library_folders, library_set_book, folder_create, folder_rename, folder_delete, library_delete])
        .run(tauri::generate_context!())
        .expect("erreur au lancement de Reliure");
}
