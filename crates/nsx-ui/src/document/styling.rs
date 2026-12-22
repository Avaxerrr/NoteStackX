//! Keep style ranges and source at the same undo revision.
use super::*;
use nsx_application::rich::{Rich, Style};
use std::sync::Arc;

impl Tab {
    pub(crate) fn current_style(&self) -> Style {
        let Some(rich) = &self.rich else {
            return Style::default();
        };
        if let Some(s) = self.typing_style {
            return s;
        }
        let c = self.buffer.cursor();
        let start = c.selection.map_or(c.position, |p| {
            if (p.line, p.column) < (c.position.line, c.position.column) {
                p
            } else {
                c.position
            }
        });
        let mut index = start.column;
        for i in 0..start.line {
            index += self.with_line(i, str::len).unwrap_or_default() + 1;
        }
        rich.at(if c.selection.is_none() && start.column > 0 {
            index - 1
        } else {
            index
        })
    }
    pub(crate) fn set_rich(&mut self, next: Rich) {
        if self.rich.as_deref() == Some(&next) {
            return;
        }
        self.history.record(self.capture_current());
        self.rich = Some(next.into());
        self.invalidate();
    }
    pub(super) fn edit_rich(&mut self, edit: ed::Edit) {
        self.restore_scroll = false;
        let previous = self.capture_current();
        let indent = matches!(edit, ed::Edit::Indent | ed::Edit::Unindent);
        let typing = matches!(edit,ed::Edit::Insert(c) if c.is_alphabetic());
        self.buffer.perform(ed::Action::Edit(edit));
        let after = self.capture_text();
        if previous.text == after.text {
            return;
        }
        let start = previous.cursor.min(previous.anchor).min(after.cursor);
        let end = previous.cursor.max(previous.anchor);
        let inserted = after.cursor - start;
        let removed = previous
            .text
            .len()
            .saturating_sub(after.text.len().saturating_sub(inserted));
        if !indent
            && start + removed >= end
            && previous.text.get(..start) == after.text.get(..start)
            && previous.text.get(start + removed..) == after.text.get(after.cursor..)
        {
            self.apply_style_delta(
                &previous.text,
                start..start + removed,
                &after.text[start..after.cursor],
            );
        } else {
            self.restyle_replacement(&previous.text, &after.text);
        }
        self.history.record(previous);
        self.invalidate();
        if typing {
            self.typing = Some(self.buffer.cursor().position);
        }
    }
    fn apply_style_delta(&mut self, old: &str, range: Range<usize>, inserted: &str) {
        if let Some(rich) = &mut self.rich {
            let style = self.typing_style.unwrap_or_else(|| {
                rich.at(if range.is_empty() {
                    range.start.saturating_sub(1)
                } else {
                    range.start
                })
            });
            if rich.version() == 3 {
                Arc::make_mut(rich).rebase_paragraphs(old, range.clone(), inserted);
            }
            if !rich.spans.is_empty() || style != Style::default() {
                Arc::make_mut(rich).splice(range, inserted.len(), style);
            }
        }
    }
    pub(super) fn restyle_replacement(&mut self, old: &str, new: &str) {
        let prefix = old.floor_char_boundary(
            old.bytes()
                .zip(new.bytes())
                .take_while(|(a, b)| a == b)
                .count(),
        );
        let tail = old[prefix..]
            .bytes()
            .rev()
            .zip(new[prefix..].bytes().rev())
            .take_while(|(a, b)| a == b)
            .count();
        let end = old.ceil_char_boundary(old.len() - tail);
        self.apply_style_delta(
            old,
            prefix..end,
            &new[prefix..new.len() - (old.len() - end)],
        );
    }
}
