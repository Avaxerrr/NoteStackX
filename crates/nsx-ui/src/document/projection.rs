//! A fold is a disposable view over the full editor. Only navigation and
//! scrolling act on this view. Selections spanning hidden text reveal it
//! before any edit can affect it.
use super::*;

pub(super) struct Projection {
    display: Content,
    rows: Vec<usize>,
    collapsed: Vec<Range<usize>>,
}

fn section(text: &str, line: usize) -> Option<Range<usize>> {
    let mut lines = text.split('\n').enumerate().skip(line);
    let (_, head) = lines.next()?;
    if head.trim().is_empty() {
        return None;
    }
    let indent = head.len() - head.trim_start().len();
    let mut end = line;
    for (i, row) in lines {
        if row.trim().is_empty() {
            continue;
        }
        if row.len() - row.trim_start().len() <= indent {
            break;
        }
        end = i;
    }
    if end == line {
        // Unindented C-style blocks and multiline arrays.
        let close = match head.trim_end().chars().next_back()? {
            '{' => '}',
            '[' => ']',
            '(' => ')',
            _ => return None,
        };
        let row = text
            .split('\n')
            .enumerate()
            .skip(line + 1)
            .find(|(_, s)| s.trim_start().starts_with(close))?;
        end = row.0 - 1;
    }
    (end > line).then_some(line + 1..end + 1)
}

impl Tab {
    pub(crate) fn collapsed(&self) -> bool {
        self.projection.is_some()
    }

    pub(crate) fn display(&self) -> &Content {
        self.projection
            .as_ref()
            .map_or(&self.buffer, |p| &p.display)
    }

    pub(crate) fn original_line(&self, row: usize) -> usize {
        self.projection
            .as_ref()
            .and_then(|p| p.rows.get(row))
            .copied()
            .unwrap_or(row)
    }

    pub(crate) fn folded(&self, line: usize) -> bool {
        self.projection
            .as_ref()
            .is_some_and(|p| p.collapsed.iter().any(|r| r.start == line + 1))
    }

    pub(crate) fn unfold(&mut self) {
        self.projection = None;
    }

    pub(crate) fn toggle_fold(&mut self, line: usize) -> bool {
        let text = self.source();
        let Some(range) = section(&text, line) else {
            return false;
        };
        self.restore_scroll = false;
        let mut collapsed = self
            .projection
            .take()
            .map(|p| p.collapsed)
            .unwrap_or_default();
        let pos = Position { line, column: 0 };
        self.move_caret(pos, pos);
        if let Some(idx) = collapsed.iter().position(|r| r.start == range.start) {
            collapsed.remove(idx);
        } else {
            collapsed.retain(|r| r.end <= range.start || r.start >= range.end);
            collapsed.push(range);
            collapsed.sort_by_key(|r| r.start);
        }
        if collapsed.is_empty() {
            return true;
        }
        let mut rows = Vec::new();
        let mut visible = String::new();
        let mut ranges = collapsed.iter().peekable();
        for (i, row) in text.split('\n').enumerate() {
            if ranges.peek().is_some_and(|r| i >= r.end) {
                ranges.next();
            }
            if ranges.peek().is_some_and(|r| r.contains(&i)) {
                continue;
            }
            if !rows.is_empty() {
                visible.push('\n');
            }
            visible.push_str(row);
            rows.push(i);
        }
        let mut display = bulk::content(&visible);
        display.move_to(Cursor {
            position: Position {
                line: rows.partition_point(|&r| r < line),
                column: 0,
            },
            selection: None,
        });
        self.projection = Some(Projection {
            display,
            rows,
            collapsed,
        });
        true
    }

    // Keep folds through ordinary edits without regenerating the entire view.
    // Only the authoritative editor handles the command and records history.
    pub(super) fn project_edit(
        &mut self,
        action: &ed::Action,
        prefs: &nsx_application::Preferences,
    ) -> bool {
        let ed::Action::Edit(edit) = action else {
            return false;
        };
        let Some(mut projection) = self.projection.take() else {
            return false;
        };
        let cursor = self.buffer.cursor();
        let pos = cursor.position;
        let row = projection.display.cursor().position.line;
        let before_lines = self.buffer.line_count();
        let same_line = cursor.selection.is_none_or(|a| a.line == pos.line);
        if cursor.selection.is_none() {
            // A destructive join across a hidden boundary first reveals the text.
            let joins_previous = matches!(edit, ed::Edit::Backspace)
                && pos.column == 0
                && row > 0
                && projection.rows[row - 1] + 1 < pos.line;
            let joins_next = matches!(edit, ed::Edit::Delete)
                && projection.collapsed.iter().any(|r| r.start == pos.line + 1)
                && self.with_line(pos.line, str::len) == Some(pos.column);
            if joins_previous || joins_next {
                return true;
            }
        }
        self.configured_edit(action.clone(), prefs);
        let after = self.buffer.cursor();
        if same_line
            && before_lines == self.buffer.line_count()
            && after.position.line == pos.line
            && after.selection.is_none_or(|a| a.line == pos.line)
            && !matches!(edit, ed::Edit::Indent | ed::Edit::Unindent)
        {
            let width = projection.display.line(row).unwrap().text.len();
            let text = self.buffer.line(pos.line).unwrap().text.into_owned();
            if width > 0 || !text.is_empty() {
                projection.display.move_to(Cursor {
                    position: Position {
                        line: row,
                        column: width,
                    },
                    selection: (width > 0).then_some(Position {
                        line: row,
                        column: 0,
                    }),
                });
                let replacement = if text.is_empty() {
                    ed::Edit::Delete
                } else {
                    ed::Edit::Paste(std::sync::Arc::new(text))
                };
                projection.display.perform(ed::Action::Edit(replacement));
            }
            projection.display.move_to(Cursor {
                position: Position {
                    line: row,
                    ..after.position
                },
                selection: after.selection.map(|p| Position { line: row, ..p }),
            });
            self.projection = Some(projection);
        }
        true
    }

    pub(super) fn project_input(&mut self, action: &ed::Action) -> bool {
        let Some(mut p) = self.projection.take() else {
            return false;
        };
        self.restore_scroll = false;
        match action {
            ed::Action::Scroll { .. } => {
                p.display.perform(action.clone());
                self.projection = Some(p);
                return true;
            }
            ed::Action::Move(_)
            | ed::Action::Click(_)
            | ed::Action::Drag(_)
            | ed::Action::Select(_) => {
                p.display.perform(action.clone());
            }
            _ => return false,
        }
        let cursor = p.display.cursor();
        let anchor = cursor.selection.unwrap_or(cursor.position);
        let map = |pos: Position| Position {
            line: p.rows[pos.line],
            column: pos.column,
        };
        let (a, b) = (map(cursor.position), map(anchor));
        self.move_caret(a, b);
        self.history.break_group();
        if a.line.abs_diff(b.line) == cursor.position.line.abs_diff(anchor.line) {
            self.projection = Some(p);
        }
        true
    }
}
