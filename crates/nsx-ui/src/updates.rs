//! All update actions originate here, independent of the active document.
use super::*;
use crate::design::*;
use iced::{
    Center, Fill,
    widget::{button, column, container, progress_bar, row, text},
};
use nsx_application::updates::{Build, Download, Link, Notes, Release, VERSION};
use std::sync::atomic::{AtomicU64, Ordering};

const BUNDLED: &str = include_str!("../../../docs/WHATS-NEW.md");
static CURRENT: std::sync::LazyLock<Notes> = std::sync::LazyLock::new(|| Notes::parse(BUNDLED));

#[test]
fn bundled_notes_fit_the_current_release() {
    assert_eq!(
        BUNDLED.lines().next(),
        Some(format!("# NoteStackX {VERSION}").as_str())
    );
    assert!(BUNDLED.lines().any(|line| line == "## Highlights"));
    assert!(BUNDLED.lines().any(|line| line == "## Full release notes"));
    assert!(!CURRENT.highlights.is_empty());
    assert!(!BUNDLED.contains("Also available since"));
    let bullets: Vec<_> = BUNDLED
        .lines()
        .skip_while(|line| *line != "## Highlights")
        .skip(1)
        .take_while(|line| !line.starts_with('#'))
        .filter_map(|line| line.strip_prefix("- "))
        .collect();
    assert_eq!(
        CURRENT.highlights, bullets,
        "Keep every highlight short enough for the preview"
    );
}

#[derive(Debug, Clone, Copy)]
pub(super) enum NotesPanel {
    Current,
    Available,
}

#[derive(Default)]
pub(super) struct State {
    pub visible: bool,
    license_open: bool,
    current_expanded: bool,
    available_expanded: bool,
    phase: Phase,
    request: u64,
    error: Option<String>,
}
#[derive(Default)]
enum Phase {
    #[default]
    Idle,
    Checking,
    Checked(Option<Arc<Release>>),
    Downloading(Arc<Release>, Arc<AtomicU64>),
    Ready(Arc<Release>, Download),
    Applying,
    Applied(String),
}
impl State {
    pub fn downloading(&self) -> bool {
        matches!(self.phase, Phase::Downloading(..))
    }
    pub fn applying(&self) -> bool {
        matches!(self.phase, Phase::Applying)
    }
    fn can_check(&self) -> bool {
        matches!(self.phase, Phase::Idle | Phase::Checked(_))
    }
}
#[derive(Debug, Clone)]
pub(super) enum Action {
    Show,
    Check,
    Checked(u64, Result<Option<Arc<Release>>, String>),
    Auto,
    License,
    ToggleNotes(NotesPanel),
    Fetch,
    Fetched(u64, Result<Download, String>),
    Apply,
    Applied(u64, Result<String, String>),
    Discard,
    Open(Link),
    Opened(Result<(), String>),
}
fn msg(action: Action) -> Msg {
    Msg::Updates(action)
}
impl App {
    pub(super) fn update_release(&mut self, action: Action) -> Task<Msg> {
        use Action::*;
        let service = self.services.clone();
        let state = &mut self.updates;
        match action {
            Show => {
                state.visible = true;
                self.desktop.dictionary = false;
                self.files_from_settings = false;
                if self.panel != Some(Panel::Settings) {
                    self.settings_scroll = 0.;
                }
                self.panel = Some(Panel::Settings);
                self.focus = false;
                self.close_menu();
                return operation::snap_to("sidebar", operation::RelativeOffset::START);
            }
            Check if state.can_check() => {
                state.request = state.request.wrapping_add(1);
                let request = state.request;
                state.available_expanded = false;
                state.phase = Phase::Checking;
                state.error = None;
                return effects::work(
                    move || service.check_update().map(|r| r.map(Arc::new)),
                    move |r| msg(Checked(request, r)),
                );
            }
            Checked(id, result)
                if id == state.request && matches!(state.phase, Phase::Checking) =>
            {
                match result {
                    Ok(release) => {
                        let available = release.as_ref().is_some_and(|v| v.newer());
                        state.phase = Phase::Checked(release);
                        if available && (!state.visible || self.panel != Some(Panel::Settings)) {
                            self.tell("Update available · View → About & updates");
                        }
                    }
                    Err(e) => {
                        state.phase = Phase::Idle;
                        state.error = Some(e);
                    }
                }
            }
            Auto if !self.private => {
                self.prefs.check_updates = !self.prefs.check_updates;
                self.pending = true;
            }
            ToggleNotes(which) => {
                let expanded = match which {
                    NotesPanel::Current => &mut state.current_expanded,
                    NotesPanel::Available => &mut state.available_expanded,
                };
                *expanded = !*expanded;
            }
            License => state.license_open = !state.license_open,
            Fetch if !self.private => {
                let Phase::Checked(Some(release)) = &state.phase else {
                    return Task::none();
                };
                if !release.newer() || release.asset.is_none() {
                    return Task::none();
                }
                let offer = release.clone();
                let progress = Arc::new(AtomicU64::new(0));
                state.phase = Phase::Downloading(offer.clone(), progress.clone());
                state.request = state.request.wrapping_add(1);
                let request = state.request;
                state.error = None;
                return effects::work(
                    move || service.download_update(&offer, &progress),
                    move |r| msg(Fetched(request, r)),
                );
            }
            Fetched(id, result) if id == state.request => {
                let Phase::Downloading(offer, _) = &state.phase else {
                    return Task::none();
                };
                match result {
                    Ok(file) if !self.private => state.phase = Phase::Ready(offer.clone(), file),
                    Ok(_) => state.phase = Phase::Idle,
                    Err(e) => {
                        state.phase = Phase::Checked(Some(offer.clone()));
                        state.error = Some(e);
                    }
                }
            }
            Discard if matches!(state.phase, Phase::Ready(..)) => {
                state.phase = Phase::Idle;
                state.error = None;
            }
            Apply if !self.private => {
                let Phase::Ready(offer, file) = &state.phase else {
                    return Task::none();
                };
                let version = offer.version.to_string();
                let file = file.clone();
                state.phase = Phase::Applying;
                let request = state.request;
                return effects::work(
                    move || file.apply().map(|_| version),
                    move |r| msg(Applied(request, r)),
                );
            }
            Applied(id, result) if id == state.request && state.applying() => match result {
                Ok(version) => {
                    state.phase = Phase::Applied(version);
                    self.tell(if service.build() == Build::Installed {
                        "Setup opened. Close NoteStackX and continue in Setup."
                    } else {
                        "Update installed. Close and reopen NoteStackX."
                    });
                }
                Err(e) => {
                    state.phase = Phase::Idle;
                    state.error = Some(e);
                }
            },
            Open(link) => {
                return effects::work(move || service.open_project(link), |r| msg(Opened(r)));
            }
            Opened(Err(e)) => self.tell(e),
            _ => {}
        }
        Task::none()
    }

