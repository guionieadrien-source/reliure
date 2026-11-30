#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use reliure_core::kobo::{self, KoboStatus};

/// Cherche la liseuse et lit son état (lecture seule). `None` = non branchée.
#[tauri::command]
fn kobo_status() -> Result<Option<KoboStatus>, String> {
    match kobo::detect() {
        None => Ok(None),
        Some(root) => {
            let tmp = std::env::temp_dir().join("reliure-lecture");
            kobo::read_status(&root, &tmp).map(Some)
        }
    }
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![kobo_status])
        .run(tauri::generate_context!())
        .expect("erreur au lancement de Reliure");
}
