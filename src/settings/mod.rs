//! Persistent application settings.

pub use crate::i18n::Language;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnimationLevel {
    Off,
    Subtle,
    #[default]
    Full,
}

impl AnimationLevel {
    pub const ALL: [Self; 3] = [Self::Off, Self::Subtle, Self::Full];

    pub fn label(self) -> &'static str {
        match self {
            Self::Off => tr!("Tắt", "Off"),
            Self::Subtle => tr!("Nhẹ", "Subtle"),
            Self::Full => tr!("Đầy đủ", "Full"),
        }
    }

    /// Global egui animation time in seconds.
    pub fn animation_time(self) -> f32 {
        match self {
            Self::Off => 0.0,
            Self::Subtle => 0.09,
            Self::Full => 0.16,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiScale {
    Compact,
    #[default]
    Default,
    Large,
}

impl UiScale {
    pub const ALL: [Self; 3] = [Self::Compact, Self::Default, Self::Large];

    pub fn label(self) -> &'static str {
        match self {
            Self::Compact => tr!("Nhỏ", "Compact"),
            Self::Default => tr!("Mặc định", "Default"),
            Self::Large => tr!("Lớn", "Large"),
        }
    }

    pub fn factor(self) -> f32 {
        match self {
            Self::Compact => 0.9,
            Self::Default => 1.0,
            Self::Large => 1.15,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SortMode {
    #[default]
    Name,
    Windows,
    Memory,
    Cpu,
}

impl SortMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Name => tr!("Tên", "Name"),
            Self::Windows => tr!("Cửa sổ", "Windows"),
            Self::Memory => "RAM",
            Self::Cpu => "CPU",
        }
    }
}

/// A keyboard shortcut persisted as flags + a canonical key name.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HotkeyConfig {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
    pub key: String,
}

impl Default for HotkeyConfig {
    fn default() -> Self {
        Self {
            ctrl: true,
            alt: true,
            shift: false,
            win: false,
            key: "E".to_owned(),
        }
    }
}

impl HotkeyConfig {
    pub fn display(&self) -> String {
        let mut parts = Vec::new();
        if self.ctrl {
            parts.push("Ctrl");
        }
        if self.alt {
            parts.push("Alt");
        }
        if self.shift {
            parts.push("Shift");
        }
        if self.win {
            parts.push("Win");
        }
        parts.push(&self.key);
        parts.join(" + ")
    }
}

/// An application the user protected from End task all / End selected.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExclusionEntry {
    /// `path:<normalized exe path>` or `aumid:<lowercase app id>`
    pub id: String,
    pub label: String,
}

impl ExclusionEntry {
    pub fn from_path(path: &Path, label: impl Into<String>) -> Self {
        Self {
            id: format!("path:{}", crate::utils::normalized_path(path)),
            label: label.into(),
        }
    }

    pub fn from_aumid(aumid: &str, label: impl Into<String>) -> Self {
        Self {
            id: format!("aumid:{}", aumid.to_lowercase()),
            label: label.into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    // General
    pub language: Language,
    pub start_with_windows: bool,
    pub enable_tray: bool,
    pub minimize_to_tray: bool,
    pub hide_on_focus_loss: bool,
    pub remember_window_position: bool,

    // Appearance
    pub theme: ThemeMode,
    pub ui_scale: UiScale,
    pub animation_level: AnimationLevel,

    // Task management
    pub confirm_end_task: bool,
    pub confirm_end_all: bool,
    pub show_ram: bool,
    pub show_cpu: bool,
    pub show_background_apps: bool,
    pub sort_mode: SortMode,
    pub exclusion_list: Vec<ExclusionEntry>,

    // Hotkeys
    pub hotkey: HotkeyConfig,

    // Window state (logical points)
    pub window_pos: Option<(f32, f32)>,
    pub window_size: Option<(f32, f32)>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: Language::default(),
            start_with_windows: false,
            enable_tray: true,
            minimize_to_tray: true,
            hide_on_focus_loss: false,
            remember_window_position: true,
            theme: ThemeMode::Dark,
            ui_scale: UiScale::Default,
            animation_level: AnimationLevel::Full,
            confirm_end_task: true,
            confirm_end_all: true,
            show_ram: false,
            show_cpu: false,
            show_background_apps: false,
            sort_mode: SortMode::Name,
            exclusion_list: Vec::new(),
            hotkey: HotkeyConfig::default(),
            window_pos: None,
            window_size: None,
        }
    }
}

