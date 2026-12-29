//! Desktop preferences and integration. External work goes through Services.
use super::*;
use crate::design::*;
use iced::{
    Center, Fill,
    widget::{button, column, container, row},
};
mod launches;
mod print;
pub(super) use print::Preview;

#[derive(Default)]
pub(super) struct State {
    pub pdf: Option<crate::formats::Pdf>,
    pub pdf_request: u64,
    launches: launches::Launches,
    pub dictionary: bool,
    pub collapsed: std::collections::BTreeSet<Group>,
    query: String,
    listener: Option<Box<dyn Send>>,
    registering: bool,
    pub preview: Option<Preview>,
    preparing: bool,
    pub printing: bool,
    print_error: Option<String>,
}

#[derive(Clone, Debug)]
pub(super) enum Action {
    #[cfg(windows)]
    Listening(Result<(), String>),
    #[cfg(any(windows, test))]
    Launch(Vec<PathBuf>),
    Follow,
    Tone(iced::theme::Mode),
    Accent(u8),
    AppColor(u8),
    ToggleGroup(Group),
    Dictionary,
    Query(String),
    Add,
    Forget(String),
    Register(bool),
    Registered(bool, Result<(), String>),
    Shortcut,
    Capture,
    Preview,
    TextPreview,
    Prepared(Id, u64, Result<Arc<print::Pages>, String>),
    Page(isize),
    Print,
    Printed(Result<bool, String>),
    ExitPreview,
}

mod colors;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Group {
    Appearance,
    Editor,
    Code,
    Spelling,
    Windows,
    Saving,
    Recovery,
}

fn tone(mode: iced::theme::Mode) -> Msg {
    Msg::Desktop(Action::Tone(mode))
}

