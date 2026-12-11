//! Saved settings and scan history.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

use crate::fmt::Unit;
use crate::scan::{AgeBasis, ScanOptions};
use crate::sys;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Mode {
    Size,
    Alloc,
    Files,
    Percent,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum SortBy {
    Size,
    Name,
    Files,
    Changed,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum BoldMode {
    PercentOfScan,
    PercentOfParent,
    Megabytes,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub mode: Mode,
    pub sort: SortBy,
    pub unit: Unit,
    pub gradient: bool,
    pub grad_start: [u8; 3],
    pub grad_end: [u8; 3],
    pub bold_mode: BoldMode,
    pub bold_value: f64,
    pub compressed_color: bool,
    pub follow_links: bool,
    pub ext_stats: bool,
    pub owner_stats: bool,
    pub exclude_dirs: String,
    pub include_files: String,
    pub age_basis: AgeBasis,
    pub age_days: String,
    pub priority: i32,
    /// Scanning threads: 0 = automatic (up to 8).
    pub threads: u32,
    /// Count a file with several names (hard links) once. Free on Mac; on Windows it makes
    /// scans slower, so it starts off there.
    pub hard_links: bool,
    pub recent: Vec<String>,
    pub show_drives: bool,
    pub tooltips: bool,
    pub show_files: bool,
    /// Start with administrator rights when the account is an administrator.
    pub start_as_admin: bool,
    /// Ask GitHub for the newest version number when the program starts.
    pub check_updates: bool,
    /// Size of text and controls, in percent (100 = normal).
    pub ui_scale: u32,
}

/// The sizes offered in Options > Appearance: percent and name.
pub const UI_SCALES: [(u32, &str); 7] =
    [(85, "Small"), (100, "Normal"), (115, "Large"), (130, "Larger"), (150, "Extra large"), (175, "Huge"), (200, "Maximum")];

/// Name for a size in percent: "Large (115%)"; other values (set with the keyboard) show as "120%".
pub fn ui_scale_label(p: u32) -> String {
    match UI_SCALES.iter().find(|(v, _)| *v == p) {
        Some((v, n)) => format!("{n} ({v}%)"),
        None => format!("{p}%"),
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            mode: Mode::Alloc, // 0x810220: ViewType = 3 (vt_alloc)
            sort: SortBy::Size,
            unit: Unit::Mb,
            gradient: true,
            grad_start: [0xFF, 0xFF, 0x64], // 0x810220: IndicatorBarColor1 = $0064FFFF
            grad_end: [0xFF, 0x64, 0x00],   // 0x810220: IndicatorBarColor2 = $000064FF
            bold_mode: BoldMode::PercentOfScan,
            bold_value: 15.0,
            compressed_color: true,
            follow_links: false,
            ext_stats: true,
            owner_stats: false,
            exclude_dirs: String::new(),
            include_files: String::new(),
            age_basis: AgeBasis::LastChange,
            age_days: "1, 7, 30, 182, 365, 730".into(), // 0x816710
            priority: -1,
            threads: 0,
            hard_links: !cfg!(windows),
            recent: Vec::new(),
            show_drives: true,
            tooltips: true,
            show_files: false, // DefaultShowFiles
            start_as_admin: true,
            check_updates: true,
            ui_scale: 100,
        }
    }
}

fn settings_file() -> PathBuf {
    sys::data_dir().join("settings-v3.json")
}

impl Settings {
    pub fn load() -> Self {
        std::fs::read_to_string(settings_file())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        if read_only() {
            return;
        }
        let f = settings_file();
        if let Some(d) = f.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        if let Ok(s) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(f, s);
        }
    }

    pub fn age_days_list(&self) -> Vec<u32> {
        let v: Vec<u32> = self.age_days.split(|c: char| c == ',' || c.is_whitespace()).filter_map(|s| s.trim().parse().ok()).collect();
        if v.is_empty() {
            vec![1, 7, 30, 182, 365, 730]
        } else {
            v
        }
    }

    pub fn scan_options(&self) -> ScanOptions {
        let split = |s: &str| s.split(';').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect();
        ScanOptions {
            follow_links: self.follow_links,
            ext_stats: self.ext_stats,
            owner_stats: self.owner_stats,
            exclude_dirs: split(&self.exclude_dirs),
            include_files: split(&self.include_files),
            age_basis: self.age_basis,
            age_days: self.age_days_list(),
            priority: self.priority,
            threads: self.threads as usize,
            hard_links: self.hard_links,
        }
    }

    pub fn remember(&mut self, path: &str) {
        self.recent.retain(|p| !p.eq_ignore_ascii_case(path));
        self.recent.insert(0, path.to_string());
        self.recent.truncate(15);
    }
}

/// One finished scan, in the same format the earlier version saved.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub date: f64,
    pub path: String,
    pub size: u64,
    pub alloc: u64,
    pub files: u64,
    pub dirs: u64,
}

fn history_file() -> PathBuf {
    sys::data_dir().join("history.json")
}

pub fn load_history() -> Vec<HistoryEntry> {
    std::fs::read_to_string(history_file()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

pub fn add_history(e: HistoryEntry) {
    if read_only() {
        return;
    }
    let mut h = load_history();
    h.push(e);
    let skip = h.len().saturating_sub(500);
    let h: Vec<_> = h.into_iter().skip(skip).collect();
    let f = history_file();
    if let Some(d) = f.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    if let Ok(s) = serde_json::to_string(&h) {
        let _ = std::fs::write(f, s);
    }
}

static READ_ONLY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Test pictures (--screenshot) read the saved settings and history but never change them.
pub fn set_read_only() {
    READ_ONLY.store(true, std::sync::atomic::Ordering::SeqCst);
}

fn read_only() -> bool {
    READ_ONLY.load(std::sync::atomic::Ordering::SeqCst)
}

pub fn clear_history() {
    if read_only() {
        return;
    }
    let _ = std::fs::remove_file(history_file());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_size_names() {
        assert_eq!(ui_scale_label(100), "Normal (100%)");
        assert_eq!(ui_scale_label(150), "Extra large (150%)");
        assert_eq!(ui_scale_label(120), "120%");
        assert!(UI_SCALES.iter().any(|(v, _)| *v == Settings::default().ui_scale));
        assert!(UI_SCALES.windows(2).all(|w| w[0].0 < w[1].0));
    }

    #[test]
    fn an_older_settings_file_gets_normal_text_size() {
        let s: Settings = serde_json::from_str(r#"{"threads": 2}"#).unwrap();
        assert_eq!(s.ui_scale, 100);
        assert_eq!(s.threads, 2);
        let t: Settings = serde_json::from_str(r#"{"ui_scale": 130}"#).unwrap();
        assert_eq!(t.ui_scale, 130);
    }
}
