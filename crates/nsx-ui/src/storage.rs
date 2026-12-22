//! Non-destructive recent files, document versions and external change hints.
//! Save still verifies the on-disk fingerprint independently of the poller.
use super::*;
use nsx_application::archive::{Archive, Document, MAX_TEXT, Reason, Recorded};
use std::{
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

mod panel;

#[derive(Debug, Clone)]
pub(super) enum Action {
    Poll,
    Checked(Ticket, Result<bool, String>),
    Compare,
    Compared(
        Ticket,
        Result<(String, Option<nsx_application::RichData>), String>,
    ),
    Checkpoint,
    Restore(u64),
    Automatic,
    MoreRecent,
    ClearRecent,
    ClearHistory,
    ConfirmClear,
    Cancel,
}

#[derive(Debug, Clone)]
pub(super) struct Ticket {
    id: Id,
    rev: u64,
    file: FileInfo,
}

impl Ticket {
    pub(super) fn for_tab(t: &Tab) -> Option<Self> {
        Some(Self {
            id: t.id,
            rev: t.history.revision,
            file: t.file.clone()?,
        })
    }
    fn matches(&self, t: &Tab) -> bool {
        t.id == self.id && t.file.as_ref() == Some(&self.file)
    }
}

#[derive(Default)]
pub(super) struct State {
    pub(super) archive: Archive,
    // Capture exactly the source passed to the writer, even if the user
    // changes tabs or edits again before the save completes.
    saving: Option<(Option<String>, String, Option<nsx_application::RichData>)>,
    checking: bool,
    warning: Option<(Ticket, bool)>,
    confirm_clear: bool,
    more_recent: bool,
}

impl State {
    pub(super) fn new(mut archive: Archive) -> Self {
        archive.bound();
        Self {
            archive,
            ..Default::default()
        }
    }
    pub(super) fn cancel_save(&mut self) {
        self.saving = None
    }
    pub(super) fn clear(&mut self) {
        *self = Self::default()
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn document(t: &Tab) -> Document {
    t.file.as_ref().map_or(Document::Draft(t.number), |f| {
        Document::File(f.path.clone())
    })
}

impl App {
    pub(super) fn disk_subscription(&self) -> Subscription<Msg> {
        if self.tab().file.is_some() && !self.quitting {
            iced::time::every(Duration::from_secs(3)).map(|_| Msg::Storage(Action::Poll))
        } else {
            Subscription::none()
        }
    }
    pub(super) fn disk_warning(&self) -> Option<&'static str> {
        self.storage
            .warning
            .as_ref()
            .and_then(|(ticket, unavailable)| {
                ticket.matches(self.tab()).then_some(if *unavailable {
                    "File unavailable"
                } else {
                    "Changed on disk"
                })
            })
    }
    pub(super) fn record_path(&mut self, path: &Path) {
        if self.private {
            return;
        }
        self.storage.archive.remember(path);
        self.version_on_open(path);
    }
    fn version_on_open(&mut self, path: &Path) {
        if self.storage.archive.automatic
            && let Some(t) = self.tabs.iter().find(|t| {
                !t.history.dirty()
                    && t.file.as_ref().is_some_and(|f| f.path == path)
                    && t.chars <= MAX_TEXT
            })
        {
            self.storage.archive.record_document(
                document(t),
                Reason::Open,
                t.language.clone(),
                &t.source(),
                t.rich.clone(),
                now(),
            );
        }
    }
    pub(super) fn prepare_save(&mut self, index: usize, text: &str) {
        self.storage.saving = (!self.private
            && self.storage.archive.automatic
            && text.len() <= MAX_TEXT)
            .then(|| {
                let tab = &self.tabs[index];
                (
                    tab.manual_language.then(|| tab.language.clone()),
                    text.to_owned(),
                    tab.rich.clone(),
                )
            });
    }
    pub(super) fn record_save(&mut self, path: &Path) {
        if self.private {
            return;
        }
        self.storage.archive.remember(path);
        if self.storage.archive.automatic
            && let Some((lang, text, rich)) = self.storage.saving.take()
        {
            self.storage.archive.record_document(
                Document::File(path.into()),
                Reason::Save,
                lang.unwrap_or_else(|| self.services.language(path)),
                &text,
                rich,
                now(),
            );
        }
    }
    fn poll_disk(&mut self) -> Task<Msg> {
        let t = self.tab();
        if self.storage.checking || self.saving == Some(t.id) {
            return Task::none();
        }
        let Some(ticket) = Ticket::for_tab(t) else {
            return Task::none();
        };
        let file = ticket.file.clone();
        let service = self.services.clone();
        self.storage.checking = true;
        effects::work(
            move || service.changed(&file),
            move |r| Msg::Storage(Action::Checked(ticket.clone(), r)),
        )
    }
    fn compare_disk(&self) -> Task<Msg> {
        let Some(ticket) = Ticket::for_tab(self.tab()) else {
            return Task::none();
        };
        let path = ticket.file.path.clone();
        let service = self.services.clone();
        effects::work(
            move || service.load(&path).map(|doc| (doc.text, doc.rich)),
            move |r| Msg::Storage(Action::Compared(ticket.clone(), r)),
        )
    }
    fn compared(
        &mut self,
        ticket: Ticket,
        result: Result<(String, Option<nsx_application::RichData>), String>,
    ) -> Task<Msg> {
        if self.panel != Some(Panel::Files)
            || self.palette.is_some()
            || !ticket.matches(self.tab())
            || ticket.rev != self.tab().history.revision
            || self.saving == Some(ticket.id)
        {
            return Task::none();
        }
        let (text, rich) = match result {
            Ok(text) => text,
            Err(e) => {
                self.issue(format!("Could not read the file for comparison. {e}"));
                return Task::none();
            }
        };
        let active = self.active;
        self.add(Snapshot {
            rich,
            text,
            dirty: true,
            language: self.tabs[active].language.clone(),
            manual_language: true,
            ..Snapshot::default()
        });
        self.workspace.companion = Some(self.tab().id);
        self.workspace.disk_copy = self.workspace.companion;
        self.workspace.other_left = true;
        self.active = active;
        self.tell("Disk copy on the left, your document on the right");
        focus_editor()
    }
    fn checkpoint(&mut self) -> Recorded {
        let t = self.tab();
        if !t.stats_dirty && t.chars > MAX_TEXT {
            return Recorded::TooLarge;
        }
        let rich = t.rich.clone();
        let (document, language, text) = (document(t), t.language.clone(), t.source());
        self.storage
            .archive
            .record_document(document, Reason::Manual, language, &text, rich, now())
    }
    pub(super) fn storage_action(&mut self, a: Action) -> Task<Msg> {
        match a {
            Action::Poll => return self.poll_disk(),
            Action::Checked(ticket, result) => {
                self.storage.checking = false;
                if ticket.matches(self.tab())
                    && ticket.rev == self.tab().history.revision
                    && self.saving != Some(ticket.id)
                {
                    self.storage.warning = match result {
                        Ok(false) => None,
                        Ok(true) => Some((ticket, false)),
                        Err(_) => Some((ticket, true)),
                    };
                }
                return Task::none();
            }
            Action::Compare => return self.compare_disk(),
            Action::Compared(ticket, result) => return self.compared(ticket, result),
            _ if self.private => {
                self.tell("History is disabled in private windows");
                return Task::none();
            }
            Action::Checkpoint => {
                self.storage.confirm_clear = false;
                match self.checkpoint() {
                    Recorded::Added => {
                        self.pending = true;
                        self.tell("Checkpoint added")
                    }
                    Recorded::Unchanged => self.tell("Latest checkpoint already matches"),
                    Recorded::TooLarge => self.tell("Over 256 KiB. Use Save As for a copy."),
                }
                return Task::none();
            }
            Action::Restore(id) => {
                if let Some(c) = self.storage.archive.copies().iter().find(|c| c.id == id) {
                    self.add(Snapshot {
                        text: c.text.to_string(),
                        rich: c.rich.clone(),
                        dirty: true,
                        language: c.language.clone(),
                        manual_language: true,
                        ..Snapshot::default()
                    });
                    self.tell("Checkpoint opened as a new draft");
                    return focus_editor();
                }
                return Task::none();
            }
            Action::Automatic => {
                self.storage.archive.automatic = !self.storage.archive.automatic;
                if self.storage.archive.automatic {
                    let t = self.tab();
                    if let Some(file) = &t.file
                        && !t.history.dirty()
                    {
                        self.version_on_open(&file.path.clone());
                    }
                } else {
                    self.storage.cancel_save();
                }
            }
            Action::MoreRecent => {
                self.storage.more_recent = !self.storage.more_recent;
                return Task::none();
            }
            Action::ClearRecent => {
                self.storage.archive.clear_recent();
                self.closed.clear();
                self.storage.more_recent = false;
                self.tell("Recent list cleared. Recovery copies may still contain paths.");
            }
            Action::ClearHistory => {
                self.storage.confirm_clear = true;
                return Task::none();
            }
            Action::Cancel => {
                self.storage.confirm_clear = false;
                return Task::none();
            }
            Action::ConfirmClear if self.storage.confirm_clear => {
                self.storage.archive.clear_copies();
                self.storage.cancel_save();
                self.tell(
                    "History cleared. Previous recovery copies may still hold older entries.",
                );
            }
            Action::ConfirmClear => return Task::none(),
        }
        self.storage.confirm_clear = false;
        self.pending = true;
        Task::none()
    }
}
