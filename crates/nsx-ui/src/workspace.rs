//! Two source panes share the existing tabs. Only one tab receives typing.
//! Preview synchronization uses the rendered source scroll fraction.
use super::*;
#[derive(Default)]
pub(super) struct State {
    pub companion: Option<Id>,
    pub disk_copy: Option<Id>,
    pub other_left: bool,
    pub pending: Option<Id>,
    preview_target: Option<(Id, f32)>,
}

impl App {
    pub(super) fn reconcile_panes(&mut self, before: Id) {
        let active = self.tab().id;
        if let Some(other) = self.workspace.companion {
            if other == active && before != active && self.index(before).is_some() {
                self.workspace.companion = Some(before);
                self.workspace.other_left = !self.workspace.other_left;
            } else if self.index(other).is_none() || other == active {
                self.workspace.companion = None;
            }
            if self.workspace.companion.is_some() && self.tab().mode != Mode::Source {
                self.tab_mut().mode = Mode::Source;
                self.tab_mut().preview.clear();
            }
        }
        if self.workspace.companion.is_none() {
            self.workspace.disk_copy = None;
        }
        if before != active {
            self.workspace.preview_target = None;
            self.tab_mut().restore_preview = self.tab().mode != Mode::Source;
            if self.tab().mode != Mode::Source && self.tab().stats_dirty {
                self.tab_mut().refresh();
            }
        }
    }
    pub fn linked(&self) -> bool {
        self.prefs.sync_scroll
            && self.tab().mode == Mode::Split
            && self.workspace.companion.is_none()
    }
    pub(super) fn restore_reading_position(&mut self) -> Task<Msg> {
        let t = self.tab_mut();
        if !t.restore_preview || t.mode == Mode::Source {
            return Task::none();
        }
        t.restore_preview = false;
        operation::scroll_to(
            "reading-pane",
            operation::AbsoluteOffset {
                x: 0.,
                y: t.preview_offset,
            },
        )
    }

    pub(super) fn sync_source_later(&mut self) -> Task<Msg> {
        let id = self.tab().id;
        if !self.linked() || self.tab().restore_preview || self.workspace.pending == Some(id) {
            return Task::none();
        }
        self.workspace.pending = Some(id);
        Task::perform(
            async { tokio::time::sleep(Duration::from_millis(24)).await },
            move |_| Msg::SyncSource(id),
        )
    }
    pub(super) fn pane_action(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::SwitchPane => {
                if let Some(other) = self.workspace.companion {
                    return self.update(Msg::Select(other));
                }
                return focus_editor();
            }
            Msg::Compare => {
                if self.workspace.companion.take().is_none() {
                    if self.tabs.len() < 2 {
                        self.tell("Open a second tab to compare documents");
                        return Task::none();
                    }
                    let index = if self.active == 0 { 1 } else { self.active - 1 };
                    self.workspace.other_left = index < self.active;
                    self.workspace.companion = Some(self.tabs[index].id);
                    self.tab_mut().mode = Mode::Source;
                    self.tab_mut().preview.clear();
                    self.panel = None;
                    self.pending = true;
                }
                return focus_editor();
            }
            Msg::ActivatePane(id) => {
                if self.workspace.companion == Some(id) {
                    return self.update(Msg::Select(id));
                }
            }
            Msg::Pane(id, boxed) => {
                if self.tab().id == id {
                    return self.update(*boxed);
                }
                if self.workspace.companion != Some(id) {
                    return Task::none();
                }
                let Some(i) = self.index(id) else {
                    return Task::none();
                };
                match *boxed {
                    Msg::Edit(ed::Action::Scroll { lines }) => {
                        self.tabs[i].edit(ed::Action::Scroll { lines });
                        self.last_scroll = Some(Instant::now());
                    }
                    Msg::Edit(
                        ed::Action::Click(_) | ed::Action::SelectWord | ed::Action::SelectLine,
                    )
                    | Msg::EditorTool(_)
                    | Msg::RightClick { .. } => {
                        self.active = i;
                        self.ensure_source();
                        let task = self.dispatch(*boxed);
                        return Task::batch([task, focus_editor()]);
                    }
                    _ => {}
                }
            }
            Msg::Jump(id, line) if self.tab().id == id && line < self.tab().buffer.line_count() => {
                self.ensure_source();
                let pos = ed::Position { line, column: 0 };
                self.tab_mut().move_caret(pos, pos);
                self.pending = true;
                return Task::batch([focus_editor(), self.sync_source_later()]);
            }
            Msg::SyncSource(id) => {
                if self.workspace.pending != Some(id) {
                    return Task::none();
                }
                self.workspace.pending = None;
                if self.linked() && self.tab().id == id {
                    let y = self.tab().viewport.get();
                    if y.is_finite() {
                        self.workspace.preview_target = Some((id, y));
                        return operation::snap_to(
                            "reading-pane",
                            operation::RelativeOffset { x: 0., y },
                        );
                    }
                }
            }
            Msg::PreviewScrolled(id, y)
                if self.linked() && self.tab().id == id && y.is_finite() =>
            {
                if self.workspace.pending == Some(id) {
                    return Task::none();
                }
                if self
                    .workspace
                    .preview_target
                    .take()
                    .is_some_and(|(i, v)| i == id && (v - y).abs() < 0.002)
                {
                    return Task::none();
                }
                let t = self.tab_mut();
                let delta = y.clamp(0., 1.) - t.viewport.get();
                let lines = (delta * t.scroll_range.get()).round() as i32;
                if lines != 0 {
                    t.edit(ed::Action::Scroll { lines });
                    self.last_scroll = Some(Instant::now());
                }
            }
            _ => {}
        }
        Task::none()
    }
}