impl App {
    pub(super) fn theme_subscription(&self) -> Subscription<Msg> {
        if self.prefs.follow_system {
            iced::system::theme_changes().map(tone)
        } else {
            Subscription::none()
        }
    }
    pub(super) fn start_desktop(&mut self) -> Task<Msg> {
        let mut tasks = vec![];
        #[cfg(windows)]
        if !self.private {
            tasks.push(self.listen_launches());
        }
        if self.prefs.follow_system {
            tasks.push(iced::system::theme().map(tone));
        }
        if self.prefs.check_updates && !self.private {
            tasks.push(self.update_release(updates::Action::Check));
        }
        if self.prefs.quick_note && !self.private {
            tasks.push(self.listen_quick_note());
        }
        Task::batch(tasks)
    }
    fn listen_quick_note(&mut self) -> Task<Msg> {
        let (sender, rx) = iced::futures::channel::mpsc::unbounded();
        match self.services.quick_note(Box::new(move || {
            let _ = sender.unbounded_send(());
        })) {
            Ok(listener) => {
                self.desktop.listener = Some(listener);
                Task::run(rx, |_| Msg::Desktop(Action::Capture))
            }
            Err(e) => {
                self.prefs.quick_note = false;
                self.tell(e);
                Task::none()
            }
        }
    }
    pub(super) fn remember_word(&mut self, word: &str) {
        let folded = word.to_lowercase();
        if self
            .prefs
            .ignored
            .iter()
            .any(|w| w.to_lowercase() == folded)
        {
            return;
        }
        self.prefs.ignored.push(word.into());
        self.prefs.ignored.sort_by_cached_key(|s| s.to_lowercase());
        for tab in &mut self.tabs {
            tab.spelling.retain(|e| e.word.to_lowercase() != folded);
        }
        self.pending = true;
    }
    pub(super) fn desktop_action(&mut self, a: Action) -> Task<Msg> {
        use Action::*;
        match a {
            #[cfg(windows)]
            Listening(Err(error)) => self.tell(error),
            #[cfg(windows)]
            Listening(Ok(())) => {}
            #[cfg(any(windows, test))]
            Launch(paths) => return self.receive_launch(paths),
            Tone(mode) => {
                if self.prefs.follow_system && mode != iced::theme::Mode::None {
                    self.prefs.dark = mode == iced::theme::Mode::Dark;
                }
            }
            Follow => {
                self.prefs.follow_system = !self.prefs.follow_system;
                self.pending = true;
                if self.prefs.follow_system {
                    return iced::system::theme().map(tone);
                }
            }
            Accent(n) if (n as usize) < ACCENTS.len() => {
                self.prefs.accent = n;
                self.pending = true;
            }
            AppColor(n) if (n as usize) < BASES.len() => {
                self.prefs.app_color = n;
                self.pending = true;
            }
            ToggleGroup(group) => {
                if !self.desktop.collapsed.remove(&group) {
                    self.desktop.collapsed.insert(group);
                }
            }
            AppColor(_) | Accent(_) => {}
            Dictionary => {
                self.close_menu();
                if self.panel != Some(Panel::Settings) {
                    self.settings_scroll = 0.;
                }
                self.files_from_settings = false;
                self.panel = Some(Panel::Settings);
                self.updates.visible = false;
                self.desktop.dictionary = true;
                self.desktop.query.clear();
                return Task::batch([
                    operation::focus("dictionary"),
                    operation::snap_to("sidebar", operation::RelativeOffset::START),
                ]);
            }
            Query(s) => self.desktop.query = s.chars().take(100).collect(),
            Add => {
                let word = self.desktop.query.trim().to_owned();
                if word.is_empty() || word.chars().any(|c| c.is_whitespace() || c.is_control()) {
                    self.tell("Enter one word without spaces.");
                } else {
                    self.remember_word(&word);
                    self.desktop.query.clear();
                }
            }
            Forget(word) => {
                self.prefs.ignored.retain(|w| w != &word);
                self.pending = true;
                for t in &mut self.tabs {
                    t.inspected = None;
                }
            }
            Shortcut => {
                self.prefs.quick_note = !self.prefs.quick_note;
                self.pending = true;
                if self.prefs.quick_note {
                    return self.listen_quick_note();
                }
                self.desktop.listener = None;
            }
            Capture => {
                if self.desktop.listener.is_none() {
                    return Task::none();
                }
                let raise = Self::raise_window();
                if self.prompt.is_some() || self.desktop.preview.is_some() {
                    return raise;
                }
                self.palette = None;
                self.panel = None;
                self.close_menu();
                return Task::batch([raise, self.update(Msg::New(false))]);
            }
            Register(enable) => {
                if !self.desktop.registering {
                    self.desktop.registering = true;
                    let services = self.services.clone();
                    return effects::work(
                        move || services.associations(enable),
                        move |r| Msg::Desktop(Registered(enable, r)),
                    );
                }
            }
            Registered(enable, r) => {
                self.desktop.registering = false;
                match r {
                    Ok(()) => self.tell(if enable {
                        "Registered with Explorer. Choose Open with on a file."
                    } else {
                        "Removed the Open with entries."
                    }),
                    Err(e) => self.tell(e),
                }
            }
            Preview | TextPreview | Prepared(..) | Print | Printed(_) | Page(_) | ExitPreview => {
                return self.print_action(a);
            }
        }
        Task::none()
    }
    pub(super) fn desktop_settings(&self, p: Palette) -> El<'_> {
        use Action::*;
        let mut content = column![].spacing(8);
        if cfg!(windows) {
            let actions = row![
                pill(p, "Register", Msg::Desktop(Register(true)), false),
                pill(p, "Remove", Msg::Desktop(Register(false)), false)
            ]
            .spacing(8);
            content = content
                .push(toggle(
                    p,
                    "Quick note  ·  Ctrl+Alt+N",
                    self.prefs.quick_note,
                    Msg::Desktop(Shortcut),
                ))
                .push(label(
                    "While running, open a new tab from any app.",
                    12,
                    p.dim,
                ))
                .push(label("Explorer · Open with", 14, p.ink));
            if self.services.build() == nsx_application::updates::Build::Installed {
                content = content.push(label("Run NoteStackX Setup again to change registration. Choose defaults in Windows Settings → Apps → Default apps.", 12, p.dim));
            } else {
                content = content
                    .push(label("Register this copy for .txt, .md, .nsx and .nsxd. You choose the default in Windows.", 12, p.dim))
                    .push(actions);
            }
        }
        content.into()
    }
    pub(super) fn dictionary_view(&self, p: Palette) -> El<'_> {
        use Action::*;
        let query = self.desktop.query.trim().to_lowercase();
        let mut list = column![
            label(
                "Ignored words are shared by all tabs. Remove one to check it again.",
                13,
                p.dim
            ),
            field(p, "Find or add a word", &self.desktop.query)
                .id("dictionary")
                .on_input(|s| Msg::Desktop(Query(s)))
                .on_submit(Msg::Desktop(Add)),
            row![
                label(
                    format!(
                        "{} {}",
                        self.prefs.ignored.len(),
                        if self.prefs.ignored.len() == 1 {
                            "word"
                        } else {
                            "words"
                        }
                    ),
                    13,
                    p.dim
                ),
                gap(),
                primary(p, "Add", Msg::Desktop(Add))
            ]
            .align_y(Center),
            line(p)
        ]
        .spacing(8);
        for word in self
            .prefs
            .ignored
            .iter()
            .filter(|w| w.to_lowercase().contains(&query))
            .take(100)
        {
            list = list.push(
                row![
                    container(label(word, 14, p.ink)).width(Fill),
                    tool(
                        p,
                        "close",
                        "Remove word",
                        Msg::Desktop(Forget(word.clone())),
                        false
                    )
                ]
                .align_y(Center),
            );
        }
        if self.prefs.ignored.len() > 100 {
            list = list.push(label(
                "Showing up to 100 words. Type to narrow the list.",
                12,
                p.dim,
            ));
        }
        sidebar(self, p, "spell", "Personal dictionary", list.into())
    }
}
