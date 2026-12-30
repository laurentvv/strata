//! Persistent settings, stored as JSON in the user config dir.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum SortKey {
    Name,
    #[default]
    Size,
    Alloc,
    Percent,
    Files,
    Folders,
    Modified,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ViewKind {
    #[default]
    Tree,
    Treemap,
    Chart,
    Types,
    Largest,
    Oldest,
    Duplicates,
    Compare,
    Cleanup,
    Age,
    /// Windows' own big files and folders that are easy to overlook.
    System,
    /// Files deleted from a drive that its file system still describes.
    Deleted,
}

impl ViewKind {
    /// Views that have nothing to show while a scan runs (they work on the finished tree, or on a run of their own):
    /// a scan must never start in one of them, or the user watches an empty page.
    pub fn needs_finished_scan(self) -> bool {
        matches!(self, ViewKind::Cleanup | ViewKind::Age | ViewKind::System | ViewKind::Duplicates | ViewKind::Compare)
    }
}

/// Unit used to display sizes everywhere (tree, status bar, views, exports).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Units {
    #[default]
    Auto,
    Bytes,
    KB,
    MB,
    GB,
    TB,
}

impl Units {
    pub const ALL: [Units; 6] = [Units::Auto, Units::Bytes, Units::KB, Units::MB, Units::GB, Units::TB];

    pub fn to_u8(self) -> u8 {
        self as u8
    }

    pub fn from_u8(v: u8) -> Units {
        Units::ALL.get(v as usize).copied().unwrap_or_default()
    }
}

/// Which size drives the "% of parent" bar and the default sort.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum SizeMode {
    #[default]
    Size,
    Allocated,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Theme {
    /// Follow the Windows app theme (light elsewhere).
    #[default]
    Auto,
    Light,
    Dark,
}

impl Theme {
    /// Effective darkness given the system preference.
    pub fn is_dark(self, system_dark: bool) -> bool {
        match self {
            Theme::Auto => system_dark,
            Theme::Light => false,
            Theme::Dark => true,
        }
    }
}

/// Windows "apps use dark theme" preference (`AppsUseLightTheme` == 0); false when unknown.
#[cfg(windows)]
pub fn system_dark() -> bool {
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
    let key: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize\0".encode_utf16().collect();
    let val: Vec<u16> = "AppsUseLightTheme\0".encode_utf16().collect();
    let (mut data, mut size) = (1u32, 4u32);
    // SAFETY: both names are NUL-terminated; `data`/`size` are valid out pointers for a DWORD.
    let rc = unsafe { RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), val.as_ptr(), RRF_RT_REG_DWORD, std::ptr::null_mut(), &mut data as *mut u32 as *mut _, &mut size) };
    rc == 0 && data == 0
}

#[cfg(not(windows))]
pub fn system_dark() -> bool {
    false
}

