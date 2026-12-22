//! View-only marks use shaped glyph ranges; neither selection nor text changes.
use super::*;
#[cfg(test)]
mod tests;
use iced::advanced::graphics::text::{Editor, cosmic_text::Buffer};
use std::ops::Range;

#[derive(Default)]
pub(super) struct Matches {
    hits: Option<Hits>,
    pair: Option<BracketMatch>,
    budget: Option<(u64, bool)>,
}

struct Hits {
    criteria: Search,
    revision: u64,
    lines: Range<usize>,
    starts: Vec<usize>,
    ranges: Vec<Range<usize>>,
}

impl Hits {
    fn build(criteria: Search, revision: u64, lines: Range<usize>, buffer: &Buffer) -> Self {
        let mut source = String::new();
        let mut starts = Vec::with_capacity(lines.len());
        for line in &buffer.lines[lines.clone()] {
            if !starts.is_empty() {
                source.push('\n')
            }
            starts.push(source.len());
            source.push_str(line.text());
        }
        let mut ranges = criteria.matches(&source).unwrap_or_default();
        ranges.retain(|r| !r.is_empty());
        Self {
            criteria,
            revision,
            lines,
            starts,
            ranges,
        }
    }

    fn intersects(&self, line: usize, start: usize, end: usize) -> bool {
        if !self.lines.contains(&line) {
            return false;
        }
        let base = self.starts[line - self.lines.start];
        let idx = self.ranges.partition_point(|r| r.end <= base + start);
        self.ranges.get(idx).is_some_and(|r| r.start < base + end)
    }
}

fn selected_word(t: &Tab, buffer: &Buffer) -> Option<Search> {
    let cursor = t.display().cursor();
    let pos = cursor.position;
    let anchor = cursor.selection?;
    if anchor.line != pos.line || pos.column.abs_diff(anchor.column) > 256 {
        return None;
    }
    let text = buffer.lines.get(pos.line)?.text();
    let start = pos.column.min(anchor.column);
    let end = pos.column.max(anchor.column);
    let word = text.get(start..end)?;
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    if word.is_empty()
        || !word.chars().all(is_word)
        || text[..start].ends_with(is_word)
        || text[end..].starts_with(is_word)
    {
        return None;
    }
    Some(Search {
        query: word.into(),
        whole_word: true,
        case_sensitive: true,
        regex: false,
    })
}

struct BracketMatch {
    revision: u64,
    caret: ed::Position,
    lang: String,
    pair: Option<[ed::Position; 2]>,
}

fn bracket_pair(buffer: &Buffer, caret: ed::Position, lang: &str) -> Option<[ed::Position; 2]> {
    let line = buffer.lines.get(caret.line)?.text().as_bytes();
    let bracket = |index: usize| line.get(index).is_some_and(|c| b"(){}[]".contains(c));
    let index = if bracket(caret.column) {
        caret.column
    } else {
        caret.column.checked_sub(1).filter(|i| bracket(*i))?
    };
    let target = ed::Position {
        line: caret.line,
        column: index,
    };
    // Bound lexical work on long files. Skip quoted text and common comments.
    let mut stack = Vec::new();
    let mut bytes_left = 256 * 1024usize;
    let mut block = false;
    let hash = matches!(lang, "py" | "rb" | "sh" | "ps1" | "yaml" | "toml");
    let c_like = matches!(
        lang,
        "rs" | "c" | "cpp" | "cs" | "js" | "ts" | "tsx" | "jsx" | "java" | "go" | "php" | "css"
    );
    for (i, l) in buffer
        .lines
        .iter()
        .enumerate()
        .skip(caret.line.saturating_sub(2048))
        .take(4097)
    {
        let s = l.text().as_bytes();
        bytes_left = bytes_left.checked_sub(s.len())?;
        let mut quote = None;
        let mut j = 0;
        while j < s.len() {
            let c = s[j];
            let next = s.get(j + 1).copied();
            let p = ed::Position { line: i, column: j };
            j += 1;
            if block {
                if c == b'*' && next == Some(b'/') {
                    block = false;
                    j += 1;
                }
                continue;
            }
            if c == b'\\' {
                j += 1;
                continue;
            }
            if let Some(q) = quote {
                if c == q {
                    quote = None;
                }
                continue;
            }
            if hash && c == b'#' || c_like && c == b'/' && next == Some(b'/') {
                break;
            }
            if c_like && c == b'/' && next == Some(b'*') {
                block = true;
                j += 1;
                continue;
            }
            match c {
                b'"' | b'`' => quote = Some(c),
                b'\''
                    if !matches!(lang, "txt" | "md")
                        && (lang != "rs" || s.get(j + 1) == Some(&b'\'')) =>
                {
                    quote = Some(c)
                }
                b'(' | b'[' | b'{' => stack.push((c, p)),
                b')' | b']' | b'}' => {
                    let Some((open, start)) = stack.pop() else {
                        continue;
                    };
                    if !matches!((open, c), (b'(', b')') | (b'[', b']') | (b'{', b'}')) {
                        stack.clear();
                    } else if start == target || p == target {
                        return Some([start, p]);
                    }
                }
                _ => {}
            }
        }
        if i == target.line && !stack.iter().any(|(_, p)| *p == target) {
            break;
        }
    }
    None
}

