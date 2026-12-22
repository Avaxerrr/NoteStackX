//! Multiple insertion points use byte positions in one immutable snapshot.
//! Replacing the buffer once records one undo step for the entire gesture.
use super::*;
use ed::{Action, Edit};
use nsx_application::Preferences;
use unicode_segmentation::UnicodeSegmentation;

const MAX_EXTRA: usize = 127;
impl Tab {
    pub(crate) fn toggle_extra(&mut self, at: Position) {
        let primary = self.buffer.cursor().position;
        if at == primary {
            return;
        }
        if let Some(i) = self.extra.iter().position(|&v| v == at) {
            self.extra.remove(i);
        } else if self.extra.len() < MAX_EXTRA {
            if self.buffer.cursor().selection.is_some() {
                self.move_caret(primary, primary);
            }
            self.extra.push(at);
        }
    }

    pub(crate) fn add_adjacent(&mut self, above: bool) {
        let cursor = self.buffer.cursor().position;
        let rows = self.extra.iter().map(|p| p.line).chain([cursor.line]);
        let line = if above {
            rows.min().unwrap().saturating_sub(1)
        } else {
            rows.max().unwrap() + 1
        };
        if self.extra.iter().any(|p| p.line == line) || cursor.line == line {
            return;
        }
        let ordinal = self
            .with_line(cursor.line, |s| s[..cursor.column].graphemes(true).count())
            .unwrap_or_default();
        let Some(column) = self.with_line(line, |s| {
            s.grapheme_indices(true)
                .nth(ordinal)
                .map_or(s.len(), |(index, _)| index)
        }) else {
            return;
        };
        self.toggle_extra(Position { line, column });
    }

    pub(super) fn multi_input(&mut self, action: &Action, prefs: &Preferences) -> bool {
        if self.extra.is_empty() || matches!(action, Action::Scroll { .. }) {
            return false;
        }
        if matches!(action, Action::Move(_)) {
            let mut points = std::mem::take(&mut self.extra);
            let primary = self.buffer.cursor().position;
            for p in &mut points {
                self.move_caret(*p, *p);
                self.edit(action.clone());
                *p = self.buffer.cursor().position;
            }
            self.move_caret(primary, primary);
            self.edit(action.clone());
            let at = self.buffer.cursor().position;
            points.sort_by_key(|p| (p.line, p.column));
            points.dedup();
            points.retain(|p| *p != at);
            self.extra = points;
            return true;
        }
        let Action::Edit(edit) = action else {
            self.extra.clear();
            return false;
        };
        if matches!(edit, Edit::Unindent) {
            self.extra.clear();
            return false;
        }
        self.restore_scroll = false;
        let insert = match edit {
            Edit::Paste(v) => v.to_string(),
            Edit::Enter => "\n".to_owned(),
            Edit::Indent if prefs.insert_spaces => " ".repeat(prefs.tab_width.clamp(1, 8) as usize),
            Edit::Indent => "\t".to_owned(),
            Edit::Insert(c) if !c.is_control() || matches!(c, '\t' | '\n') => c.to_string(),
            Edit::Insert(_) => return true,
            _ => String::new(),
        };
        let text = self.source();
        let primary = self.buffer.cursor().position;
        let mut points = std::mem::take(&mut self.extra);
        points.push(primary);
        points.sort_by_key(|p| (p.line, p.column));
        points.dedup();
        let mut next = String::with_capacity(text.len());
        let mut line = 0;
        let mut start = 0;
        let mut last = 0;
        let mut ends = Vec::new();
        for pos in points {
            while line < pos.line {
                start += text[start..].find('\n').expect("valid caret line") + 1;
                line += 1;
            }
            let index = start + pos.column;
            let mut range = index..index;
            match edit {
                Edit::Backspace => {
                    range.start = text[..index]
                        .char_indices()
                        .next_back()
                        .map_or(0, |(n, _)| n)
                }
                Edit::Delete => {
                    range.end += text[index..].graphemes(true).next().map_or(0, str::len)
                }
                _ => {}
            }
            if range.start >= last {
                next.push_str(&text[last..range.start]);
                next.push_str(&insert);
            }
            last = last.max(range.end);
            ends.push((next.len(), pos == primary));
        }
        next.push_str(&text[last..]);
        let end = ends.iter().find(|(_, first)| *first).unwrap().0;
        self.replace(&next, end..end);
        let mut cursor = Position { line: 0, column: 0 };
        let mut offset = 0;
        for (i, _) in ends {
            let chunk = &next[offset..i];
            if let Some((_, tail)) = chunk.rsplit_once('\n') {
                cursor.line += chunk.bytes().filter(|&b| b == b'\n').count();
                cursor.column = tail.len();
            } else {
                cursor.column += chunk.len();
            }
            offset = i;
            if i != end && self.extra.last() != Some(&cursor) {
                self.extra.push(cursor);
            }
        }
        true
    }
}
