//! A reversible, sparse offset map. Only recognized delimiters are
//! transformed. Unrelated source, including extension syntax, stays verbatim.
use super::blocks::{Block, fence, table_row};
use nsx_application::rich::{Face, Rich, Span, Style};
use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag};
use std::ops::Range;

struct Mark {
    source: Range<usize>,
    shown: Range<usize>,
    opening: bool,
}
pub(super) struct Projection {
    pub raw: String,
    pub shown: String,
    marks: Vec<Mark>,
    pub(super) pairs: Vec<(Range<usize>, Range<usize>)>,
    pub headings: std::collections::BTreeMap<usize, u8>,
    pub images: Vec<(String, usize, Range<usize>)>,
    pub tasks: Vec<Range<usize>>,
    pub cells: Vec<Range<usize>>,
    pub blocks: Vec<(Range<usize>, Block)>,
    pub strikes: Vec<Range<usize>>,
    pub code: Vec<Range<usize>>,
}

impl Projection {
    pub fn new(raw: String, dark: bool) -> (Self, Rich) {
        let style = crate::markdown_style::style(dark);
        let rgb = |color: iced::Color| {
            let [r, g, b, _] = color.into_rgba8();
            u32::from_be_bytes([0, r, g, b])
        };
        let mut edits = Vec::new();
        let mut pairs = Vec::new();
        let mut styles = Vec::new();
        let mut strike = Vec::new();
        let mut code = Vec::new();
        let mut current = Style::default();
        let mut stack = Vec::new();
        let mut headings = Vec::new();
        let mut pictures = Vec::new();
        let mut tasks = vec![];
        let mut cells = vec![];
        let mut blocks = vec![];
        let options =
            Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS | Options::ENABLE_TABLES;
        for (event, r) in Parser::new_ext(&raw, options).into_offset_iter() {
            let segment = &raw[r.clone()];
            match event {
                Event::Start(tag) => {
                    stack.push(current);
                    let mut wrap = 0;
                    match tag {
                        Tag::Strong => {
                            current.bold = true;
                            wrap = 2;
                        }
                        Tag::Emphasis => {
                            current.italic = true;
                            wrap = 1;
                        }
                        Tag::Strikethrough => {
                            wrap = if segment.starts_with("~~") { 2 } else { 1 };
                            strike.push(r.clone());
                        }
                        Tag::Heading { level, .. } => {
                            headings.push((r.start, level as u8));
                            let len = segment.bytes().take_while(|&b| b == b'#').count();
                            if len > 0 && matches!(segment.as_bytes().get(len), Some(b' ' | b'\t'))
                            {
                                edits.push((r.start..r.start + len + 1, "", true));
                                let line = segment.trim_end();
                                if line.ends_with('#') {
                                    let base = line.trim_end_matches('#');
                                    if base.ends_with(' ') && base.len() > len + 1 {
                                        edits.push((
                                            r.start + base.len() - 1..r.start + line.len(),
                                            "",
                                            false,
                                        ));
                                    }
                                }
                            } else if len == 0
                                && let Some((body, underline)) =
                                    segment.trim_end().rsplit_once('\n')
                                && underline.trim().starts_with(['=', '-'])
                            {
                                edits.push((
                                    r.start + body.len()..r.start + segment.trim_end().len(),
                                    "",
                                    false,
                                ));
                            }
                        }
                        Tag::CodeBlock(kind) => {
                            let token = match &kind {
                                CodeBlockKind::Fenced(info) => {
                                    info.split(',').next().unwrap_or_default()
                                }
                                CodeBlockKind::Indented => "",
                            };
                            if matches!(kind, CodeBlockKind::Fenced(_))
                                && let Some((open, close)) = fence(segment, r.start)
                            {
                                edits.push((open.clone(), "", true));
                                edits.push((close.clone(), "", false));
                                pairs.push((open, close));
                            }
                            blocks.push((r.clone(), Block::Code(Some(token.into()))));
                        }
                        Tag::TableHead => {
                            table_row(&raw, r.clone(), &mut edits);
                            blocks.push((r.clone(), Block::Header));
                            let rule = raw[r.end..].split_inclusive('\n').next().unwrap_or("");
                            if !rule.is_empty() {
                                edits.push((r.end..r.end + rule.len(), "", true));
                            }
                        }
                        Tag::TableRow => {
                            table_row(&raw, r.clone(), &mut edits);
                            blocks.push((r.clone(), Block::Row));
                        }
                        Tag::TableCell => cells.push(r.clone()),
                        Tag::BlockQuote(_) => {
                            let mut line = r.start;
                            for s in segment.split_inclusive('\n') {
                                if s.starts_with('>') {
                                    edits.push((line..line + 1, "│", true));
                                }
                                line += s.len();
                            }
                        }
                        Tag::Item
                            if matches!(segment.as_bytes().first(), Some(b'-' | b'*' | b'+'))
                                && segment.as_bytes().get(1) == Some(&b' ') =>
                        {
                            edits.push((r.start..r.start + 1, "•", true));
                        }
                        Tag::Link { .. } | Tag::Image { .. } => {
                            current.color = Some(rgb(style.link_color));
                            let image = matches!(tag, Tag::Image { .. });
                            if let Tag::Image { dest_url, .. } = tag
                                && pictures.len() < 64
                            {
                                pictures.push((dest_url.to_string(), r.clone()));
                            }
                            let start = if image { "![" } else { "[" };
                            if segment.starts_with(start)
                                && (segment.ends_with(')') || segment.ends_with(']'))
                                && let Some(close) = segment.find(']')
                                && close >= start.len()
                                && (close + 1 == segment.len()
                                    || segment[close + 1..].starts_with(['(', '[']))
                                && !segment[start.len()..close].contains(['[', ']', '\\'])
                            {
                                pairs
                                    .push((r.start..r.start + start.len(), r.start + close..r.end));
                                edits.push((
                                    r.start..r.start + start.len(),
                                    if image { "▧" } else { "" },
                                    true,
                                ));
                                edits.push((r.start + close..r.end, "", false));
                            }
                        }
                        _ => {}
                    }
                    if wrap > 0
                        && segment.len() >= wrap * 2
                        && segment.is_char_boundary(wrap)
                        && segment.is_char_boundary(segment.len() - wrap)
                    {
                        pairs.push((r.start..r.start + wrap, r.end - wrap..r.end));
                        edits.push((r.start..r.start + wrap, "", true));
                        edits.push((r.end - wrap..r.end, "", false));
                    }
                }
                Event::End(_) => current = stack.pop().unwrap_or_default(),
                Event::Text(_) if current != Style::default() => styles.push((r, current)),
                Event::Code(_) => {
                    code.push(r.clone());
                    let n = segment.bytes().take_while(|&b| b == b'`').count();
                    if n > 0 && segment.len() > 2 * n && segment.ends_with(&segment[..n]) {
                        pairs.push((r.start..r.start + n, r.end - n..r.end));
                        edits.push((r.start..r.start + n, "", true));
                        edits.push((r.end - n..r.end, "", false));
                    }
                    styles.push((
                        r,
                        Style {
                            face: Face::Mono,
                            color: current.color.or(Some(rgb(style.inline_code_color))),
                            ..Style::default()
                        },
                    ));
                }
                Event::TaskListMarker(on) => {
                    tasks.push(r.clone());
                    // Replace an unordered bullet and its task marker with
                    // one clickable glyph. Keep numbered task lists numbered.
                    let mut marker = r;
                    if let Some((bullet, "•", _)) = edits.last()
                        && bullet.end + 1 == marker.start
                        && raw.as_bytes()[bullet.end] == b' '
                    {
                        marker.start = bullet.start;
                        edits.pop();
                    }
                    edits.push((marker, if on { "☑" } else { "☐" }, true));
                }
                Event::Rule => {
                    let end = r.start + segment.trim_end_matches('\n').len();
                    edits.push((r.start..end, "\u{2007}", true));
                    blocks.push((r, Block::Rule));
                }
                _ => {}
            }
        }
        edits.sort_by_key(|(r, _, _)| r.start);
        let mut shown = String::with_capacity(raw.len());
        let mut at = 0;
        let mut marks = Vec::with_capacity(edits.len());
        for (source, replacement, opening) in edits {
            if source.start < at {
                continue;
            }
            shown.push_str(&raw[at..source.start]);
            let start = shown.len();
            shown.push_str(replacement);
            at = source.end;
            marks.push(Mark {
                source,
                shown: start..shown.len(),
                opening,
            });
        }
        shown.push_str(&raw[at..]);
        let mut map = Self {
            raw,
            shown,
            marks,
            pairs,
            headings: Default::default(),
            images: vec![],
            tasks,
            cells,
            blocks,
            strikes: vec![],
            code: vec![],
        };
        let mut rich = Rich::default();
        for (range, style) in styles {
            let start = map.display(range.start);
            let end = map.display(range.end);
            if start < end {
                rich.spans.push(Span { start, end, style });
            }
        }
        map.code = code
            .into_iter()
            .map(|r| map.display(r.start)..map.display(r.end))
            .collect();
        map.strikes = strike
            .into_iter()
            .map(|r| map.display(r.start)..map.display(r.end))
            .collect();
        map.strikes.sort_by_key(|r| r.start);
        let mut last = 0;
        let mut line = 0;
        for (at, level) in headings {
            let offset = map.display(at);
            line += map.shown[last..offset].matches('\n').count();
            last = offset;
            map.headings.insert(line, level);
        }
        let mut last = 0;
        let mut line = 0;
        for (url, range) in pictures {
            let offset = map.display(range.start);
            line += map.shown[last..offset].matches('\n').count();
            last = offset;
            map.images.push((url, line, range));
        }
        (map, rich)
    }
    pub fn display(&self, index: usize) -> usize {
        let index = self.raw.floor_char_boundary(index.min(self.raw.len()));
        let n = self.marks.partition_point(|m| m.source.start < index);
        if n == 0 {
            return index;
        }
        let mark = &self.marks[n - 1];
        if index < mark.source.end {
            mark.shown.start
        } else {
            mark.shown.end + (index - mark.source.end)
        }
    }
    pub fn source(&self, index: usize, right: bool) -> usize {
        let n = self.marks.partition_point(|m| {
            m.shown.end < index || (m.shown.end == index && (right || !m.shown.is_empty()))
        });
        if n == 0 {
            return index;
        }
        let mark = &self.marks[n - 1];
        mark.source.end + (index - mark.shown.end)
    }
    pub fn caret(&self, index: usize) -> usize {
        let n = self.marks.partition_point(|m| m.shown.end < index);
        if let Some(m) = self.marks.get(n)
            && m.shown.contains(&index)
        {
            return m.source.start;
        }
        if let Some(m) = self.marks.get(n)
            && m.shown.start == index
            && m.opening
            && m.shown.is_empty()
            && let Some(end) = self.marks[n..]
                .iter()
                .take_while(|v| v.shown.start == index && v.opening && v.shown.is_empty())
                .last()
        {
            return end.source.end;
        }
        let right = self
            .marks
            .get(n)
            .is_none_or(|m| m.opening || !m.shown.is_empty());
        self.source(index, right)
    }
    pub fn range(&self, shown: Range<usize>) -> Range<usize> {
        if shown.is_empty() {
            let pos = self.caret(shown.start);
            return pos..pos;
        }
        self.source(shown.start, true)..self.source(shown.end, false)
    }
    pub fn replace(&self, shown: Range<usize>, insert: &str) -> (String, usize) {
        let mut r = self.range(shown.clone());
        if shown.is_empty() && insert.starts_with(char::is_whitespace) && !self.in_code(r.start) {
            r.start = self.source(shown.start, true);
            r.end = r.start;
        } else if !shown.is_empty()
            && shown.start == 0
            && shown.end == self.shown.len()
            && insert.is_empty()
        {
            r = 0..self.raw.len();
        }
        // When the selection crosses a formatting boundary, keep its
        // counterpart around the surviving text. Remove empty pairs.
        let mut prefix = String::new();
        let mut suffix = String::new();
        let mut unwrap_images = vec![];
        for (open, close) in &self.pairs {
            if r.start >= close.end || r.end <= open.start || r.is_empty() {
                continue;
            }
            if &self.raw[open.clone()] == "![" && r.start <= open.start && r.end >= open.end {
                if r.end >= close.start {
                    r.end = r.end.max(close.end);
                } else {
                    // Removing the image glyph alone turns its caption into
                    // ordinary text, without exposing the hidden URL.
                    unwrap_images.push(close.clone());
                }
                continue;
            }
            if r.start <= open.end
                && r.end >= close.start
                && (insert.is_empty() || r.start < open.start || r.end > close.end)
            {
                r.start = r.start.min(open.start);
                r.end = r.end.max(close.end);
            } else if r.start <= open.start && r.end > open.start && r.end <= close.start {
                suffix.push_str(&self.raw[open.clone()]);
            } else if r.start >= open.end && r.start < close.start && r.end >= close.end {
                prefix.insert_str(0, &self.raw[close.clone()]);
            }
        }
        let mut next = self.raw.clone();
        for close in unwrap_images.into_iter().rev() {
            next.replace_range(close, "");
        }
        next.replace_range(r.clone(), &format!("{prefix}{insert}{suffix}"));
        (next, r.start + prefix.len() + insert.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn edits_replace_only_the_expected_bytes() {
        for (body, range, insert, expected) in [
            ("**one** two", 0..1, "", "**ne** two"),
            ("**one** two", 2..3, "", "**on** two"),
            ("**one** two", 0..3, "", " two"),
            ("**one** two", 2..5, "x", "**on**xwo"),
            ("go **north**", 0..5, "x", "x**rth**"),
            ("# Title\n", 0..5, "New", "# New\n"),
            ("[name](doc.md)", 0..4, "title", "[title](doc.md)"),
            ("![Plan](a.png)", 0..3, "", "Plan"),
        ] {
            let (map, _) = Projection::new(body.into(), false);
            let (actual, cursor) = map.replace(range, insert);
            assert_eq!(actual, expected);
            assert!(actual.is_char_boundary(cursor));
        }
    }
    #[test]
    fn markdown_offsets_remain_valid_for_unicode_and_nested_styles() {
        for md in [
            "# 🍃\n\n- [x] **_茶_** and ~~中文~~",
            "a **b**[猫](ab.png) **x** *z*",
            "![__A__](https://example.invalid) and ![](a.png)",
            "│ _**é**_ [**β**](c) and ![🌟](a.png)",
            "~~~txt\n**four**\n~~~\n\n> quote\n\n# title",
            "~~~rust\n\n~~~\n\nTitle\n===\n\n---\n\n# 中文 #",
            "| One | Two |\n| --- | --- |\n| **a** | [b](c) |",
            "> first\n> next\n\n[**apple**][ref]\n\n[ref]: note.md",
        ] {
            let (map, rich) = Projection::new(md.into(), false);
            rich.validate(&map.shown).unwrap();
            let stops = map
                .shown
                .char_indices()
                .map(|(i, _)| i)
                .chain(std::iter::once(map.shown.len()))
                .collect::<Vec<_>>();
            for (n, &a) in stops.iter().enumerate() {
                assert_eq!(map.display(map.caret(a)), a);
                for &b in &stops[n..] {
                    for s in ["", "🥭"] {
                        let (next, c) = map.replace(a..b, s);
                        assert!(next.is_char_boundary(c));
                    }
                }
            }
        }
    }
}
