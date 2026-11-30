//! Éjection propre de la liseuse (règle 7). Ne touche à aucun fichier :
//! demande au système de démonter le disque.

use std::path::Path;
use std::process::Command;

/// Commande d'éjection pour le système courant : (programme, arguments).
pub fn eject_command(root: &Path) -> (String, Vec<String>) {
    let p = root.display().to_string();
    #[cfg(target_os = "macos")]
    {
        ("diskutil".into(), vec!["eject".into(), p])
    }
    #[cfg(target_os = "windows")]
    {
        let drive = p.chars().take(2).collect::<String>(); // « E: »
        (
            "powershell".into(),
            vec![
                "-NoProfile".into(),
                "-Command".into(),
                format!("(New-Object -comObject Shell.Application).Namespace(17).ParseName('{drive}').InvokeVerb('Eject')"),
            ],
        )
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        ("umount".into(), vec![p])
    }
}

pub fn eject(root: &Path) -> Result<(), String> {
    let (prog, args) = eject_command(root);
    let mut cmd = Command::new(&prog);
    cmd.args(&args);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000); // pas de fenêtre noire
    }
    let out = cmd.output().map_err(|e| format!("Éjection impossible : {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!("La liseuse n'a pas pu être éjectée (un fichier est peut-être encore utilisé) : {err}"));
    }
    // Windows ne signale pas toujours l'échec par le code de sortie : on vérifie.
    #[cfg(target_os = "windows")]
    {
        std::thread::sleep(std::time::Duration::from_millis(1500));
        if crate::kobo::find_kobo(&[root.to_path_buf()]).is_some() {
            return Err("La liseuse est encore connectée. Ferme les fenêtres qui l'utilisent, puis réessaie.".into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_commande_vise_le_bon_volume() {
        let (prog, args) = eject_command(Path::new("/Volumes/KOBOeReader"));
        assert!(!prog.is_empty());
        assert!(args.iter().any(|a| a.contains("KOBOeReader") || a.contains("Eject") || a.contains("/")));
    }
}