/// Last window geometry (logical points); `None` until the first save.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub struct WindowGeom {
    pub w: f32,
    pub h: f32,
    pub x: Option<f32>,
    pub y: Option<f32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub last_path: String,
    /// Excluded paths (absolute).
    pub excludes: Vec<String>,
    pub sort: SortKey,
    pub sort_desc: bool,
    pub view: ViewKind,
    /// Language code ("fr", "en") or "auto" to follow the system language.
    pub language: String,
    pub fast_ntfs: bool,
    pub units: Units,
    pub show_allocated: bool,
    /// Show the Files / Folders / Last Modified columns.
    pub details: bool,
    /// Columns the user switched off in "Configure columns" (Name is always shown).
    pub hidden_cols: Vec<SortKey>,
    /// Decimals shown for sizes (0..=3).
    pub decimals: u8,
    /// Hide folders that hold nothing at all.
    pub hide_empty: bool,
    /// Relaunch elevated at start-up (UAC prompt) so protected folders can be read.
    pub always_admin: bool,
    /// Tell the user, on the start page and after a scan, what may be missing when Strata does not run
    /// as administrator.
    pub warn_not_admin: bool,
    /// Ask GitHub, once a day at start-up, whether a newer release exists (off unless the user turns it on).
    pub check_updates: bool,
    /// When that was last done (Unix seconds, 0 = never).
    pub last_update_check: i64,
    /// A release the user chose not to be told about again.
    pub skip_update_version: String,
    /// Proportional map docked under the tree.
    pub show_map: bool,
    /// Height of the docked map panel in points (0 = automatic).
    pub map_height: f32,
    /// Map docked on the right instead of under the tree.
    pub map_right: bool,
    /// Folder levels drawn below the shown folder (1..=4).
    pub map_levels: u8,
    pub map_unique_files: bool,
    pub map_headers: bool,
    pub map_legend: bool,
    pub map_labels: bool,
    /// Colour the files of the map by file category.
    pub map_by_type: bool,
    /// Add the free space of the drive as a tile (when the map shows a drive root).
    pub map_free: bool,
    pub size_mode: SizeMode,
    pub theme: Theme,
    pub window: Option<WindowGeom>,
    /// Tree column widths by column (the last, flexible column is not stored).
    pub col_widths: Vec<(SortKey, f32)>,
    /// Most recently scanned roots, newest first.
    pub recent: Vec<String>,
    /// Folder / file paths the user asked Clean-up never to offer again (normalised case-insensitively on Windows).
    pub cleanup_ignored: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            last_path: String::new(),
            excludes: Vec::new(),
            sort: SortKey::Alloc,
            sort_desc: true,
            view: ViewKind::Tree,
            language: "auto".into(),
            fast_ntfs: false,
            units: Units::Auto,
            show_allocated: true,
            details: true,
            hidden_cols: Vec::new(),
            decimals: 1,
            hide_empty: false,
            always_admin: false,
            warn_not_admin: true,
            check_updates: false,
            last_update_check: 0,
            skip_update_version: String::new(),
            show_map: true,
            map_height: 0.0,
            map_right: false,
            map_levels: 4,
            map_unique_files: false,
            map_headers: true,
            map_legend: true,
            map_labels: true,
            map_by_type: true,
            map_free: false,
            size_mode: SizeMode::Allocated,
            theme: Theme::Auto,
            window: None,
            col_widths: Vec::new(),
            recent: Vec::new(),
            cleanup_ignored: Vec::new(),
        }
    }
}

/// Put `path` first in the recent list (case-insensitive de-duplication, at most `max` entries).
pub fn push_recent(list: &mut Vec<String>, path: &str, max: usize) {
    let key = |s: &str| s.trim_end_matches(['\\', '/']).to_lowercase();
    list.retain(|p| key(p) != key(path));
    list.insert(0, path.to_string());
    list.truncate(max);
}

/// Name of the marker file that switches Strata to portable mode when it sits next to the program.
pub const PORTABLE_MARKER: &str = "strata.portable";

/// Data folder of a portable install: `strata-data` next to `exe`, when the marker file is there too.
pub fn portable_dir(exe: &Path) -> Option<PathBuf> {
    let dir = exe.parent()?;
    dir.join(PORTABLE_MARKER).is_file().then(|| dir.join("strata-data"))
}

/// Portable mode (marker file next to the program): `strata-data` beside it. Otherwise
/// `%APPDATA%\strata` on Windows, `$XDG_CONFIG_HOME` or `~/.config` elsewhere.
pub fn config_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::current_exe().ok().and_then(|e| portable_dir(&e)) {
        return Some(dir);
    }
    let base = if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
    };
    base.map(|b| b.join("strata"))
}

pub fn default_path() -> Option<PathBuf> {
    config_dir().map(|d| d.join("settings.json"))
}