    pub(super) fn updates_view(&self, p: Palette) -> El<'_> {
        use Action::*;
        let state = &self.updates;
        let project = |title: &'static str, link| {
            button(
                row![
                    icon("link", p.accent, 15.),
                    label(title, 14, p.ink),
                    gap(),
                    icon("chevron", p.dim, 14.)
                ]
                .align_y(Center)
                .spacing(8),
            )
            .width(Fill)
            .padding([7, 5])
            .style(move |_, s| base(p, s, false))
            .on_press(msg(Open(link)))
        };
        let name = format!(
            "v{VERSION}  ·  {}  ·  {}",
            self.services.build().label(),
            std::env::consts::ARCH
        );
        let mut content = column![
            row![
                logo(35.),
                column![
                    text("NoteStackX").font(strong()).size(19).color(p.ink),
                    label(name, 12, p.dim)
                ]
                .spacing(3)
            ]
            .align_y(Center)
            .spacing(11),
            project("By Avaxerrr", Link::Developer),
            line(p),
            section(p, "Updates"),
        ]
        .spacing(10);
        match &state.phase {
            Phase::Idle => {}
            Phase::Checking => {
                content = content.push(label("Checking GitHub releases…", 14, p.dim))
            }
            Phase::Checked(None) => {
                content = content.push(label("No stable releases published yet.", 14, p.dim))
            }
            Phase::Checked(Some(r)) if !r.newer() => {
                content = content.push(label("You’re up to date.", 14, p.good))
            }
            Phase::Checked(Some(r)) => {
                content = content.push(label(
                    format!("Version {} available", r.version),
                    16,
                    p.good,
                ));
                content = content.push(notes_card(
                    p,
                    &r.notes,
                    r.notes_link(),
                    NotesPanel::Available,
                    state.available_expanded,
                ));
                if let Some(a) = &r.asset
                    && !self.private
                    && cfg!(all(windows, target_arch = "x86_64"))
                {
                    content = content.push(pill(
                        p,
                        format!("Download  ·  {:.1} MiB", a.size as f64 / 1048576.),
                        msg(Fetch),
                        true,
                    ));
                } else {
                    content = content.push(label(
                        "Use Release history for manual downloads.",
                        13,
                        p.dim,
                    ));
                }
            }
            Phase::Downloading(release, progress) => {
                let size = release.asset.as_ref().map_or(1, |a| a.size);
                let pct = 100. * progress.load(Ordering::Relaxed).min(size) as f32 / size as f32;
                content = content
                    .push(label(
                        format!("Downloading {}  ·  {pct:.0}%", release.version),
                        14,
                        p.ink,
                    ))
                    .push(progress_bar(0.0..=100., pct).girth(5));
            }
            Phase::Ready(r, _) if r.build == Build::Installed => {
                content=content.push(label(format!("Setup {} verified",r.version),15,p.good))
                    .push(label("Open setup, close NoteStackX normally, then choose Upgrade in the setup window.",13,p.dim))
                    .push(row![pill(p,"Open setup",msg(Apply),true),pill(p,"Discard",msg(Discard),false)].spacing(6));
            }
            Phase::Ready(r, _) => {
                content=content.push(label(format!("Version {} downloaded", r.version),15,p.good))
                    .push(label("SHA-256 matches GitHub. Applying replaces this executable and keeps a backup beside it. Reopen the app to use the update.",13,p.dim))
                    .push(row![pill(p,"Apply update",msg(Apply),true),pill(p,"Discard",msg(Discard),false)].spacing(6));
            }
            Phase::Applying => content = content.push(label("Applying update…", 14, p.ink)),
            Phase::Applied(_) if self.services.build() == Build::Installed => {
                content = content.push(label(
                    "Close NoteStackX and finish the upgrade in Setup.",
                    14,
                    p.ink,
                ));
            }
            Phase::Applied(v) => {
                content = content.push(label(
                    format!("Version {v} installed. Close and reopen NoteStackX to start it."),
                    14,
                    p.good,
                ))
            }
        }
        if let Some(error) = &state.error {
            content = content.push(label(error, 13, p.ink));
        }
        if state.can_check() {
            content = content.push(pill(p, "Check for updates", msg(Check), true));
            if !self.private {
                content = content
                    .push(toggle(p, "Check at startup", self.prefs.check_updates, msg(Auto)))
                    .push(label("Checks public GitHub releases. You choose when to download and apply updates.", 12, p.dim));
            } else {
                content = content.push(label(
                    "Private windows can only check public releases manually.",
                    12,
                    p.dim,
                ));
            }
        }
        content = content
            .push(project("Release history", Link::Releases))
            .push(line(p))
            .push(section(p, "What’s new"))
            .push(notes_card(
                p,
                &CURRENT,
                Link::current_notes(),
                NotesPanel::Current,
                state.current_expanded,
            ))
            .push(project("GitHub repository", Link::Project))
            .push(project("Report an issue", Link::Issues))
            .push(line(p))
            .push(pill(
                p,
                if state.license_open {
                    "Hide MIT License"
                } else {
                    "MIT License"
                },
                msg(License),
                state.license_open,
            ));
        if state.license_open {
            content = content.push(label(include_str!("../../../LICENSE").trim(), 13, p.ink));
        }
        sidebar(self, p, "sync", "About & updates", content.into())
    }
}

