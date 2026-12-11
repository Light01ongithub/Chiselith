use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ColorMode {
    TrueColor,
    Monochrome,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FitMode {
    Cover,
    Contain,
    Stretch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Rotation {
    #[default]
    Deg0,
    Deg90,
    Deg180,
    Deg270,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub media_path: Option<PathBuf>,
    pub color_mode: ColorMode,
    pub fg_color: [f32; 3],
    pub bg_color: [f32; 3],
    pub char_ramp: String,
    pub cell_size: f32,
    pub brightness: f32,
    pub contrast: f32,
    pub fps_cap: u32,
    pub fit_mode: FitMode,
    pub rotation: Rotation,
    pub auto_pause: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            media_path: None,
            color_mode: ColorMode::TrueColor,
            fg_color: [0.18, 1.0, 0.45],
            bg_color: [0.03, 0.04, 0.05],
            char_ramp: " .:-=+*#%@".to_string(),
            cell_size: 12.0,
            brightness: 0.0,
            contrast: 1.0,
            fps_cap: 30,
            fit_mode: FitMode::Cover,
            rotation: Rotation::Deg0,
            auto_pause: true,
        }
    }
}

impl AppConfig {
    pub fn clamped(mut self) -> Self {
        self.cell_size = self.cell_size.clamp(4.0, 48.0);
        self.brightness = self.brightness.clamp(-0.5, 0.5);
        self.contrast = self.contrast.clamp(0.2, 3.0);
        self.fps_cap = self.fps_cap.clamp(5, 60);
        if self.char_ramp.trim().is_empty() {
            self.char_ramp = " .:-=+*#%@".to_string();
        }
        self
    }

    pub fn config_path() -> Option<PathBuf> {
        std::env::var_os("APPDATA")
            .map(|dir| PathBuf::from(dir).join("chiselith").join("config.json"))
    }

    pub fn load_default() -> Self {
        Self::config_path()
            .map(|p| Self::load_from(&p))
            .unwrap_or_default()
    }

    pub fn load_from(path: &Path) -> Self {
        let Ok(raw) = fs::read_to_string(path) else {
            return Self::default();
        };
        serde_json::from_str::<Self>(&raw)
            .unwrap_or_default()
            .clamped()
    }

    pub fn save_default(&self) -> std::io::Result<()> {
        let Some(path) = Self::config_path() else {
            return Ok(());
        };
        self.save_to(&path)
    }

    pub fn save_to(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(&self.clone().clamped())?;
        fs::write(path, json)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_clamping() {
        let dir = std::env::temp_dir().join("chiselith_cfg_test");
        let path = dir.join("config.json");
        let cfg = AppConfig {
            media_path: Some(PathBuf::from("C:/wallpapers/demo.mp4")),
            color_mode: ColorMode::Monochrome,
            cell_size: 1.0,
            fps_cap: 240,
            char_ramp: "".to_string(),
            ..Default::default()
        };
        cfg.save_to(&path).expect("save config");
        let loaded = AppConfig::load_from(&path);
        assert_eq!(loaded.color_mode, ColorMode::Monochrome);
        assert_eq!(loaded.cell_size, 4.0);
        assert_eq!(loaded.fps_cap, 60);
        assert_eq!(loaded.char_ramp, " .:-=+*#%@");
        assert_eq!(loaded.media_path, Some(PathBuf::from("C:/wallpapers/demo.mp4")));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupt_file_falls_back_to_default() {
        let dir = std::env::temp_dir().join("chiselith_bad_cfg");
        let path = dir.join("config.json");
        fs::create_dir_all(&dir).unwrap();
        fs::write(&path, "{not valid json").unwrap();
        assert_eq!(AppConfig::load_from(&path), AppConfig::default());
        let _ = fs::remove_dir_all(&dir);
    }
}
