//! Desktop shell, organized as message handling, effects and views.
#![forbid(unsafe_code)]
mod actions;
mod commands;
mod design;
mod desktop;
mod document;
mod editing;
mod editor_tools;
mod effects;
mod file_options;
mod formats;
mod icons;
mod insert_picture;
mod markdown_style;
mod menus;
mod panels;
mod reader;
pub use reader::run_reader;
mod rich;
mod search;
mod spelling;
mod storage;
mod surface;
mod syntax;
mod tabs;
mod updates;
mod view;
mod visual;
mod workspace;
mod zoom;
use document::{Id, Tab};
use iced::{
    Element, Size, Subscription, Task, Theme, event, keyboard,
    widget::{operation, text_editor as ed},
    window,
};
use nsx_application::{
    FileInfo, Format, Loaded, Mode, Preferences, Search, Services, Session, Snapshot, Spelling,
};
use std::{
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

pub fn offer_private_window(error: &str) -> bool {
    rfd::MessageDialog::new()
        .set_title("NoteStackX")
        .set_description(format!(
            "{error}\n\nOpen a separate private window without session recovery?"
        ))
        .set_buttons(rfd::MessageButtons::YesNo)
        .show()
        == rfd::MessageDialogResult::Yes
}

fn prepare_fonts() {
    // Start the same OnceLock used by Iced while the window and session initialize.
    // If spawning fails the first text widget initializes it normally.
    #[cfg(windows)]
    let _ = std::thread::Builder::new().name("fonts".into()).spawn(|| {
        iced::advanced::graphics::text::font_system();
    });
}

pub fn run(services: Arc<dyn Services>, paths: Vec<PathBuf>, private: bool) {
    prepare_fonts();
    let result = iced::application(
        move || App::boot(services.clone(), paths.clone(), private),
        App::update,
        App::view,
    )
    .title(|a: &App| format!("{} — NoteStackX", a.tab().title()))
    .theme(|a: &App| {
        // Leave the native window in automatic mode so Windows continues
        // to deliver theme changes while the app follows the system.
        if a.prefs.follow_system {
            None
        } else if a.prefs.dark {
            Some(Theme::Dark)
        } else {
            Some(Theme::Light)
        }
    })
    .subscription(App::subscriptions)
    .default_font(design::ui_font())
    .window(window::Settings {
        size: Size::new(1080., 720.),
        min_size: Some(Size::new(720., 420.)),
        position: window::Position::Centered,
        decorations: false,
        icon: design::app_icon(),
        exit_on_close_request: false,
        ..Default::default()
    })
    .run();
    if let Err(error) = result {
        show_error(&error.to_string());
    }
}

pub fn show_error(error: &str) {
    rfd::MessageDialog::new()
        .set_title("NoteStackX")
        .set_description(error)
        .show();
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Menu {
    File,
    Edit,
    Format,
    View,
    Tools,
    Tabs,
    Language,
    Encoding,
    Context,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Panel {
    Find,
    Spelling,
    Settings,
    Go,
    Files,
}
#[derive(Debug, Clone)]
enum Prompt {
    Link(visual::Link),
    Close(Id),
    Convert(Format),
    Reload(Id),
    Clear,
    LeavePrivate,
    Problem(String),
}
#[derive(Debug, Clone, Copy)]
enum Win {
    Drag,
    Max,
    Min,
    Resize(window::Direction),
    Top,
}
#[derive(Debug, Clone)]
enum Msg {
    Formats(formats::Action),
    ExportWord,
    Desktop(desktop::Action),
    Updates(updates::Action),
    Win(Win),
    Quit,
    Rich(rich::Action),
    Media(rich::pictures::Action),
    Picture(insert_picture::Action),
    Visual,
    EditLink(visual::Input),
    CheckTask(Id, u64, usize),
    Tick,
    Files(file_options::Action),
    PreviewReady(Id, u64, Result<Vec<iced::widget::markdown::Item>, String>),
    Open,
    Paths(Vec<PathBuf>),
    ReaderLaunched(Result<(), String>),
    Loaded(PathBuf, Result<Loaded, String>, Option<(Id, u64)>),
    New(bool),
    Select(Id),
    Close(Id),
    Discard(Id),
    Save(bool),
    SaveNsxd,
    StartDrag(Id),
    OverTab(Id),
    DragAt(f32),
    ReleaseTab,
    PrettyJson,
    DuplicateLine,
    EditorTool(editor_tools::Action),
    Export,
    Reload(Id),
    Saved(Id, u64, Result<Option<FileInfo>, String>),
    Exported(Result<bool, String>),
    Persisted(Result<(), String>),
    Reopen,
    ReopenAt(Id),
    Duplicate,
    Pin,
    Shift(bool),
    NextTab(bool),
    Menu(Menu),
    MenuEnter(Menu),
    MenuLeave(Menu),
    MenuReady(Menu, u64),
    MenuInside(bool),
    MenuExpire(u64),
    MenuBlur,
    RightClick {
        window: iced::Point,
        editor: iced::Point,
    },
    Panel(Panel),
    SettingsScroll(f32),
    BackToSettings,
    Dismiss,
    Confirm,
    Resized(Size),
    SetDark(bool),
    AllTabs,
    Undo(bool),
    Edit(ed::Action),
    Cut,
    Copy,
    Paste,
    Pasted(Id, u64, Option<String>),
    Format(Format),
    Mode(Mode),
    Language(&'static str),
    Dark,
    Wrap,
    Mono,
    Zoom(i16),
    Focus,
    Clear,
    Find(String),
    Replacement(String),
    MatchCase,
    Whole,
    Regex,
    Locate(bool),
    Replace(bool),
    Goto(String),
    Go,
    Spell,
    AutoSpell,
    Lang(String),
    Checked(Id, u64, String, Result<Vec<Spelling>, String>),
    ContextChecked(Id, u64, String, Result<Vec<Spelling>, String>),
    Suggestion(usize, String),
    Skip(usize),
    Pick(usize),
    Link(String),
    Storage(storage::Action),
    Commands,
    Shortcuts,
    Outline,
    Compare,
    SwitchPane,
    Recent,
    LineNumbers,
    IndentGuides,
    ShowWhitespace,
    AutoPairs,
    InsertSpaces,
    TabWidth(u8),
    SyncScroll,
    Palette(commands::Action),
    Key(keyboard::Key, keyboard::Modifiers),
    Pane(Id, Box<Msg>),
    ActivatePane(Id),
    PreviewScrolled(Id, f32),
    PreviewOffset(Id, f32, f32),
    SyncSource(Id),
    Jump(Id, usize),
}
struct App {
    visual: Option<visual::Editor>,
    media_owner: Option<Id>,
    pending_picture: Option<insert_picture::Pending>,
    desktop: desktop::State,
    updates: updates::State,
    services: Arc<dyn Services>,
    tabs: Vec<Tab>,
    active: usize,
    serial: Id,
    closed: Vec<(Id, Snapshot)>,
    storage: storage::State,
    file_options: file_options::State,
    workspace: workspace::State,
    palette: Option<commands::Palette>,
    prefs: Preferences,
    private: bool,
    focus: bool,
    top: bool,
    menu: Option<Menu>,
    menus: menus::Interaction,
    panel: Option<Panel>,
    settings_scroll: f32,
    files_from_settings: bool,
    prompt: Option<Prompt>,
    notice: Option<(Instant, String)>,
    dragging: Option<tabs::Drag>,
    first_tab: usize,
    width: f32,
    height: f32,
    recovery_error: bool,
    all_tabs: bool,
    last_hit: Option<search::LastHit>,
    search_cache: Option<search::Cache>,
    search: Search,
    replacement: String,
    goto: String,
    find_status: String,
    pending: bool,
    persisting: bool,
    quitting: bool,
    last_flush: Instant,
    last_scroll: Option<Instant>,
    saving: Option<Id>,
    close_after: Option<Id>,
    previewing: Option<(Id, u64)>,
    checking: Option<Id>,
    last_edit: Instant,
}
fn focus_editor() -> Task<Msg> {
    operation::focus("document")
}
impl App {
    fn tab(&self) -> &Tab {
        &self.tabs[self.active]
    }
    fn tab_mut(&mut self) -> &mut Tab {
        &mut self.tabs[self.active]
    }
    fn boot(
        services: Arc<dyn Services>,
        paths: Vec<PathBuf>,
        mut private: bool,
    ) -> (Self, Task<Msg>) {
        let mut prompt = None;
        let recovered = if private {
            None
        } else {
            match services.restore().and_then(|json| {
                json.map(|v| {
                    serde_json::from_str::<Session>(&v)
                        .map_err(|e| e.to_string())
                        .and_then(Session::validate)
                })
                .transpose()
            }) {
                Ok(session) => session,
                Err(e) => {
                    private = true;
                    prompt = Some(Prompt::Problem(format!(
                        "Recovery could not start. This window is private. {e}"
                    )));
                    None
                }
            }
        };
        let session = recovered.unwrap_or_else(|| Session {
            version: 1,
            tabs: vec![Snapshot::default()],
            active: 0,
            prefs: Preferences::default(),
            archive: Default::default(),
        });
        let mut tabs = vec![];
        for mut s in session.tabs {
            if !s.dirty
                && let Some(info) = &s.file
            {
                match services.load(&info.path) {
                    Ok(loaded) => {
                        s.rich = loaded.rich;
                        s.text = loaded.text;
                        s.file = Some(loaded.file);
                    }
                    Err(_) => {
                        s.dirty = true;
                        prompt=Some(Prompt::Problem("An original file could not be reopened. Its last snapshot is available. Use Save As to keep it.".into()));
                    }
                }
            }
            // Only the visible tab needs a parsed Markdown tree at startup.
            // Preserve hidden tabs' source, selection and requested reading mode.
            let mode = s.mode;
            let defer = s.rich.is_none()
                && tabs.len() != session.active
                && mode != Mode::Source
                && s.language == "md";
            if defer {
                s.mode = Mode::Source;
            }
            let mut tab = Tab::from(tabs.len() as Id + 1, s);
            if defer {
                tab.mode = mode;
                tab.stats_dirty = true;
            }
            tabs.push(tab);
        }
        let now = Instant::now();
        let mut app = Self {
            visual: None,
            media_owner: None,
            pending_picture: None,
            desktop: desktop::State::default(),
            updates: updates::State::default(),
            services,
            serial: tabs
                .iter()
                .map(|t| t.number)
                .max()
                .unwrap_or(0)
                .max(tabs.len() as Id)
                .max(session.archive.last_draft_number()),
            active: session.active,
            tabs,
            closed: vec![],
            storage: storage::State::new(session.archive),
            file_options: Default::default(),
            workspace: Default::default(),
            palette: None,
            prefs: session.prefs,
            private,
            focus: false,
            top: false,
            menu: None,
            menus: menus::Interaction::default(),
            panel: None,
            settings_scroll: 0.,
            files_from_settings: false,
            prompt,
            notice: None,
            dragging: None,
            first_tab: 0,
            width: 1080.,
            height: 720.,
            recovery_error: false,
            all_tabs: false,
            last_hit: None,
            search_cache: None,
            search: Search::default(),
            replacement: String::new(),
            goto: String::new(),
            find_status: String::new(),
            pending: false,
            persisting: false,
            quitting: false,
            last_flush: now,
            last_scroll: None,
            saving: None,
            close_after: None,
            previewing: None,
            checking: None,
            last_edit: now,
        };
        app.prefs.protect_recovery = !app.private && app.services.recovery_encrypted();
        if !app.private && app.services.recovery_degraded() {
            app.pending = true;
            app.tell(
                "Recovery copies need attention. Check restored drafts and protection status.",
            );
        }
        let task = if !paths.is_empty() && app.prompt.is_some() {
            app.defer_paths(paths);
            Task::none()
        } else if paths.is_empty() {
            focus_editor()
        } else {
            app.update(Msg::Paths(paths))
        };
        app.sync_visual();
        let desktop = app.start_desktop();
        let media = app.refresh_media(false);
        (app, Task::batch([task, desktop, media]))
    }
    fn subscriptions(&self) -> Subscription<Msg> {
        Subscription::batch([
            self.disk_subscription(),
            self.theme_subscription(),
            if self.needs_tick() {
                iced::time::every(Duration::from_millis(240)).map(|_| Msg::Tick)
            } else {
                Subscription::none()
            },
            event::listen_with(|event, _, _| match event {
                iced::Event::Window(window::Event::Resized(size)) => Some(Msg::Resized(size)),
                iced::Event::Mouse(iced::mouse::Event::ButtonReleased(
                    iced::mouse::Button::Left,
                )) => Some(Msg::ReleaseTab),
                iced::Event::Window(window::Event::Unfocused) => Some(Msg::MenuBlur),
                iced::Event::Window(window::Event::CloseRequested) => Some(Msg::Quit),
                iced::Event::Window(window::Event::FileDropped(p)) => {
                    Some(Msg::Picture(insert_picture::Action::Dropped(p)))
                }
                iced::Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) => {
                    if matches!(key, keyboard::Key::Character(_)) && !modifiers.command() {
                        None
                    } else {
                        Some(Msg::Key(key, modifiers))
                    }
                }
                _ => None,
            }),
        ])
    }
    fn window(action: Win) -> Task<Msg> {
        window::oldest().and_then(move |id| match action {
            Win::Drag => window::drag(id),
            Win::Max => window::toggle_maximize(id),
            Win::Min => window::minimize(id, true),
            Win::Resize(d) => window::drag_resize(id, d),
            Win::Top => Task::none(),
        })
    }
    fn tell(&mut self, text: impl Into<String>) {
        self.notice = Some((Instant::now(), text.into()));
    }
    fn issue(&mut self, msg: impl Into<String>) {
        self.prompt = Some(Prompt::Problem(msg.into()));
    }
    fn add(&mut self, mut s: Snapshot) {
        s.number = 0;
        self.serial += 1;
        self.tabs.push(Tab::from(self.serial, s));
        self.active = self.tabs.len() - 1;
        self.panel = None;
        self.pending = true;
    }
    fn index(&self, id: Id) -> Option<usize> {
        self.tabs.iter().position(|t| t.id == id)
    }
    fn remove(&mut self, id: Id) {
        if let Some(i) = self.index(id) {
            self.file_options.forget(id);
            let t = self.tabs.remove(i);
            if !t.history.dirty() && !self.private {
                // Reopening a named tab always reads the current file. Keeping
                // its entire former source here wasted memory on large files.
                let snapshot = if let Some(file) = t.file {
                    Snapshot {
                        file: Some(file),
                        ..Snapshot::default()
                    }
                } else {
                    t.snapshot()
                };
                self.closed.push((id, snapshot));
                if self.closed.len() > 8 {
                    self.closed.remove(0);
                }
            }
            if self.tabs.is_empty() {
                self.add(Snapshot::default());
            } else if i < self.active || self.active == self.tabs.len() {
                self.active -= 1;
            }
            self.pending = true;
            self.panel = None;
        }
    }
}
#[cfg(test)]
mod session_tests;
