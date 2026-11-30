#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use reliure_core::backup::{self, BackupSummary};
use reliure_core::kobo::{self, KoboStatus};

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

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![kobo_status, backup_now, list_backups, backup_folder])
        .run(tauri::generate_context!())
        .expect("erreur au lancement de Reliure");
}