/// Load settings; a missing or corrupt file yields the defaults.
pub fn load_from(path: &Path) -> Settings {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_to(path: &Path, s: &Settings) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let json = serde_json::to_string_pretty(s).map_err(std::io::Error::other)?;
    // Write then rename so a crash never leaves a truncated file; include the PID so concurrent
    // instances do not race on the same temporary file.
    let tmp = path.with_extension(format!("json.{}.tmp", std::process::id()));
    std::fs::write(&tmp, json)?;
    if let Err(e) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn views_that_need_a_finished_scan_are_the_analysis_ones() {
        for v in [ViewKind::Cleanup, ViewKind::Age, ViewKind::System, ViewKind::Duplicates, ViewKind::Compare] {
            assert!(v.needs_finished_scan(), "{v:?}");
        }
        for v in [ViewKind::Tree, ViewKind::Treemap, ViewKind::Chart, ViewKind::Types, ViewKind::Largest, ViewKind::Oldest] {
            assert!(!v.needs_finished_scan(), "{v:?}");
        }
    }

    #[test]
    fn the_update_check_is_off_by_default_and_never_happened() {
        let s = Settings::default();
        assert!(!s.check_updates, "no network request unless the user turns it on");
        assert_eq!(s.last_update_check, 0);
        assert!(s.skip_update_version.is_empty());
    }

    #[test]
    fn roundtrip() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("sub/settings.json");
        let s = Settings {
            last_path: "C:\\Data".into(),
            excludes: vec!["C:\\Data\\tmp".into()],
            sort: SortKey::Modified,
            sort_desc: false,
            view: ViewKind::Treemap,
            language: "fr".into(),
            fast_ntfs: true,
            units: Units::MB,
            show_allocated: false,
            details: false,
            hidden_cols: vec![SortKey::Folders],
            decimals: 2,
            hide_empty: true,
            always_admin: true,
            warn_not_admin: false,
            check_updates: true,
            last_update_check: 1_700_000_000,
            skip_update_version: "0.3.0".into(),
            show_map: false,
            map_height: 0.0,
            map_right: true,
            map_levels: 2,
            map_unique_files: true,
            map_headers: false,
            map_legend: false,
            map_labels: false,
            map_by_type: false,
            map_free: true,
            size_mode: SizeMode::Allocated,
            theme: Theme::Dark,
            window: Some(WindowGeom { w: 900.0, h: 600.0, x: Some(10.0), y: None }),
            recent: vec![r"C:\Data".into(), r"D:\x".into()],
            col_widths: vec![(SortKey::Name, 321.0), (SortKey::Size, 77.5)],
            cleanup_ignored: vec![r"C:\Data\keep_target".into()],
        };
        save_to(&p, &s).unwrap();
        assert_eq!(load_from(&p), s);
    }

    #[test]
    fn missing_corrupt_and_partial_files_fall_back() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("s.json");
        assert_eq!(load_from(&p), Settings::default());
        std::fs::write(&p, "{ not json").unwrap();
        assert_eq!(load_from(&p), Settings::default());
        std::fs::write(&p, r#"{"last_path":"X:\\","unknown_future_field":1}"#).unwrap();
        let s = load_from(&p);
        assert_eq!(s.last_path, "X:\\");
        assert_eq!(s.language, "auto");
        assert_eq!(s.units, Units::Auto);
        assert!(s.show_allocated);
        assert!(s.sort_desc);
    }

    #[test]
    fn theme_auto_follows_the_system() {
        assert_eq!(Settings::default().theme, Theme::Auto);
        assert!(Theme::Auto.is_dark(true) && !Theme::Auto.is_dark(false));
        assert!(Theme::Dark.is_dark(false) && !Theme::Light.is_dark(true));
        let _ = system_dark(); // must not panic whatever the registry holds
    }

    #[test]
    fn recent_list_dedups_and_caps() {
        let mut v = vec![];
        for p in ["C:\\a", "C:\\b", "c:\\A\\", "C:\\c"] {
            push_recent(&mut v, p, 3);
        }
        assert_eq!(v, ["C:\\c", "c:\\A\\", "C:\\b"]);
    }

    #[test]
    fn units_u8_roundtrip() {
        for u in Units::ALL {
            assert_eq!(Units::from_u8(u.to_u8()), u);
        }
        assert_eq!(Units::from_u8(200), Units::Auto);
    }

    #[test]
    fn portable_mode_needs_the_marker_next_to_the_program() {
        let d = tempfile::tempdir().unwrap();
        let exe = d.path().join("strata.exe");
        assert_eq!(portable_dir(&exe), None, "no marker: normal install");
        std::fs::write(d.path().join(PORTABLE_MARKER), "").unwrap();
        assert_eq!(portable_dir(&exe), Some(d.path().join("strata-data")));
    }

    #[test]
    fn config_dir_is_app_specific() {
        if let Some(d) = config_dir() {
            assert!(d.ends_with("strata"));
        }
    }
}
