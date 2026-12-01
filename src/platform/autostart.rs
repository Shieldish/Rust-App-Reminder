use anyhow::{Context, Result};
use tracing::info;
use winreg::RegKey;
use winreg::enums::HKEY_CURRENT_USER;

const RUN_KEY_PATH: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APP_VALUE_NAME: &str = "StreamAlert";

/// Vérifie si StreamAlert est configuré pour démarrer automatiquement à l'ouverture de session Windows.
pub fn is_autostart_enabled() -> Result<bool> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let run_key = match hkcu.open_subkey(RUN_KEY_PATH) {
        Ok(key) => key,
        Err(_) => return Ok(false),
    };

    let value: std::io::Result<String> = run_key.get_value(APP_VALUE_NAME);
    Ok(value.is_ok())
}

/// Active ou désactive le démarrage automatique de StreamAlert dans le registre Windows (HKCU\...\Run).
pub fn set_autostart_enabled(enabled: bool) -> Result<()> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (run_key, _) = hkcu
        .create_subkey(RUN_KEY_PATH)
        .context("Impossible d'ouvrir la clé de registre Windows Run")?;

    if enabled {
        let exe_path = std::env::current_exe()
            .context("Impossible de déterminer le chemin de l'exécutable StreamAlert")?;
        let command = format!("\"{}\"", exe_path.display());
        run_key
            .set_value(APP_VALUE_NAME, &command)
            .context("Impossible d'enregistrer l'entrée de démarrage automatique")?;
        info!(command = %command, "Démarrage automatique activé");
    } else {
        match run_key.delete_value(APP_VALUE_NAME) {
            Ok(()) => info!("Démarrage automatique désactivé"),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) => {
                return Err(err).context("Impossible de supprimer l'entrée de démarrage automatique");
            }
        }
    }

    Ok(())
}
