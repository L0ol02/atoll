//! Preferences, and the choices made in WinIsland that the whole suite follows.
use crate::{brand, catalog::App};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::PathBuf};
use windows::Win32::UI::Shell::{
    FOLDERID_Downloads, FOLDERID_LocalAppData, FOLDERID_RoamingAppData,
};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// `auto`, `it` or `en`.
    pub language: String,
    /// Use WinIsland's colour until one is picked here.
    pub follow_island: bool,
    pub accent: usize,
    /// Percent.
    pub zoom: u32,
    pub animations: bool,
    pub mascot: bool,
    /// The news already read and closed.
    pub news_closed: String,
    /// Where portable ZIPs go; empty means Downloads.
    pub zip_folder: String,
    pub width: i32,
    pub height: i32,
    pub maximized: bool,
    /// Older versions installed on purpose, by app: they are not offered an update.
    pub kept: BTreeMap<String, String>,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            language: "auto".into(),
            follow_island: true,
            accent: 0,
            zoom: 100,
            animations: true,
            mascot: true,
            news_closed: String::new(),
            zip_folder: String::new(),
            width: 980,
            height: 660,
            maximized: false,
            kept: BTreeMap::new(),
        }
    }
}
/// Where a preview keeps everything: beside its executable.
pub fn sandbox() -> Option<PathBuf> {
    let exe = brand::PREVIEW.then(std::env::current_exe)?.ok()?;
    Some(exe.parent()?.join("Atoll-prova-dati"))
}
fn file() -> Option<PathBuf> {
    if let Some(folder) = sandbox() {
        return Some(folder.join("settings.json"));
    }
    Some(
        super::folder(&FOLDERID_RoamingAppData)
            .ok()?
            .join("Atoll")
            .join("settings.json"),
    )
}
/// Folder for what can be downloaded again: the last catalogue and its icons.
pub fn cache() -> Option<PathBuf> {
    if let Some(folder) = sandbox() {
        return Some(folder.join("cache"));
    }
    Some(super::folder(&FOLDERID_LocalAppData).ok()?.join("Atoll"))
}
/// Writes beside the file and swaps, so an interruption never leaves half a file.
pub fn write(path: &std::path::Path, data: &[u8]) -> std::io::Result<()> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let fresh = path.with_extension("tmp");
    std::fs::write(&fresh, data)?;
    std::fs::rename(fresh, path)
}
impl Settings {
    fn repair(mut self) -> Self {
        self.accent = self.accent.min(3);
        self.zoom = self.zoom.clamp(70, 200);
        self.width = self.width.clamp(860, 8000);
        self.height = self.height.clamp(560, 8000);
        self
    }
    /// Each unreadable value goes back to its default and the others are kept.
    fn parse(data: &[u8]) -> Self {
        let Ok(serde_json::Value::Object(values)) = serde_json::from_slice(data) else {
            return Self::default();
        };
        let mut good = serde_json::Map::new();
        for (key, value) in values {
            good.insert(key.clone(), value);
            if serde_json::from_value::<Self>(good.clone().into()).is_err() {
                good.remove(&key);
            }
        }
        serde_json::from_value::<Self>(good.into())
            .unwrap_or_default()
            .repair()
    }
    pub fn load() -> Self {
        file()
            .and_then(|f| std::fs::read(f).ok())
            .map_or_else(Self::default, |data| Self::parse(&data))
    }
    pub fn save(&self) {
        if let (Some(file), Ok(data)) = (file(), serde_json::to_vec_pretty(self)) {
            let _ = write(&file, &data);
        }
    }
    /// Remembers which version of an app was just installed. `latest` is its catalogue entry.
    pub fn keep(&mut self, latest: &App, version: &str) {
        if version == latest.version {
            self.kept.remove(&latest.id);
        } else {
            self.kept.insert(latest.id.clone(), version.into());
        }
    }
    pub fn offer(&self, app: &App, installed: Option<&str>) -> App {
        app.offer(installed, self.kept.get(&app.id).map(String::as_str))
    }
    pub fn downloads(&self) -> Result<PathBuf, String> {
        let chosen = PathBuf::from(&self.zip_folder);
        if chosen.is_dir() {
            return Ok(chosen);
        }
        if let Some(folder) = sandbox().map(|s| s.join("ZIP")) {
            let made = std::fs::create_dir_all(&folder);
            return made.map(|_| folder).map_err(|e| e.to_string());
        }
        super::folder(&FOLDERID_Downloads)
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hover {
    Off,
    /// The control lights up where it is.
    Classic,
    /// One light moves from control to control.
    Drop,
}
/// Colour and hover light chosen in WinIsland.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub accent: Option<u32>,
    pub hover: Hover,
    pub strength: f32,
    /// Multiplies durations.
    pub pace: f32,
    pub tint: u32,
}
impl Default for Look {
    fn default() -> Self {
        Self {
            accent: None,
            hover: Hover::Classic,
            strength: 0.08,
            pace: 1.0,
            tint: 0xffffff,
        }
    }
}
impl Look {
    /// Reads WinIsland's preferences, whichever edition changed them last. Never writes them.
    pub fn read() -> Self {
        let Ok(roaming) = super::folder(&FOLDERID_RoamingAppData) else {
            return Self::default();
        };
        ["WinIsland Lab", "WinIsland"]
            .iter()
            .filter_map(|name| {
                let file = roaming.join(name).join("settings.json");
                Some((file.metadata().ok()?.modified().ok()?, file))
            })
            .max()
            .and_then(|(_, file)| std::fs::read(file).ok())
            .map_or_else(Self::default, |data| Self::parse(&data))
    }
    fn parse(data: &[u8]) -> Self {
        let Ok(value) = serde_json::from_slice::<serde_json::Value>(data) else {
            return Self::default();
        };
        let get = |name: &str, or: u64| value.get(name).and_then(|v| v.as_u64()).unwrap_or(or);
        let accent = match get("accent", 0) {
            1 => 0x86dfbe,
            2 => 0xc4a4ff,
            3 => 0xc83c55,
            4 => get("custom_accent_rgb", 0x8eb9ff) as u32 & 0xffffff,
            _ => 0x8eb9ff,
        };
        Self {
            accent: Some(0xff000000 | accent),
            hover: match get("hover_style", 1) {
                0 => Hover::Off,
                2 => Hover::Drop,
                _ => Hover::Classic,
            },
            strength: [0.08, 0.14, 0.22][get("hover_strength", 0).min(2) as usize],
            pace: [1.7, 1.0, 0.5][get("hover_speed", 1).min(2) as usize],
            tint: match get("hover_colour", 0) {
                1 => accent,
                2 => 0x8eb9ff,
                3 => 0x86dfbe,
                4 => 0xc4a4ff,
                5 => 0xff6f86,
                _ => 0xffffff,
            },
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn damaged_values_are_repaired_one_by_one() {
        let s = Settings::parse(br#"{"zoom":5000,"accent":"x","width":3,"language":"en","new":1}"#);
        assert_eq!(
            (s.zoom, s.accent, s.width, s.language.as_str()),
            (200, 0, 860, "en")
        );
        assert_eq!(Settings::parse(b"{"), Settings::default());
    }
    #[test]
    fn island_choices_are_followed() {
        let look = Look::parse(
            br#"{"accent":4,"custom_accent_rgb":1193046,"hover_style":2,"hover_colour":1}"#,
        );
        assert_eq!(
            (look.accent, look.tint, look.hover),
            (Some(0xff123456), 0x123456, Hover::Drop)
        );
        assert_eq!(Look::parse(b"{"), Look::default());
    }
}
