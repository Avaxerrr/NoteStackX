//! Application domain shared by adapters and the desktop shell.
#![forbid(unsafe_code)]
pub use nsx_core::{Format, Search, SearchPage, format, outline};
use serde::{Deserialize, Serialize};
use std::{
    ops::Range,
    path::{Path, PathBuf},
};
pub mod archive;
pub mod history;
pub mod printing;
pub mod rich;
pub mod updates;
pub type RichData = std::sync::Arc<rich::Rich>;
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ImportKind {
    Docx,
    Odt,
    Rtf,
    Xlsx,
}
impl ImportKind {
    pub fn detect(path: &Path) -> Option<Self> {
        match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
            "docx" => Some(Self::Docx),
            "odt" => Some(Self::Odt),
            "rtf" => Some(Self::Rtf),
            "xlsx" => Some(Self::Xlsx),
            _ => None,
        }
    }
}
mod json;
pub mod table;
pub use json::pretty_json;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct FileInfo {
    pub path: PathBuf,
    pub encoding: String,
    pub crlf: bool,
    pub stamp: String,
}
#[derive(Clone, Debug)]
pub struct Loaded {
    pub rich: Option<RichData>,
    pub file: FileInfo,
    pub text: String,
}
#[derive(Clone, Debug)]
pub struct Spelling {
    pub word: String,
    pub range: Range<usize>,
    pub suggestions: Vec<String>,
}

/// A read-only snapshot. Rendering is blocking and runs on a worker.
pub trait PdfDocument: Send + Sync + std::fmt::Debug {
    fn count(&self) -> u32;
    fn render(&self, page: u32) -> Result<Vec<u8>, String>;
}

/// Outgoing ports. Implementations are selected in the executable.
/// Blocking operations must be dispatched off the event loop.
pub trait Services: Send + Sync + 'static {
    /// Attach a non-blocking launch receiver on the owning window's UI thread.
    /// The callback returns true only when the application accepts the request.
    fn listen_launches(
        &self,
        _window: isize,
        _accept: Box<dyn FnMut(Vec<PathBuf>) -> bool + Send>,
    ) -> Result<(), String> {
        Ok(())
    }
    fn build(&self) -> updates::Build {
        updates::Build::Standard
    }
    fn check_update(&self) -> Result<Option<updates::Release>, String> {
        Err("Update checks are unavailable.".into())
    }
    fn download_update(
        &self,
        _release: &updates::Release,
        _progress: &std::sync::atomic::AtomicU64,
    ) -> Result<updates::Download, String> {
        Err("Updating this copy is unavailable.".into())
    }
    fn open_project(&self, _link: updates::Link) -> Result<(), String> {
        Err("Could not open the browser.".into())
    }
    /// Return a portable relative reference, creating a new sidecar if needed.
    fn attach_picture(
        &self,
        _note: &Path,
        _source: Option<&Path>,
        _data: &[u8],
        _extension: &str,
    ) -> Result<String, String> {
        Err("Cannot store pictures on this platform.".into())
    }
    /// Render opaque, top-down RGBA pages only as requested by the print adapter.
    fn print_styled(
        &self,
        _pages: usize,
        _size: (u32, u32),
        _render: &dyn Fn(usize) -> Vec<u8>,
    ) -> Result<bool, String> {
        Err("Printing is unavailable on this platform.".into())
    }
    fn print(&self, _pages: &[String]) -> Result<bool, String> {
        Err("Printing is unavailable on this platform.".into())
    }
    fn associations(&self, _enable: bool) -> Result<(), String> {
        Err("Explorer integration requires Windows.".into())
    }
    fn quick_note(&self, _notify: Box<dyn Fn() + Send>) -> Result<Box<dyn Send>, String> {
        Err("The global shortcut requires Windows.".into())
    }
    fn changed(&self, _file: &FileInfo) -> Result<bool, String> {
        Ok(false)
    }
    fn load(&self, path: &Path) -> Result<Loaded, String>;
    fn export_docx(
        &self,
        _path: &Path,
        _text: &str,
        _rich: Option<&rich::Rich>,
    ) -> Result<(), String> {
        Err("Word export unavailable.".into())
    }
    fn html_preview(&self, _source: &str) -> Result<String, String> {
        Err("HTML preview unavailable.".into())
    }
    fn open_pdf(&self, _path: &Path) -> Result<std::sync::Arc<dyn PdfDocument>, String> {
        Err("PDF reading requires Windows.".into())
    }
    fn save(
        &self,
        path: &Path,
        source: &str,
        previous: Option<&FileInfo>,
    ) -> Result<FileInfo, String>;
    fn save_rich(
        &self,
        _path: &Path,
        _source: &str,
        _rich: &rich::Rich,
        _previous: Option<&FileInfo>,
    ) -> Result<FileInfo, String> {
        Err("This service cannot save rich documents.".into())
    }
    fn read_picture(&self, _path: &Path) -> Result<Vec<u8>, String> {
        Err("Picture loading unavailable.".into())
    }
    /// One explicitly approved HTTPS picture, without cookies or redirects.
    fn remote_picture(&self, _url: &str) -> Result<Vec<u8>, String> {
        Err("Remote pictures unavailable.".into())
    }
    fn save_as_text(
        &self,
        _path: &Path,
        _source: &str,
        _previous: Option<&FileInfo>,
        _encoding: &str,
        _crlf: bool,
    ) -> Result<FileInfo, String> {
        Err("Text conversion is unavailable.".into())
    }
    fn language(&self, path: &Path) -> String;
    fn check(&self, text: &str, language: &str) -> Result<Vec<Spelling>, String>;
    fn recovery_degraded(&self) -> bool {
        false
    }
    fn restore(&self) -> Result<Option<String>, String>;
    fn persist(&self, json: &str) -> Result<(), String>;
    fn persist_session(&self, json: &str, encrypted: bool) -> Result<(), String> {
        if encrypted {
            return Err("Encrypted recovery is unavailable.".into());
        }
        self.persist(json)
    }
    fn recovery_encrypted(&self) -> bool {
        false
    }
    fn clear(&self) -> Result<(), String>;
    fn export_rich(&self, _path: &Path, _source: &str, _rich: &rich::Rich) -> Result<(), String> {
        Err("Rich export unavailable.".into())
    }
    fn export(&self, path: &Path, source: &str) -> Result<(), String>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Mode {
    #[default]
    Source,
    Split,
    Preview,
}