impl Settings {
    pub fn sanitize(&mut self) {
        if let Some((w, h)) = self.window_size {
            self.window_size = Some((w.clamp(320.0, 2400.0), h.clamp(380.0, 1800.0)));
        }
        if let Some((x, y)) = self.window_pos {
            if !x.is_finite() || !y.is_finite() {
                self.window_pos = None;
            }
        }
        self.exclusion_list
            .retain(|e| !e.id.trim().is_empty() && !e.label.trim().is_empty());
        self.exclusion_list
            .dedup_by(|a, b| a.id.eq_ignore_ascii_case(&b.id));
        if (!self.show_ram && self.sort_mode == SortMode::Memory)
            || (!self.show_cpu && self.sort_mode == SortMode::Cpu)
        {
            self.sort_mode = SortMode::Name;
        }
        if self.hotkey.key.trim().is_empty() {
            self.hotkey = HotkeyConfig::default();
        }
    }

    pub fn is_excluded_path(&self, path: &Path) -> Option<&ExclusionEntry> {
        let id = format!("path:{}", crate::utils::normalized_path(path));
        self.exclusion_list
            .iter()
            .find(|e| e.id.eq_ignore_ascii_case(&id))
    }

    pub fn is_excluded_aumid(&self, aumid: &str) -> Option<&ExclusionEntry> {
        let id = format!("aumid:{}", aumid.to_lowercase());
        self.exclusion_list
            .iter()
            .find(|e| e.id.eq_ignore_ascii_case(&id))
    }

    pub fn add_exclusion(&mut self, entry: ExclusionEntry) -> bool {
        if self
            .exclusion_list
            .iter()
            .any(|e| e.id.eq_ignore_ascii_case(&entry.id))
        {
            return false;
        }
        self.exclusion_list.push(entry);
        true
    }

    pub fn remove_exclusion(&mut self, id: &str) -> bool {
        let before = self.exclusion_list.len();
        self.exclusion_list
            .retain(|e| !e.id.eq_ignore_ascii_case(id));
        self.exclusion_list.len() != before
    }
}

/// Location and atomic persistence of `settings.json`.
pub struct SettingsStore {
    path: PathBuf,
}

impl SettingsStore {
    pub fn new() -> Self {
        let base = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("LOCALAPPDATA").map(PathBuf::from))
            .unwrap_or_else(std::env::temp_dir);
        Self {
            path: base.join("EndTask").join("settings.json"),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn load(&self) -> Settings {
        let mut settings = match fs::read_to_string(&self.path) {
            Ok(text) => serde_json::from_str::<Settings>(&text).unwrap_or_else(|err| {
                eprintln!(
                    "EndTask không đọc được cài đặt tại {} · {err}",
                    self.path.display()
                );
                Settings::default()
            }),
            Err(_) => Settings::default(),
        };
        settings.sanitize();
        settings
    }

    pub fn save(&self, settings: &Settings) -> std::io::Result<()> {
        if let Some(dir) = self.path.parent() {
            fs::create_dir_all(dir)?;
        }
        let text = serde_json::to_string_pretty(settings).map_err(std::io::Error::other)?;
        let tmp = self.path.with_extension("json.tmp");
        fs::write(&tmp, text)?;
        fs::rename(&tmp, &self.path)?;
        Ok(())
    }
}

impl Default for SettingsStore {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_roundtrip_keeps_values() {
        let mut s = Settings {
            language: Language::English,
            theme: ThemeMode::Dark,
            show_ram: true,
            ..Default::default()
        };
        s.hotkey.key = "F9".to_owned();
        s.exclusion_list.push(ExclusionEntry::from_path(
            Path::new(r"C:\Apps\Example.exe"),
            "Example",
        ));

        let json = serde_json::to_string(&s).unwrap();
        let back: Settings = serde_json::from_str(&json).unwrap();
        assert_eq!(back.theme, ThemeMode::Dark);
        assert_eq!(back.language, Language::English);
        assert_eq!(back.hotkey.key, "F9");
        assert_eq!(back.exclusion_list.len(), 1);
        assert!(back
            .is_excluded_path(Path::new(r"c:\apps\example.EXE"))
            .is_some());
    }

    #[test]
    fn unknown_fields_use_defaults() {
        let back: Settings = serde_json::from_str(r#"{"theme":"dark","unknown":42}"#).unwrap();
        assert_eq!(back.theme, ThemeMode::Dark);
        assert_eq!(back.language, Language::Vietnamese);
        assert!(back.minimize_to_tray);
    }

    #[test]
    fn add_remove_exclusions() {
        let mut s = Settings::default();
        assert!(s.add_exclusion(ExclusionEntry::from_path(Path::new("C:\\a.exe"), "A")));
        assert!(!s.add_exclusion(ExclusionEntry::from_path(Path::new("c:\\A.EXE"), "A")));
        assert!(s.remove_exclusion("path:c:\\a.exe"));
        assert!(s.exclusion_list.is_empty());
    }

    #[test]
    fn hotkey_display_is_stable() {
        let hk = HotkeyConfig::default();
        assert_eq!(hk.display(), "Ctrl + Alt + E");
    }
}