impl Matches {
    fn prepare(&mut self, src: &Source<'_>, buffer: &Buffer) {
        let tab = src.tab;
        let revision = tab.history.revision;
        let caret = tab.display().cursor().position;
        if self
            .pair
            .as_ref()
            .is_none_or(|p| p.revision != revision || p.caret != caret || p.lang != tab.language)
        {
            self.pair = Some(BracketMatch {
                revision,
                caret,
                lang: tab.language.clone(),
                pair: bracket_pair(buffer, caret, &tab.language),
            });
        }
        let word = if src.search.is_none() {
            selected_word(tab, buffer)
        } else {
            None
        };
        let Some(criteria) = src.search.or(word.as_ref()).filter(|q| !q.query.is_empty()) else {
            self.hits = None;
            return;
        };
        // Keep ordinary queries exact, including multiline regexes. Extremely
        // large documents only decorate literal matches near visible rows.
        // Statistics lag behind edits, especially immediately after a paste.
        // Check actual buffer lengths once per revision before allocating.
        if self.budget.is_none_or(|(rev, _)| rev != revision) {
            let large = buffer.lines.len() > 60_000
                || buffer
                    .lines
                    .iter()
                    .map(|l| l.text().len() + 1)
                    .sum::<usize>()
                    > 300_001;
            self.budget = Some((revision, large));
        }
        let lines = if self.budget.is_some_and(|(_, large)| large) {
            if criteria.regex {
                self.hits = None;
                return;
            }
            let start = buffer.scroll().line;
            let end = buffer.layout_runs().last().map_or(start, |r| r.line_i + 1);
            if buffer.lines[start..end]
                .iter()
                .map(|l| l.text().len())
                .sum::<usize>()
                > 300_000
            {
                self.hits = None;
                return;
            }
            start..end
        } else {
            0..buffer.lines.len()
        };
        if self
            .hits
            .as_ref()
            .is_none_or(|h| h.revision != revision || h.criteria != *criteria || h.lines != lines)
        {
            self.hits = Some(Hits::build(criteria.clone(), revision, lines, buffer));
        }
    }
}

impl Source<'_> {
    pub(super) fn highlights(
        &self,
        r: &mut Renderer,
        area: Rectangle,
        e: &Editor,
        state: &State,
        x: f32,
    ) {
        let mut cache = state.highlights.borrow_mut();
        cache.prepare(self, e.buffer());
        let pair = cache.pair.as_ref().and_then(|p| p.pair);
        let stops = usize::from(e.buffer().tab_width().max(1));
        let width = if self.prefs.insert_spaces {
            usize::from(self.prefs.tab_width.clamp(1, 8))
        } else {
            stops
        };
        let guides =
            self.prefs.indent_guides && !matches!(self.tab.language.as_str(), "txt" | "md");
        let hit_color = if self.search.is_some() {
            Color::from_rgba8(236, 166, 28, 0.38)
        } else {
            self.colors.accent.scale_alpha(0.16)
        };
        for run in e.buffer().layout_runs() {
            let hit = cache.hits.as_ref();
            let pair = pair.filter(|pair| pair.iter().any(|p| p.line == run.line_i));
            let guide = guides && run.glyphs.first().is_some_and(|g| g.start == 0);
            if !self.prefs.show_whitespace && hit.is_none() && pair.is_none() && !guide {
                continue;
            }
            let origin = Point::new(area.x - x, area.y + run.line_top);
            let mut indent = guide;
            let mut columns = 0usize;
            let mut span: Option<Rectangle> = None;
            for g in run.glyphs {
                let rect = Rectangle {
                    x: origin.x + g.x,
                    y: origin.y,
                    width: g.w,
                    height: run.line_height,
                };
                let ch = run.text.as_bytes().get(g.start).copied();
                let whitespace = matches!(ch, Some(b' ' | b'\t'));
                indent &= whitespace;
                if !indent && hit.is_none() && pair.is_none() && !self.prefs.show_whitespace {
                    break;
                }
                let show_guide = indent && columns.is_multiple_of(width);
                if indent {
                    columns += if ch == Some(b'\t') {
                        stops - columns % stops
                    } else {
                        1
                    }
                }
                if !rect.intersects(&area) {
                    continue;
                }
                if show_guide {
                    quad(
                        r,
                        Rectangle { width: 1., ..rect },
                        self.colors.dim.scale_alpha(0.20),
                        0.,
                    );
                }
                if whitespace && self.prefs.show_whitespace {
                    whitespace_mark(
                        r,
                        rect,
                        ch == Some(b'\t'),
                        self.colors.dim.scale_alpha(0.66),
                    );
                }
                if pair.is_some_and(|pair| {
                    pair.iter()
                        .any(|p| p.line == run.line_i && (g.start..g.end).contains(&p.column))
                }) {
                    quad(r, rect, self.colors.accent.scale_alpha(0.33), 3.);
                }
                if hit.is_some_and(|h| h.intersects(run.line_i, g.start, g.end)) {
                    span = Some(span.map_or(rect, |s| s.union(&rect)));
                } else if let Some(rect) = span.take() {
                    quad(r, rect, hit_color, 2.)
                }
            }
            if let Some(rect) = span {
                quad(r, rect, hit_color, 2.)
            }
        }
    }
}

fn whitespace_mark(r: &mut Renderer, b: Rectangle, tab: bool, color: Color) {
    let p = b.center();
    let w = if tab {
        (b.width - 2.).clamp(2., 12.)
    } else {
        2.
    };
    let y = p.y.round();
    quad(
        r,
        Rectangle {
            x: p.x - w / 2.,
            y,
            width: w,
            height: if tab { 1. } else { 2. },
        },
        color,
        1.,
    );
    if tab && w >= 6. {
        for dy in [-1., 1.] {
            for i in 1..=3 {
                quad(
                    r,
                    Rectangle {
                        x: p.x + w / 2. - i as f32,
                        y: y + dy * i as f32,
                        width: 1.4,
                        height: 1.2,
                    },
                    color,
                    0.,
                );
            }
        }
    }
}
