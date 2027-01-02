use super::*;

pub(super) const LOGO_WIDTH: u32 = 54;
pub(super) const TITLE_GAP: u32 = 3;
pub(super) const TAB_LEFT: u32 = LOGO_WIDTH + TITLE_GAP;

#[derive(Clone, Copy)]
pub(super) struct Drag {
    pub id: Id,
    pub x: Option<f32>,
}

impl App {
    pub(super) fn tab_room(&self) -> f32 {
        // Reserve room for the tab actions, drag area and window controls.
        (self.width - TAB_LEFT as f32 - 260.).max(185.)
    }

    // Keep visible tabs stationary when another visible tab is selected.
    pub(super) fn tab_window(&self) -> std::ops::Range<usize> {
        let slots = ((self.tab_room() / 146.) as usize).clamp(1, self.tabs.len());
        let first = self.first_tab.clamp(
            (self.active + 1).saturating_sub(slots),
            self.active.min(self.tabs.len() - slots),
        );
        first..first + slots
    }

    pub(super) fn handle_tabs(&mut self, msg: Msg) -> Task<Msg> {
        use Msg::*;
        match msg {
            StartDrag(id) => {
                self.dragging = Some(Drag { id, x: None });
                return self.update(Select(id));
            }
            DragAt(x) => {
                if let Some(drag) = &mut self.dragging {
                    drag.x = Some(x);
                }
            }
            OverTab(id) => {
                if let Some(dragging) = self.dragging
                    && let (Some(from), Some(to)) = (self.index(dragging.id), self.index(id))
                    && from != to
                    && self.tabs[from.min(to)..=from.max(to)]
                        .iter()
                        .all(|t| t.pinned == self.tabs[from].pinned)
                {
                    let tab = self.tabs.remove(from);
                    self.tabs.insert(to, tab);
                    self.active = to;
                    self.pending = true;
                }
            }
            ReleaseTab => self.dragging = None,
            New(md) => {
                self.add(Snapshot {
                    manual_language: md,
                    language: if md { "md" } else { "txt" }.into(),
                    ..Snapshot::default()
                });
                return focus_editor();
            }
            Select(id) => {
                if let Some(i) = self.index(id) {
                    self.active = i;
                    self.panel = None;
                    self.pending = true;
                    return focus_editor();
                }
            }
            NextTab(back) => {
                let n = self.tabs.len();
                let i = (self.active + if back { n - 1 } else { 1 }) % n;
                return self.update(Select(self.tabs[i].id));
            }
            Close(id) => {
                let id = if id == 0 { self.tab().id } else { id };
                if self.saving == Some(id) {
                    self.tell("Saving this document…");
                    return Task::none();
                }
                if let Some(i) = self.index(id) {
                    if self.tabs[i].history.dirty() {
                        self.active = i;
                        self.prompt = Some(Prompt::Close(id));
                    } else {
                        self.remove(id);
                        return focus_editor();
                    }
                }
            }
            Discard(id) => {
                self.prompt = None;
                self.remove(id);
                return focus_editor();
            }
            Pin => {
                self.tab_mut().pinned = !self.tab().pinned;
                let id = self.tab().id;
                self.tabs.sort_by_key(|t| !t.pinned);
                self.active = self.index(id).unwrap();
                self.pending = true;
            }
            Shift(right) => {
                let i = self.active;
                let j = if right {
                    (i + 1).min(self.tabs.len() - 1)
                } else {
                    i.saturating_sub(1)
                };
                if self.tabs[i].pinned == self.tabs[j].pinned {
                    self.tabs.swap(i, j);
                    self.active = j;
                    self.pending = true;
                }
            }
            Duplicate => {
                let mut s = self.tab().snapshot();
                s.file = None;
                s.pinned = false;
                s.dirty = !s.text.is_empty();
                self.add(s);
                return focus_editor();
            }
            Reopen => {
                if let Some((id, _)) = self.closed.last() {
                    return self.update(ReopenAt(*id));
                }
                self.tell("No recently closed tabs");
            }
            ReopenAt(id) => {
                if let Some(i) = self.closed.iter().position(|(closed, _)| *closed == id) {
                    let (_, s) = self.closed.remove(i);
                    if let Some(file) = s.file {
                        return self.read(file.path, None);
                    }
                    self.add(s);
                    return focus_editor();
                } else {
                    self.tell("No recently closed tabs");
                }
            }

            _ => unreachable!("unrouted message"),
        }
        Task::none()
    }
}