/// Logical line and intra-line offset, in logical pixels at the saved layout.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SourceOffset {
    pub line: usize,
    pub vertical: f32,
    pub horizontal: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Snapshot {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rich: Option<RichData>,
    #[serde(default)]
    pub number: u64,
    pub text: String,
    pub file: Option<FileInfo>,
    pub dirty: bool,
    pub language: String,
    #[serde(default)]
    pub manual_language: bool,
    pub mode: Mode,
    pub pinned: bool,
    pub cursor: usize,
    pub anchor: usize,
    #[serde(default)]
    pub scroll: i32,
    #[serde(default)]
    pub source_offset: Option<SourceOffset>,
    #[serde(default)]
    pub preview_offset: f32,
}
impl Default for Snapshot {
    fn default() -> Self {
        Self {
            rich: None,
            number: 0,
            text: String::new(),
            file: None,
            dirty: false,
            language: "txt".into(),
            manual_language: false,
            mode: Mode::Source,
            pinned: false,
            cursor: 0,
            anchor: 0,
            scroll: 0,
            source_offset: None,
            preview_offset: 0.,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub dark: bool,
    pub follow_system: bool,
    pub app_color: u8,
    pub accent: u8,
    pub quick_note: bool,
    pub check_updates: bool,
    pub wrap: bool,
    pub mono: bool,
    pub font_size: u16,
    pub spell_language: String,
    pub ignored: Vec<String>,
    pub auto_spell: bool,
    pub tab_width: u8,
    pub insert_spaces: bool,
    pub line_numbers: bool,
    pub show_whitespace: bool,
    pub indent_guides: bool,
    pub auto_pairs: bool,
    pub sync_scroll: bool,
    pub autosave: bool,
    pub protect_recovery: bool,
    pub shortcuts: std::collections::BTreeMap<String, String>,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            dark: false,
            follow_system: false,
            app_color: 0,
            accent: 0,
            quick_note: false,
            check_updates: false,
            wrap: true,
            mono: false,
            font_size: 16,
            spell_language: "en-US".into(),
            ignored: vec![],
            auto_spell: cfg!(windows),
            tab_width: 4,
            insert_spaces: true,
            line_numbers: true,
            show_whitespace: false,
            indent_guides: true,
            auto_pairs: true,
            sync_scroll: true,
            autosave: false,
            protect_recovery: false,
            shortcuts: Default::default(),
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Session {
    pub version: u8,
    pub tabs: Vec<Snapshot>,
    pub active: usize,
    pub prefs: Preferences,
    #[serde(default)]
    pub archive: archive::Archive,
}

impl Session {
    /// Previous readers drop unknown fields. Require a newer reader whenever
    /// doing so could discard rich content in a tab or archived version.
    pub fn required_version(&self) -> u8 {
        self.tabs
            .iter()
            .filter_map(|t| t.rich.as_ref())
            .chain(self.archive.copies().iter().filter_map(|v| v.rich.as_ref()))
            .map(|rich| rich.version())
            .max()
            .unwrap_or(1)
    }

    pub fn validate(mut self) -> Result<Self, String> {
        if self.version != self.required_version()
            || self.tabs.is_empty()
            || self.active >= self.tabs.len()
        {
            return Err("Unrecognized recovery data. Kept the original session intact.".into());
        }
        for t in &self.tabs {
            if let Some(rich) = &t.rich {
                rich.validate(&t.text)?;
            }
        }
        for c in self.archive.copies() {
            if let Some(rich) = &c.rich {
                rich.validate(&c.text)?;
            }
        }
        self.prefs.font_size = self.prefs.font_size.clamp(10, 40);
        self.prefs.tab_width = self.prefs.tab_width.clamp(1, 8);
        Ok(self)
    }
}

pub fn normalized(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}
