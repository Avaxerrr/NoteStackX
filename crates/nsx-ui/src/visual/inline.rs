use super::*;
use std::ops::Range;

fn same(a: Format, b: Format) -> bool {
    std::mem::discriminant(&a) == std::mem::discriminant(&b)
}
fn matches_marker(marker: &str, f: Format) -> bool {
    use Format::*;
    match f {
        Bold => matches!(marker, "**" | "__"),
        Italic => matches!(marker, "*" | "_"),
        Strike => matches!(marker, "~~" | "~"),
        Code => marker.starts_with('`') && !marker.contains('\n'),
        Link => marker == "[",
        Fence => marker.contains('\n'),
        _ => false,
    }
}
impl Editor {
    fn enclosing(&self, sel: &Range<usize>, f: Format) -> Option<(Range<usize>, Range<usize>)> {
        self.map
            .pairs
            .iter()
            .rev()
            .find(|(a, b)| {
                a.end <= sel.start
                    && sel.end <= b.start
                    && matches_marker(&self.map.raw[a.clone()], f)
            })
            .cloned()
    }
    pub(super) fn refresh_marks(&mut self) {
        self.active_marks.clear();
        let at = offset(&self.map.raw, self.raw_cursor.position);
        for (open, close) in &self.map.pairs {
            if open.start > at {
                break;
            }
            if open.end <= at && at <= close.start {
                for f in [
                    Format::Bold,
                    Format::Italic,
                    Format::Strike,
                    Format::Code,
                    Format::Link,
                ] {
                    if matches_marker(&self.map.raw[open.clone()], f) {
                        self.active_marks.push(f)
                    }
                }
            }
        }
    }
    pub(crate) fn active(&self, f: Format) -> bool {
        if self.pending.iter().any(|&a| same(a, f)) {
            return true;
        }
        let pos = self.tab.buffer.cursor().position;
        if let Format::Heading(level) = f {
            return self.tab.headings.as_ref().and_then(|h| h.get(&pos.line)) == Some(&level);
        }
        if matches!(f, Format::Task | Format::Quote | Format::Bullet) {
            return self
                .tab
                .with_line(pos.line, |s| {
                    let s = s.trim_start();
                    match f {
                        Format::Task => s.starts_with(['☐', '☑']),
                        Format::Quote => s.starts_with("│ "),
                        _ => s.starts_with("• "),
                    }
                })
                .unwrap_or(false);
        }
        self.active_marks.iter().any(|&a| same(a, f))
    }
    // Defer new inline styles until text arrives. A toolbar click alone never
    // adds placeholder words, empty rules, undo steps or recovery entries.
    pub(super) fn styled_insert(&self, pos: usize, edit: &ed::Edit) -> Option<(String, usize)> {
        if self.pending.is_empty() {
            return None;
        }
        let mut word = match edit {
            ed::Edit::Insert(c) if !c.is_whitespace() => c.to_string(),
            ed::Edit::Paste(s) if !s.is_empty() && !s.contains('\n') => s.to_string(),
            _ => return None,
        };
        let mut caret = word.len();
        for &f in self.pending.iter().rev() {
            let (next, range) = nsx_application::format(&word, 0..word.len(), f);
            caret += range.start;
            word = next
        }
        let mut raw = self.map.raw.clone();
        raw.insert_str(pos, &word);
        Some((raw, pos + caret))
    }
}
impl App {
    pub(crate) fn visual_format(&mut self, f: Format) -> Option<Task<Msg>> {
        use Format::*;
        let v = self.visual.as_mut()?;
        let raw = &v.map.raw;
        let sel = self.tabs[self.active].selection(raw);
        let line = raw[..sel.start].rfind('\n').map_or(0, |i| i + 1);
        let end = raw[sel.end..].find('\n').map_or(raw.len(), |i| sel.end + i);
        // Ctrl+Enter also provides a way out of a final code block without
        // making the user reveal or remove the closing fence.
        if matches!(f, ToggleTask)
            && v.map.in_code(sel.start)
            && let Some((_, close)) = v.enclosing(&sel, Fence)
        {
            let mut next = raw.clone();
            let after = close.end;
            let append = after == next.len();
            if append {
                next.push('\n');
            }
            let at = after + 1;
            self.tab_mut().replace(&next, at..at);
            if append {
                self.changed();
            }
            return Some(focus_editor());
        }
        if matches!(f, ToggleTask)
            && let Some(task) = v
                .map
                .tasks
                .iter()
                .find(|r| r.start >= line && r.start <= end)
            && !raw[sel.clone()].contains('\n')
        {
            let args = (v.tab.id, v.revision, task.start);
            return Some(self.check_task(args.0, args.1, args.2));
        }
        if matches!(f, Link) {
            return Some(self.open_link());
        }
        if !matches!(f, Bold | Italic | Code | Strike | Fence) {
            return None;
        }
        if let Some((a, b)) = v.enclosing(&sel, f) {
            if sel.is_empty() && sel.start == b.start && !matches!(f, Fence) {
                let pos = b.end;
                self.tabs[self.active].locate(raw, pos, pos);
                v.pending.clear();
                return Some(focus_editor());
            }
            if (sel.start == a.end && sel.end == b.start) || sel.is_empty() || matches!(f, Fence) {
                let mut next = raw.clone();
                next.replace_range(b, "");
                next.replace_range(a.clone(), "");
                self.tab_mut()
                    .replace(&next, sel.start - a.len()..sel.end - a.len());
                self.changed();
                return Some(focus_editor());
            }
        }
        if sel.is_empty() && !matches!(f, Fence) {
            if let Some(i) = v.pending.iter().position(|&p| same(p, f)) {
                v.pending.remove(i);
            } else {
                if matches!(f, Code) {
                    v.pending.clear()
                } else {
                    v.pending.retain(|p| !matches!(p, Code))
                }
                v.pending.push(f)
            }
            return Some(focus_editor());
        }
        None
    }
}
