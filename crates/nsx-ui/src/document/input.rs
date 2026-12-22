//! Translate a single editing gesture into one undoable buffer operation.
//! Only skip or remove closers that this tab inserted automatically.
use super::*;
#[cfg(test)]
mod tests;
use iced::widget::text_editor::{Action, Edit};
use nsx_application::Preferences;
use std::sync::Arc;

#[derive(Default)]
pub(super) struct Pairs {
    at: Option<Position>,
    closers: Vec<char>,
}

fn close(c: char) -> Option<char> {
    Some(match c {
        '(' => ')',
        '[' => ']',
        '{' => '}',
        '"' | '\'' | '`' => c,
        _ => return None,
    })
}

// Cosmic Text's tab stop is fixed by the Iced editor. A literal tab still
// advances to the next visual stop when mixed with indentation spaces.
const VISUAL_TAB: usize = 8;
fn unit(p: &Preferences) -> String {
    if p.insert_spaces {
        " ".repeat(p.tab_width.clamp(1, 8).into())
    } else {
        "\t".into()
    }
}

fn escaped(s: &str) -> bool {
    s.bytes().rev().take_while(|&b| b == b'\\').count() % 2 == 1
}

fn begins_pair(c: char, before: &str, after: &str) -> bool {
    if escaped(before) {
        return false;
    }
    if matches!(c, '"' | '\'' | '`')
        && before.ends_with(|v: char| v.is_alphanumeric() || v == '_' || v == c)
    {
        return false;
    }
    after.is_empty() || after.starts_with(|v: char| v.is_whitespace() || ")]},:;".contains(v))
}

fn paste(s: String) -> Action {
    Action::Edit(Edit::Paste(Arc::new(s)))
}

impl Tab {
    pub fn configured_edit(&mut self, action: Action, p: &Preferences) {
        if self.rich.is_some() {
            self.edit(action);
            return;
        }
        if self.project_edit(&action, p)
            || self.project_input(&action)
            || self.multi_input(&action, p)
        {
            return;
        }
        let code = !matches!(self.language.as_str(), "txt" | "md");
        let cursor = self.buffer.cursor();
        let pos = cursor.position;
        let mut pairs = std::mem::take(&mut self.pairs);
        if pairs.at != Some(pos) || cursor.selection.is_some() || !p.auto_pairs || !code {
            pairs = Pairs::default();
        }
        match action {
            Action::Edit(Edit::Indent | Edit::Unindent) => {
                self.indent(cursor, p, matches!(action, Action::Edit(Edit::Unindent)));
                return;
            }
            Action::Edit(Edit::Enter) if code && cursor.selection.is_none() => {
                let (mut prefix, nested, between) = {
                    let line = self.buffer.line(pos.line).unwrap();
                    let (before, after) = line.text.split_at(pos.column);
                    let prefix = before
                        .chars()
                        .take_while(|c| matches!(c, ' ' | '\t'))
                        .collect::<String>();
                    let nested = before.trim_end().ends_with(['{', '[', '('])
                        || (self.language == "py" && before.trim_end().ends_with(':'));
                    let between = nested
                        && before
                            .chars()
                            .last()
                            .and_then(close)
                            .is_some_and(|c| after.starts_with(c));
                    (prefix, nested, between)
                };
                let tail = if between {
                    format!("\n{prefix}")
                } else {
                    String::new()
                };
                if nested {
                    prefix.push_str(&unit(p))
                }
                self.edit(paste(format!("\n{prefix}{tail}")));
                if between {
                    let inner = Position {
                        line: pos.line + 1,
                        column: prefix.len(),
                    };
                    self.move_caret(inner, inner);
                }
                return;
            }
            Action::Edit(Edit::Insert(c)) if code && p.auto_pairs => {
                if close(c).is_none() && pairs.closers.last() != Some(&c) {
                    self.edit(action);
                    pairs.at = Some(self.buffer.cursor().position);
                    self.pairs = pairs;
                    return;
                }
                let Some(line) = self.buffer.line(pos.line) else {
                    return;
                };
                let (before, after) = line.text.split_at(pos.column);
                let skip =
                    pairs.closers.last() == Some(&c) && after.starts_with(c) && !escaped(before);
                let opens = begins_pair(c, before, after);
                drop(line);
                if skip {
                    pairs.closers.pop();
                    let next = Position {
                        column: pos.column + c.len_utf8(),
                        ..pos
                    };
                    self.move_caret(next, next);
                    self.history.break_group();
                } else if let Some(end) = close(c)
                    && let Some(selection) = self.buffer.selection().filter(|s| !s.is_empty())
                {
                    let anchor = cursor.selection.unwrap();
                    let start = if (pos.line, pos.column) < (anchor.line, anchor.column) {
                        pos
                    } else {
                        anchor
                    };
                    let adjust = |p: Position| Position {
                        column: p.column + usize::from(p.line == start.line),
                        ..p
                    };
                    self.edit(paste(format!("{c}{selection}{end}")));
                    self.move_caret(adjust(pos), adjust(anchor));
                } else if let Some(end) = close(c)
                    && opens
                {
                    self.edit(paste(format!("{c}{end}")));
                    let inner = Position {
                        column: pos.column + 1,
                        ..pos
                    };
                    self.move_caret(inner, inner);
                    pairs.closers.push(end);
                } else {
                    self.edit(action);
                }
            }
            Action::Edit(Edit::Backspace) if !pairs.closers.is_empty() => {
                let empty = {
                    let line = self.buffer.line(pos.line).unwrap();
                    let (before, after) = line.text.split_at(pos.column);
                    let next = after.chars().next();
                    before.chars().next_back().and_then(close) == next
                        && next == pairs.closers.last().copied()
                };
                if empty {
                    pairs.closers.pop();
                    self.checkpoint();
                    self.buffer.perform(action);
                    self.buffer.perform(Action::Edit(Edit::Delete));
                } else {
                    self.edit(action);
                }
            }
            _ => {
                self.edit(action);
                return;
            }
        }
        pairs.at = Some(self.buffer.cursor().position);
        self.pairs = pairs;
    }

