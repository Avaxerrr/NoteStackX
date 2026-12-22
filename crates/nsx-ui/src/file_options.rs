//! Saving choices belong to a tab. Recovery protection applies to the profile.
use super::*;
use crate::design::{El, Palette, label, primary, section, toggle};
use iced::widget::column;
mod menu;
use std::collections::BTreeMap;

const ENCODINGS: [&str; 5] = [
    "UTF-8",
    "UTF-8 BOM",
    "UTF-16 LE",
    "UTF-16 BE",
    "Windows-1252",
];

#[derive(Debug, Clone)]
pub(super) enum Action {
    Autosave,
    Protection,
    Encoding(&'static str),
    Ending(bool),
    Convert,
}

#[derive(Clone, Copy)]
pub(super) struct Conversion {
    pub encoding: &'static str,
    pub crlf: bool,
}

#[derive(Default)]
pub(super) struct State {
    selection: Option<(Id, Conversion)>,
    queued: BTreeMap<Id, (u64, Instant)>,
    automatic: Option<Id>,
    closing: bool,
}

impl State {
    pub(super) fn reset_selection(&mut self) {
        self.selection = None;
    }
    pub fn wait_on_autosave(&mut self) -> bool {
        self.closing = self.automatic.is_some();
        self.closing
    }
    pub fn take_deferred_close(&mut self) -> bool {
        std::mem::take(&mut self.closing)
    }
    pub fn cancel_queued(&mut self, id: Id) {
        self.queued.remove(&id);
    }
    pub fn forget(&mut self, id: Id) {
        self.cancel_queued(id);
        if self.selection.is_some_and(|(tab, _)| tab == id) {
            self.selection = None;
        }
    }
    pub fn finish_save(&mut self, id: Id, failed: bool, saved: bool) -> bool {
        let automatic = self.automatic.take() == Some(id);
        if failed {
            // Do not reissue failed saves every tick, including edits queued
            // while waiting for an external change check.
            self.cancel_queued(id);
        }
        if !automatic && saved && self.selection.is_some_and(|(tab, _)| tab == id) {
            self.selection = None;
        }
        automatic
    }
}

impl App {
    // Only edits made with autosave enabled qualify. Never write recovered
    // drafts merely because the window opened or a preference was enabled.
    pub(super) fn queue_autosave(&mut self) {
        if self.private || !self.prefs.autosave {
            return;
        }
        let tab = self.tab();
        let id = tab.id;
        // Undo can return to the previous clean revision while a write
        // is in flight. Recheck after the new save point is installed.
        if (tab.history.dirty() && tab.file.is_some()) || self.saving == Some(id) {
            let revision = tab.history.revision;
            self.file_options
                .queued
                .insert(id, (revision, self.last_edit));
        } else {
            self.file_options.cancel_queued(id);
        }
    }

    pub(super) fn autosave_pending(&self) -> bool {
        self.prefs.autosave
            && !self.private
            && !self.quitting
            && self.prompt.is_none()
            && self.saving.is_none()
            && !self.file_options.queued.is_empty()
    }

    pub(super) fn run_autosave(&mut self) -> Task<Msg> {
        if !self.autosave_pending() {
            return Task::none();
        }
        let ready = self
            .file_options
            .queued
            .iter()
            .find(|(_, (_, at))| at.elapsed() >= Duration::from_secs(2));
        if let Some((&id, &(revision, _))) = ready {
            self.file_options.cancel_queued(id);
            if let Some(i) = self.index(id) {
                let tab = &self.tabs[i];
                if tab.file.is_some() && tab.history.dirty() && tab.history.revision == revision {
                    self.file_options.automatic = Some(id);
                    return self.save_tab(i, false, false, None);
                }
            }
        }
        Task::none()
    }

    pub(super) fn can_convert(&self) -> bool {
        let t = self.tab();
        t.rich.is_none()
            && !t
                .file
                .as_ref()
                .and_then(|f| f.path.extension())
                .is_some_and(|ext| {
                    ext.eq_ignore_ascii_case("nsx") || ext.eq_ignore_ascii_case("nsxd")
                })
    }

    pub(super) fn conversion(&self) -> Conversion {
        let t = self.tab();
        if let Some((id, c)) = self.file_options.selection
            && id == t.id
        {
            return c;
        }
        let file = t.file.as_ref();
        Conversion {
            encoding: file
                .and_then(|f| ENCODINGS.into_iter().find(|&e| e == f.encoding))
                .unwrap_or("UTF-8"),
            crlf: file.map_or(cfg!(windows), |f| f.crlf),
        }
    }

    pub(super) fn file_action(&mut self, action: Action) -> Task<Msg> {
        match action {
            Action::Autosave if !self.private => {
                self.prefs.autosave = !self.prefs.autosave;
                self.file_options.queued.clear();
                self.pending = true;
            }
            Action::Protection if !self.private && cfg!(windows) => {
                if self.persisting {
                    self.tell("Checkpoint in progress. Try again in a moment.");
                } else {
                    self.prefs.protect_recovery = !self.prefs.protect_recovery;
                    self.pending = true;
                    return self.persist();
                }
            }
            Action::Encoding(encoding) if self.can_convert() => {
                self.file_options.selection = Some((
                    self.tab().id,
                    Conversion {
                        encoding,
                        ..self.conversion()
                    },
                ));
            }
            Action::Ending(crlf) if self.can_convert() => {
                self.file_options.selection = Some((
                    self.tab().id,
                    Conversion {
                        crlf,
                        ..self.conversion()
                    },
                ));
            }
            Action::Convert if self.can_convert() => {
                return self.save_tab(self.active, true, false, Some(self.conversion()));
            }
            _ => {}
        }
        Task::none()
    }

    pub(super) fn save_settings(&self, p: Palette) -> El<'_> {
        let mut c = column![].spacing(8);
        if !self.private {
            c = c.push(toggle(
                p, "Autosave original files", self.prefs.autosave,
                Msg::Files(Action::Autosave)
            )).push(label(
                "Writes named files two seconds after editing. Untitled notes stay in recovery.",
                12,
                p.dim
            ));
            if self.services.build() == nsx_application::updates::Build::Portable {
                c = c.push(label("Portable recovery stays beside the app unless NSX_DATA_DIR is set. Leave encryption off to move drafts between Windows accounts.", 12, p.dim));
            }
            if cfg!(windows) {
                let status = if self.recovery_error {
                    "Protection status uncertain. Save your work and check recovery."
                } else if self.services.recovery_degraded()
                    || self.services.recovery_encrypted() != self.prefs.protect_recovery
                {
                    "Changing protection on both recovery copies…"
                } else if self.prefs.protect_recovery {
                    "Windows protects drafts and history. Reopen them on this PC with this account."
                } else {
                    "Drafts and history are unencrypted. Encryption ties recovery to this Windows account."
                };
                c = c
                    .push(toggle(
                        p,
                        "Encrypt recovery",
                        self.prefs.protect_recovery,
                        Msg::Files(Action::Protection),
                    ))
                    .push(label(
                        status,
                        12,
                        if self.recovery_error { p.danger } else { p.dim },
                    ));
            }
        }
        c.into()
    }
}
