//! Keep Iced authoritative. Capture only the replaced span for simple gestures.
//! Whole-document transforms and multi-step commands retain full checkpoints.
use super::*;
#[cfg(test)]
mod tests;
use ed::{Action, Edit};
use nsx_application::history::{Change, Location, Splice};
use std::sync::Arc;

fn here(Position { line, column }: Position) -> Location {
    Location { line, column }
}
fn pos(Location { line, column }: Location) -> Position {
    Position { line, column }
}
fn selection(c: Cursor) -> (Location, Location) {
    (here(c.position), here(c.selection.unwrap_or(c.position)))
}

impl Tab {
    pub(super) fn checkpoint(&mut self) {
        self.history.record(self.capture_current());
        self.invalidate();
    }

    pub(super) fn apply_edit(&mut self, edit: Edit) {
        let (cursor, anchor) = selection(self.buffer.cursor());
        // Avoid replaying a large selection through many middle insertions.
        if cursor.line.abs_diff(anchor.line) >= bulk::BULK_LINES
            || matches!(edit, Edit::Indent | Edit::Unindent)
            || matches!(edit, Edit::Insert(c) if c.is_control() && !matches!(c, '\n' | '\t'))
        {
            self.checkpoint();
            self.buffer.perform(Action::Edit(edit));
            return;
        }
        let typing = matches!(edit, Edit::Insert(_));
        let mut start = cursor.min(anchor);
        let mut restored_end = cursor.max(anchor);
        let mut text = self.buffer.selection().unwrap_or_default();
        let deleting = matches!(edit, Edit::Backspace | Edit::Delete);
        // Forward delete removes a grapheme, backspace removes a scalar.
        // Use the editor's resulting position and line length for both.
        let lines = self.buffer.line_count();
        let before = (deleting && cursor == anchor)
            .then(|| self.buffer.line(cursor.line).unwrap().text.into_owned());
        let counts = if cursor.line == anchor.line && lines > 1 {
            self.before_line_edit(cursor.line, before.as_deref())
        } else {
            None
        };
        self.buffer.perform(Action::Edit(edit));
        let end = here(self.buffer.cursor().position);
        if let Some(line) = before {
            start = end;
            if self.buffer.line_count() < lines {
                text.push('\n');
                restored_end = Location {
                    line: start.line + 1,
                    column: 0,
                };
            } else {
                let removed = line.len() - self.buffer.line(start.line).unwrap().text.len();
                if removed == 0 {
                    self.history.break_group();
                    return;
                }
                restored_end = Location {
                    column: start.column + removed,
                    ..start
                };
                text.push_str(&line[start.column..restored_end.column]);
            }
        }
        self.history.record_range(
            Splice {
                start,
                end,
                restored_end,
                text,
                cursor,
                anchor,
                revision: self.history.revision,
            },
            typing,
        );
        self.invalidate();
        if self.buffer.line_count() == lines && end.line == cursor.line {
            self.pending_line = counts;
        }
    }

    pub fn step(&mut self, redo: bool) {
        let revision = self.history.revision;
        let buffer = &self.buffer;
        let change = self.history.step(redo, |change| match change {
            Change::Document(_) => {
                let mut cp = capture(buffer, revision, &self.bytes);
                cp.rich = self.rich.clone();
                Change::Document(cp)
            }
            Change::Range(span) => {
                let (cursor, anchor) = selection(buffer.cursor());
                Change::Range(Splice {
                    start: span.start,
                    end: span.restored_end,
                    restored_end: span.end,
                    text: read_range(buffer, span.start, span.end),
                    cursor,
                    anchor,
                    revision,
                })
            }
        });
        match change {
            None => return,
            Some(Change::Document(old)) => {
                if self.rich.as_ref().map(|r| &r.images) != old.rich.as_ref().map(|r| &r.images) {
                    self.pictures.clear();
                    self.media.partial.clear();
                }
                self.rich = old.rich;
                self.typing_style = None;
                self.bytes.set(old.text.len());
                self.buffer = bulk::content(&old.text);
                self.locate(&old.text, old.cursor, old.anchor);
            }
            Some(Change::Range(span)) => {
                self.move_caret(pos(span.end), pos(span.start));
                if !span.text.is_empty() {
                    self.buffer
                        .perform(Action::Edit(Edit::Paste(Arc::new(span.text))));
                } else if span.start != span.end {
                    self.buffer.perform(Action::Edit(Edit::Delete));
                }
                self.move_caret(pos(span.cursor), pos(span.anchor));
            }
        }
        self.invalidate();
    }
}

fn read_range(buffer: &Content, start: Location, end: Location) -> String {
    let mut text = String::new();
    if start != end {
        for i in start.line..=end.line {
            let line = buffer.line(i).unwrap();
            let left = if i == start.line { start.column } else { 0 };
            let right = if i == end.line {
                end.column
            } else {
                line.text.len()
            };
            if i != start.line {
                text.push('\n');
            }
            text.push_str(&line.text[left..right]);
        }
    }
    text
}