    fn indent(&mut self, cursor: Cursor, p: &Preferences, remove: bool) {
        let mut unit = unit(p);
        let pos = cursor.position;
        let anchor = cursor.selection.unwrap_or(pos);
        let width = usize::from(p.tab_width.clamp(1, 8));
        if pos == anchor && !remove {
            if p.insert_spaces {
                let line = self.buffer.line(pos.line).unwrap();
                let column = line.text[..pos.column].chars().fold(0, |n, c| {
                    n + if c == '\t' {
                        VISUAL_TAB - n % VISUAL_TAB
                    } else {
                        1
                    }
                });
                unit.truncate(width - column % width);
            }
            self.edit(paste(unit));
            return;
        }
        let (start, end) = if (pos.line, pos.column) < (anchor.line, anchor.column) {
            (pos, anchor)
        } else {
            (anchor, pos)
        };
        // A selection ending at column zero does not include that next line.
        let last = end.line - usize::from(end.line > start.line && end.column == 0);
        let mut next = pos;
        let mut other = anchor;
        let mut block = String::new();
        let mut changed = false;
        let mut last_len = 0;
        for i in start.line..=last {
            let line = self.buffer.line(i).unwrap();
            last_len = line.text.len();
            let stripped = if !remove {
                0
            } else if line.text.starts_with('\t') {
                1
            } else {
                line.text
                    .bytes()
                    .take(width)
                    .take_while(|&b| b == b' ')
                    .count()
            };
            if i > start.line {
                block.push('\n')
            }
            if !remove {
                block.push_str(&unit);
            }
            block.push_str(&line.text[stripped..]);
            changed |= !remove || stripped > 0;
            for point in [&mut next, &mut other] {
                if point.line == i {
                    point.column = if remove {
                        point.column.saturating_sub(stripped)
                    } else {
                        point.column + unit.len()
                    };
                }
            }
        }
        if changed {
            self.checkpoint();
            self.move_caret(
                Position {
                    line: start.line,
                    column: 0,
                },
                Position {
                    line: last,
                    column: last_len,
                },
            );
            self.buffer.perform(paste(block));
            self.move_caret(next, other);
        }
    }
}
