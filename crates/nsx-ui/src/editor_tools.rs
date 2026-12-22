//! Editor-only actions shared by the command palette, menus and viewport.
use super::*;

#[derive(Clone, Copy, Debug)]
pub(super) enum Action {
    Fold(Option<usize>),
    Expand,
    Above,
    Below,
    Toggle(ed::Position),
    Single,
}

impl App {
    pub(super) fn editor_tool(&mut self, action: Action) -> Task<Msg> {
        use Action::*;
        if self.tab().mode == Mode::Preview || self.tab().rich.is_some() {
            self.tell("Switch to plain text or a code tab to use this command");
            return Task::none();
        }
        let t = self.tab_mut();
        match action {
            Fold(line) => {
                let row = line.unwrap_or_else(|| t.buffer.cursor().position.line);
                if matches!(t.language.as_str(), "txt" | "md") || !t.toggle_fold(row) {
                    self.tell("Place the cursor on the first line of a code block");
                }
            }
            Expand => t.unfold(),
            Single => t.extra.clear(),
            _ => {
                t.unfold();
                match action {
                    Above => t.add_adjacent(true),
                    Below => t.add_adjacent(false),
                    Toggle(pos) => t.toggle_extra(pos),
                    _ => unreachable!(),
                }
            }
        }
        focus_editor()
    }
}
