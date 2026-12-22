//! Structural editing stays in source byte coordinates. Each command yields
//! one undoable replacement or a selection-only move.
use super::*;
use std::{collections::BTreeMap, ops::Range};

#[derive(Clone, PartialEq, Eq)]
pub(crate) enum Block {
    Header,
    Row,
    // The opening row carries the syntax token. Subsequent rows continue it.
    Code(Option<Arc<str>>),
    Rule,
}

pub(super) fn fence(s: &str, base: usize) -> Option<(Range<usize>, Range<usize>)> {
    let ch = s.chars().next()?;
    let count = s.chars().take_while(|&x| x == ch).count();
    let first = s.find('\n')? + 1;
    let last = s.rfind('\n')?;
    let tail = s[last + 1..].trim();
    if count < 3 || last < first || tail.len() < count || !tail.chars().all(|x| x == ch) {
        return None;
    }
    Some((base..base + first, base + last..base + s.len()))
}

pub(super) fn table_row(
    raw: &str,
    r: Range<usize>,
    edits: &mut Vec<(Range<usize>, &'static str, bool)>,
) {
    for (i, _) in raw[r.clone()].match_indices('|') {
        let at = r.start + i;
        if raw[..at].bytes().rev().take_while(|b| *b == b'\\').count() % 2 == 0 {
            edits.push((at..at + 1, "│", true));
        }
    }
}

type Decorations = (BTreeMap<usize, Block>, BTreeMap<(usize, usize), usize>);
impl Projection {
    pub(super) fn decorations(&self) -> Decorations {
        let mut rows = BTreeMap::new();
        let mut checks = BTreeMap::new();
        if self.blocks.is_empty() && self.tasks.is_empty() {
            return (rows, checks);
        }
        let starts = std::iter::once(0)
            .chain(self.shown.match_indices('\n').map(|(n, _)| n + 1))
            .collect::<Vec<_>>();
        let line = |i| starts.partition_point(|&at| at <= i) - 1;
        for (r, block) in &self.blocks {
            let a = self.display(r.start);
            let b = self.display(r.start + self.raw[r.clone()].trim_end_matches('\n').len());
            let first = line(a);
            for n in first..=line(b) {
                let kind = match block {
                    Block::Code(_) if n > first => Block::Code(None),
                    _ => block.clone(),
                };
                rows.insert(n, kind);
            }
        }
        for r in &self.tasks {
            let at = self.display(r.start);
            let n = line(at);
            checks.insert((n, at - starts[n]), r.start);
        }
        (rows, checks)
    }
    pub(super) fn in_code(&self, pos: usize) -> bool {
        let i = self.blocks.partition_point(|(r, _)| r.start <= pos);
        i > 0
            && matches!(self.blocks[i - 1].1, Block::Code(_))
            && self.blocks[i - 1].0.contains(&pos)
    }

    fn table_move(&self, pos: usize, back: bool) -> Option<Range<usize>> {
        let i = self
            .cells
            .iter()
            .position(|c| c.start <= pos && pos <= c.end)?;
        let next = if back { i.checked_sub(1)? } else { i + 1 };
        let cell = self.cells.get(next)?;
        let before = &self.cells[i.min(next)];
        let after = &self.cells[i.max(next)];
        if before.end > after.start || self.raw[before.end..after.start].contains("\n\n") {
            return None;
        }
        let s = &self.raw[cell.clone()];
        if s.trim().is_empty() {
            let at = cell.start + s.chars().next().map_or(0, char::len_utf8);
            return Some(at..at);
        }
        let start = cell.end - s.trim_start().len();
        Some(start..start + s.trim().len())
    }
    pub(super) fn structural(
        &self,
        sel: Range<usize>,
        edit: &ed::Edit,
    ) -> Option<(String, Range<usize>)> {
        use ed::Edit::*;
        if matches!(edit, Indent | Unindent)
            && let Some(next) = self.table_move(sel.start, matches!(edit, Unindent))
        {
            return Some((self.raw.clone(), next));
        }
        if !sel.is_empty() || !matches!(edit, Backspace | Enter | Indent | Unindent) {
            return None;
        }
        let pos = sel.start;
        let start = self.raw[..pos].rfind('\n').map_or(0, |i| i + 1);
        let end = self.raw[pos..]
            .find('\n')
            .map_or(self.raw.len(), |i| pos + i);
        let line = &self.raw[start..end];
        let change = |r: Range<usize>, s: &str| {
            let mut raw = self.raw.clone();
            let cursor = r.start + s.len();
            raw.replace_range(r, s);
            Some((raw, cursor..cursor))
        };
        if self.in_code(pos) {
            if matches!(edit, Backspace)
                && let Some((open, close)) = self
                    .pairs
                    .iter()
                    .find(|(a, _)| a.end == pos && self.raw[a.clone()].contains('\n'))
            {
                let mut raw = self.raw.clone();
                raw.replace_range(close.clone(), "");
                raw.replace_range(open.clone(), "");
                return Some((raw, open.start..open.start));
            }
            return None;
        }
        if matches!(edit, Enter) && self.cells.iter().any(|c| c.start <= pos && pos <= c.end) {
            let count = self
                .cells
                .iter()
                .filter(|c| c.start >= start && c.end <= end)
                .count();
            let after = if self
                .blocks
                .iter()
                .any(|(r, b)| r.start == start && *b == Block::Header)
            {
                self.raw
                    .get(end + 1..)?
                    .find('\n')
                    .map_or(self.raw.len(), |k| end + 1 + k)
            } else {
                end
            };
            let mut raw = self.raw.clone();
            raw.insert_str(after, &format!("\n|{}", "   |".repeat(count)));
            return Some((raw, after + 3..after + 3));
        }
        let body = line.trim_start_matches([' ', '\t']);
        let indent = line.len() - body.len();
        let heading = body.bytes().take_while(|&b| b == b'#').count();
        if matches!(edit, Backspace)
            && (1..=6).contains(&heading)
            && body[heading..].starts_with(' ')
            && pos == start + indent + heading + 1
        {
            return change(start + indent..pos, "");
        }
        let (width, next) = prefix(body)?;
        let text_start = start + indent + width;
        match edit {
            Backspace if pos == text_start => change(start + indent..pos, ""),
            Enter if pos >= text_start && body[width..].trim().is_empty() => change(start..end, ""),
            Enter if pos >= text_start => {
                // Finish hidden end delimiters before starting the next item.
                let at = if self.display(pos) == self.display(end) {
                    end
                } else {
                    pos
                };
                change(at..at, &format!("\n{}{next}", &line[..indent]))
            }
            Indent => {
                let mut raw = self.raw.clone();
                raw.insert_str(start, "  ");
                Some((raw, pos + 2..pos + 2))
            }
            Unindent if indent > 0 => {
                let mut raw = self.raw.clone();
                let len = indent.min(2);
                raw.replace_range(start..start + len, "");
                Some((raw, pos.saturating_sub(len)..pos.saturating_sub(len)))
            }
            _ => None,
        }
    }
}
fn prefix(s: &str) -> Option<(usize, String)> {
    if s.starts_with("> ") {
        return Some((2, "> ".into()));
    }
    let n = s.bytes().take_while(u8::is_ascii_digit).count();
    let (width, mut next) =
        if (1..=9).contains(&n) && (s[n..].starts_with(". ") || s[n..].starts_with(") ")) {
            (
                n + 2,
                format!("{}{}", s[..n].parse::<u32>().ok()? + 1, &s[n..n + 2]),
            )
        } else if s.starts_with(['-', '*', '+']) && s[1..].starts_with(' ') {
            (2, s[..2].to_owned())
        } else {
            return None;
        };
    if matches!(s[width..].get(..4), Some("[ ] " | "[X] " | "[x] ")) {
        next.push_str("[ ] ");
        return Some((width + 4, next));
    }
    Some((width, next))
}
