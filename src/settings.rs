use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DisplayMode {
    #[serde(rename = "pet")]
    Keyboard,
    Bar,
}

impl DisplayMode {
    pub const ALL: [Self; 2] = [Self::Keyboard, Self::Bar];

    pub fn label(self) -> &'static str {
        match self {
            Self::Keyboard => "透明键盘",
            Self::Bar => "桌面弹幕模式",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub mode: DisplayMode,
    /// Overlay opacity, 0.45..=1.0.
    pub opacity: f32,
    /// Maximum number of keystrokes shown on one danmaku line.
    pub bar_max_keys: usize,
    /// Mouse clicks pass through the overlay.
    pub click_through: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            mode: DisplayMode::Keyboard,
            opacity: 0.76,
            bar_max_keys: 5,
            click_through: false,
        }
    }
}

impl Settings {
    pub fn sanitized(mut self) -> Self {
        self.opacity = self.opacity.clamp(0.45, 1.0);
        self.bar_max_keys = self.bar_max_keys.clamp(1, 8);
        self
    }

    pub fn window_size(&self) -> [f32; 2] {
        match self.mode {
            DisplayMode::Keyboard => [384.0, 108.0],
            DisplayMode::Bar => [520.0, 84.0],
        }
    }

    pub fn settings_window_size() -> [f32; 2] {
        [520.0, 350.0]
    }

    pub fn load() -> Self {
        let Some(path) = config_path() else {
            return Self::default();
        };
        let Ok(bytes) = fs::read(path) else {
            return Self::default();
        };
        serde_json::from_slice::<Self>(&bytes)
            .unwrap_or_default()
            .sanitized()
    }

    pub fn save(&self) -> Result<(), String> {
        let path =
            config_path().ok_or_else(|| "Could not resolve the settings folder".to_owned())?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        let json = serde_json::to_vec_pretty(self).map_err(|error| error.to_string())?;
        fs::write(&path, json).map_err(|error| error.to_string())
    }

    pub fn config_path_display() -> String {
        config_path()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| "<unavailable>".to_owned())
    }
}

fn config_path() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        let base = std::env::var_os("APPDATA").map(PathBuf::from).or_else(|| {
            std::env::var_os("USERPROFILE").map(|home| PathBuf::from(home).join("AppData/Roaming"))
        })?;
        return Some(base.join("KeyPet").join("settings.json"));
    }

    #[cfg(target_os = "macos")]
    {
        let home = std::env::var_os("HOME").map(PathBuf::from)?;
        return Some(home.join("Library/Application Support/KeyPet/settings.json"));
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))?;
        return Some(base.join("keypet").join("settings.json"));
    }

    #[allow(unreachable_code)]
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_pet_config_loads_as_transparent_keyboard() {
        let legacy = br#"{
            "mode": "pet",
            "opacity": 0.8,
            "pet_scale": 1.0,
            "show_mini_keyboard": true,
            "recent_count": 10,
            "bar_max_keys": 5,
            "show_modifiers": false,
            "animate": true,
            "click_through": false
        }"#;
        let settings: Settings = serde_json::from_slice(legacy).expect("legacy config");
        assert_eq!(settings.mode, DisplayMode::Keyboard);
        assert_eq!(settings.window_size(), [384.0, 108.0]);
    }
}
