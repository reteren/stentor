use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{Color, Ducking, Effects, Themes, MAIN_COLOR};

/// User settings, kept in `settings.json`. Unknown and missing fields are fine,
/// so old and new versions can read each other's file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Opens and hides the mixer.
    pub hotkey: String,
    /// Output device the mixer opens on; `None` follows the Windows default.
    pub device: Option<String>,
    /// Volumes above 100 % by program. Windows itself remembers the lower ones.
    pub boosts: BTreeMap<String, f32>,
    /// Equalizer, balance and pitch by program, only where the user changed them.
    pub effects: BTreeMap<String, Effects>,
    pub ducking: Ducking,
    /// The main color of the skin. All its other reds follow it.
    pub color: Color,
    pub themes: Themes,
    /// Starting with Windows was turned on once. From then on Windows keeps the
    /// answer and the user decides.
    pub autostart_decided: bool,
    /// The window's size in percent; `None` fits it to the screen (`zoom::fit`).
    pub zoom: Option<u16>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            hotkey: "Ctrl+J".into(),
            device: None,
            boosts: BTreeMap::new(),
            effects: BTreeMap::new(),
            ducking: Ducking::default(),
            color: MAIN_COLOR,
            themes: Themes::default(),
            autostart_decided: false,
            zoom: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_file_is_completed_with_defaults() {
        let settings: Settings = serde_json::from_str(r#"{ "device": "x", "future": 1 }"#).unwrap();
        assert_eq!(settings, Settings { device: Some("x".into()), ..Settings::default() });
    }
}
