//! What the installer asks of the exe it is about to replace or remove.

use std::path::{Path, PathBuf};

use stentor_audio::stop_mixers;
use stentor_core::{load_json, save_json, Settings};

use crate::autostart::Autostart;

/// Ends the running Stentor so that the installer can replace it.
pub const CLOSE_FLAG: &str = "--close";
/// Like [`CLOSE_FLAG`], and Stentor no longer starts with Windows.
pub const UNINSTALL_FLAG: &str = "--uninstall";

/// `identifier` and `name` as Tauri knows them, so the folders and the
/// autostart entry are the same as those of the app.
pub fn run(flag: &str, identifier: &str, name: &str) {
    if let Some(local) = folder("LOCALAPPDATA", identifier) {
        let _ = stop_mixers(&local.join("recovery.json"));
    }
    if flag != UNINSTALL_FLAG {
        return;
    }
    let Ok(autostart) = Autostart::open(name) else { return };
    let was_on = autostart.is_on();
    if autostart.turn_off().is_ok() && was_on {
        // An upgrade may uninstall first. The new version then turns autostart
        // on again, as it was; someone who had turned it off keeps it off.
        if let Some(roaming) = folder("APPDATA", identifier) {
            let _ = forget_decision(&roaming.join("settings.json"));
        }
    }
}

fn forget_decision(file: &Path) -> std::io::Result<()> {
    if !file.exists() {
        return Ok(());
    }
    let mut settings: Settings = load_json(file)?;
    settings.autostart_decided = false;
    save_json(file, &settings)
}

/// The folder Tauri gives the app inside a known Windows folder.
fn folder(variable: &str, identifier: &str) -> Option<PathBuf> {
    std::env::var_os(variable).map(|base| PathBuf::from(base).join(identifier))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forgetting_keeps_the_rest_of_the_settings() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.json");
        let settings = Settings { autostart_decided: true, hotkey: "Ctrl+K".into(), ..Settings::default() };
        save_json(&file, &settings).unwrap();
        forget_decision(&file).unwrap();
        let back: Settings = load_json(&file).unwrap();
        assert!(!back.autostart_decided);
        assert_eq!(back.hotkey, "Ctrl+K");
    }

    #[test]
    fn no_settings_file_stays_none() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.json");
        forget_decision(&file).unwrap();
        assert!(!file.exists());
    }
}
