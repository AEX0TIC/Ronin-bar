//! Settings and the wallpapers on disk, written atomically (temp file, then rename).
use ronin_core::{settings::Settings, wallhaven::Wallpaper};
use std::path::{Path, PathBuf};

pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(d) = path.parent() { std::fs::create_dir_all(d)?; }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)
}

pub struct Store { pub data: PathBuf }

impl Store {
    pub fn settings_file(&self) -> PathBuf { self.data.join("settings.json") }
    pub fn wallpaper_file(&self, w: &Wallpaper) -> PathBuf { self.data.join("wallpapers").join(w.file_name()) }
    pub fn thumb_file(&self, w: &Wallpaper) -> PathBuf { self.data.join("thumbs").join(format!("{}.jpg", w.id)) }

    pub fn load_settings(&self) -> Settings {
        std::fs::read_to_string(self.settings_file()).map(|t| Settings::from_json(&t)).unwrap_or_default()
    }
    pub fn save_settings(&self, s: &Settings) { let _ = write_atomic(&self.settings_file(), s.to_json().as_bytes()); }

    /// The listed wallpapers whose preview is on disk already.
    pub fn load_catalog(&self) -> Vec<Wallpaper> {
        ronin_core::wallhaven::all().iter().filter(|w| self.thumb_file(w).is_file()).cloned().collect()
    }
}
