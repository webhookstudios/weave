//! Persistent user preferences, recent files, OCR defaults, and QuickSign profiles.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ViewMode {
    Single,
    Continuous,
    Facing,
    Book,
    OrganizerGrid,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum ZoomMode {
    Custom(f32),
    FitPage,
    FitWidth,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SidebarTab {
    Tools,
    FillSign,
    Forms,
    Pages,
    Bookmarks,
    Comments,
    Signatures,
    Attachments,
    Layers,
    Search,
    Accessibility,
    Tags,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RecentFile {
    pub path: String,
    pub name: String,
    pub pinned: bool,
    pub last_opened: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum SignaturePayload {
    Drawn {
        strokes: Vec<Vec<[f32; 2]>>,
        color: [f32; 3],
    },
    Typed {
        text: String,
        color: [f32; 3],
    },
    Image {
        png_base64: String,
        width: u32,
        height: u32,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedSignature {
    pub id: u64,
    pub label: String,
    pub is_initials: bool,
    pub payload: SignaturePayload,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OcrPrefs {
    pub dpi: f32,
    pub language: String,
    pub engine: String,
    pub output_mode: String,
    pub skip_text_pages: bool,
    pub auto_rotate: bool,
    pub deskew: bool,
    pub denoise: bool,
    pub binarize: bool,
}

impl Default for OcrPrefs {
    fn default() -> Self {
        Self {
            dpi: 300.0,
            language: "en".to_string(),
            engine: "ocrs".to_string(),
            output_mode: "searchable".to_string(),
            skip_text_pages: true,
            auto_rotate: false,
            deskew: false,
            denoise: false,
            binarize: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub width: f32,
    pub height: f32,
    pub theme: String,
    pub scheme: String,
    pub accent: String,
    pub apply_to_all: bool,
    pub ribbon_collapsed: bool,
    pub sidebar_open: bool,
    pub sidebar_width: f32,
    pub sidebar_tab: SidebarTab,
    pub default_view: ViewMode,
    pub default_zoom: ZoomMode,
    pub author_name: String,
    pub recent_files: Vec<RecentFile>,
    pub saved_signatures: Vec<SavedSignature>,
    pub next_sig_id: u64,
    pub ocr: OcrPrefs,
    pub assistant_open: bool,
    pub assistant_provider: String,
    pub assistant_model: String,
    pub assistant_address: String,
    pub assistant_auto: bool,
    pub lock_fill_sign_on_save: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            width: 1320.0,
            height: 860.0,
            theme: "sedge".to_string(),
            scheme: "system".to_string(),
            accent: String::new(),
            apply_to_all: true,
            ribbon_collapsed: false,
            sidebar_open: true,
            sidebar_width: 260.0,
            sidebar_tab: SidebarTab::Pages,
            default_view: ViewMode::Continuous,
            default_zoom: ZoomMode::FitWidth,
            author_name: default_author(),
            recent_files: Vec::new(),
            saved_signatures: Vec::new(),
            next_sig_id: 1,
            ocr: OcrPrefs::default(),
            assistant_open: false,
            assistant_provider: String::new(),
            assistant_model: String::new(),
            assistant_address: String::new(),
            assistant_auto: false,
            lock_fill_sign_on_save: false,
        }
    }
}

fn default_author() -> String {
    std::env::var("USER")
        .or_else(|_| std::env::var("USERNAME"))
        .unwrap_or_else(|_| "User".to_string())
}

#[derive(Clone, Debug)]
pub struct Paths {
    pub config: PathBuf,
}

impl Paths {
    pub fn get() -> Self {
        let base = if let Some(dir) = std::env::var_os("WEAVE_PROFILE_DIR").filter(|v| !v.is_empty()) {
            PathBuf::from(dir)
        } else {
            dirs::config_dir()
                .unwrap_or_else(|| PathBuf::from("."))
                .join("weave")
        };
        Self {
            config: base.join("settings.json"),
        }
    }
}

impl Settings {
    pub fn load(path: &Path) -> Self {
        let mut s = fs::read_to_string(path)
            .ok()
            .and_then(|raw| serde_json::from_str::<Self>(&raw).ok())
            .unwrap_or_default();
        s.sync_from_shared();
        s
    }

    pub fn sync_from_shared(&mut self) {
        if self.apply_to_all
            && let Some(shared) = sedge_kit::SharedTheme::load()
            && shared.apply_to_all
        {
            self.theme = shared.theme;
            self.scheme = shared.scheme;
            self.accent = shared.accent;
        }
    }

    pub fn push_to_shared(&self) {
        if self.apply_to_all {
            let shared = sedge_kit::SharedTheme {
                theme: self.theme.clone(),
                scheme: self.scheme.clone(),
                accent: self.accent.clone(),
                apply_to_all: true,
            };
            shared.save();
        }
    }

    pub fn save(&self, path: &Path) {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = fs::write(path, json);
        }
        self.push_to_shared();
    }

    pub fn record_recent(&mut self, path: &Path, now_secs: i64) {
        let path_str = path.to_string_lossy().into_owned();
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| path_str.clone());
        let was_pinned = self
            .recent_files
            .iter()
            .find(|r| r.path == path_str)
            .is_some_and(|r| r.pinned);
        self.recent_files.retain(|r| r.path != path_str);
        self.recent_files.insert(
            0,
            RecentFile {
                path: path_str,
                name,
                pinned: was_pinned,
                last_opened: now_secs,
            },
        );
        self.recent_files.sort_by_key(|r| !r.pinned);
        if self.recent_files.len() > 24 {
            let mut trimmed = Vec::with_capacity(24);
            for item in self.recent_files.drain(..) {
                if item.pinned || trimmed.len() < 24 {
                    trimmed.push(item);
                }
            }
            self.recent_files = trimmed;
        }
    }
}
