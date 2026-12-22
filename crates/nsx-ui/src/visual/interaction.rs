use super::*;
use rich::Action;

impl App {
    pub(crate) fn selected_picture(&self) -> Option<usize> {
        self.visual
            .as_ref()
            .map_or_else(|| self.tab().media.selected, |v| v.tab.media.selected)
    }
    pub(crate) fn visual_picture(&mut self, action: Action) -> Task<Msg> {
        let Some(v) = &mut self.visual else {
            return Task::none();
        };
        match action {
            Action::SelectPicture {
                tab,
                revision,
                index,
                menu,
            } if v.tab.id == tab
                && v.tab.history.revision == revision
                && index < v.picture_ranges.len() =>
            {
                let at = v.picture_ranges[index].start;
                let pos = position(&v.map.raw, at);
                self.tabs[self.active].move_caret(pos, pos);
                v.set_cursor(self.tabs[self.active].buffer.cursor());
                v.tab.media.selected = Some(index);
                if let Some(point) = menu {
                    self.menus.origin = point;
                    self.menu = Some(Menu::Context);
                }
            }
            Action::RemoveSelected => {
                if let Some(i) = v.tab.media.selected.take()
                    && let Some(r) = v.picture_ranges.get(i)
                    && v.revision == self.tabs[self.active].history.revision
                {
                    let mut raw = v.map.raw.clone();
                    raw.replace_range(r.clone(), "");
                    self.tabs[self.active].replace(&raw, r.start..r.start);
                    self.changed();
                }
            }
            Action::DeselectPicture => v.tab.media.selected = None,
            _ => {}
        }
        focus_editor()
    }
    pub(crate) fn check_task(&mut self, id: Id, revision: u64, at: usize) -> Task<Msg> {
        if let Some(v) = &self.visual
            && self.tab().id == id
            && self.tab().history.revision == revision
            && v.map.tasks.binary_search_by_key(&at, |r| r.start).is_ok()
        {
            let mut raw = v.map.raw.clone();
            let next = if raw.as_bytes()[at + 1] == b' ' {
                "x"
            } else {
                " "
            };
            raw.replace_range(at + 1..at + 2, next);
            let cursor = at + 3 + usize::from(raw[at + 3..].starts_with(' '));
            self.tab_mut().replace(&raw, cursor..cursor);
            self.changed();
        }
        focus_editor()
    }
}