fn notes_card(
    p: Palette,
    notes: &Notes,
    link: Link,
    which: NotesPanel,
    expanded: bool,
) -> El<'static> {
    const PREVIEW: usize = 3;
    let mut lines = column![].spacing(7);
    if matches!(which, NotesPanel::Current) {
        lines = lines.push(
            text(format!("Version {VERSION}"))
                .font(strong())
                .size(14)
                .color(p.ink),
        );
    }
    let count = if expanded {
        notes.highlights.len()
    } else {
        PREVIEW
    };
    for item in notes.highlights.iter().take(count) {
        lines = lines.push(row![label("•", 13, p.accent), label(item, 13, p.ink)].spacing(7));
    }
    if notes.highlights.len() > PREVIEW {
        lines = lines.push(pill(
            p,
            if expanded { "Show less" } else { "Show more" },
            msg(Action::ToggleNotes(which)),
            false,
        ));
    }
    if matches!(which, NotesPanel::Available)
        && let Some(notice) = &notes.notice
    {
        lines = lines.push(
            container(
                column![
                    text("Before updating")
                        .font(strong())
                        .size(13)
                        .color(p.accent),
                    label(notice, 13, p.ink)
                ]
                .spacing(4),
            )
            .padding(8)
            .width(Fill)
            .style(move |_| surface(p.tint, 6.)),
        );
    }
    lines = lines.push(
        button(
            row![
                icon("link", p.accent, 14.),
                label("Full release notes", 13, p.accent)
            ]
            .spacing(6)
            .align_y(Center),
        )
        .padding([3, 0])
        .style(move |_, s| base(p, s, false))
        .on_press(msg(Action::Open(link))),
    );
    container(lines)
        .width(Fill)
        .padding(11)
        .style(move |_| card(p))
        .into()
}
