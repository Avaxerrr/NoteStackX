//! Search and source edits shared by the desktop and portable application layers.
#![forbid(unsafe_code)]

mod outline;
pub use outline::{Heading, outline};
use std::ops::Range;

use regex::{Regex, RegexBuilder};

#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub struct Search {
    pub query: String,
    pub case_sensitive: bool,
    pub whole_word: bool,
    pub regex: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchHit {
    pub document: usize,
    pub range: Range<usize>,
    /// One-based position in document order.
    pub ordinal: usize,
    pub total: usize,
}

#[derive(Default)]
pub struct SearchPage {
    hits: std::collections::VecDeque<SearchHit>,
}

impl SearchPage {
    pub fn first(&self, back: bool) -> Option<SearchHit> {
        if back {
            self.hits.back()
        } else {
            self.hits.front()
        }
        .cloned()
    }

    /// None means this page cannot answer. An empty page is a known miss.
    pub fn adjacent(
        &self,
        active: usize,
        selection: &Range<usize>,
        back: bool,
        skip_empty: bool,
    ) -> Option<Option<SearchHit>> {
        if self.hits.is_empty() {
            return Some(None);
        }
        if selection.is_empty() && !skip_empty {
            return None;
        }
        let i = self
            .hits
            .iter()
            .position(|h| h.document == active && h.range == *selection)?;
        let j = if back { i.checked_sub(1)? } else { i + 1 };
        let hit = self.hits.get(j)?;
        if self.hits[i].ordinal.abs_diff(hit.ordinal) != 1 {
            return None;
        }
        Some(Some(hit.clone()))
    }
}

impl Search {
    fn compile(&self) -> Result<Regex, String> {
        let mut pattern = if self.regex {
            self.query.clone()
        } else {
            regex::escape(&self.query)
        };
        // Half boundaries also work for search terms ending in punctuation, like C++.
        if self.whole_word {
            pattern = format!(r"\b{{start-half}}(?:{pattern})\b{{end-half}}");
        }
        RegexBuilder::new(&pattern)
            .case_insensitive(!self.case_sensitive)
            .build()
            .map_err(|error| error.to_string())
    }

    pub fn matches(&self, text: &str) -> Result<Vec<Range<usize>>, String> {
        if self.query.is_empty() {
            return Ok(Vec::new());
        }
        Ok(self.compile()?.find_iter(text).map(|m| m.range()).collect())
    }

    /// Navigate in document order, wrapping at either end.
    pub fn locate<S: AsRef<str>>(
        &self,
        documents: impl IntoIterator<Item = (usize, S)>,
        active: usize,
        selection: Range<usize>,
        backwards: bool,
        skip_empty_at_caret: bool,
    ) -> Result<Option<SearchHit>, String> {
        Ok(self
            .page(documents, active, selection, backwards, skip_empty_at_caret)?
            .first(backwards))
    }

    /// Retain a bounded window of consecutive hits in the requested direction.
    /// After filling a forward page, only the total count is needed.
    pub fn page<S: AsRef<str>>(
        &self,
        documents: impl IntoIterator<Item = (usize, S)>,
        active: usize,
        selection: Range<usize>,
        backwards: bool,
        skip_empty_at_caret: bool,
    ) -> Result<SearchPage, String> {
        const LIMIT: usize = 128;
        let mut page = SearchPage::default();
        if self.query.is_empty() {
            return Ok(page);
        }
        let re = self.compile()?;
        let mut wrap = None;
        let mut total = 0;
        for (document, source) in documents {
            let mut matches = re.find_iter(source.as_ref());
            while let Some(m) = matches.next() {
                total += 1;
                let hit = SearchHit {
                    document,
                    range: m.range(),
                    ordinal: total,
                    total: 0,
                };
                if backwards || wrap.is_none() {
                    wrap = Some(hit.clone());
                }
                if skip_empty_at_caret
                    && document == active
                    && m.is_empty()
                    && m.range() == selection
                {
                    continue;
                }
                let in_direction = if backwards {
                    (document, m.end()) <= (active, selection.start)
                } else {
                    (document, m.start()) >= (active, selection.end)
                };
                if in_direction {
                    if page.hits.len() == LIMIT {
                        if !backwards {
                            total += matches.count();
                            break;
                        }
                        page.hits.pop_front();
                    }
                    page.hits.push_back(hit);
                }
            }
        }
        if page.hits.is_empty()
            && let Some(hit) = wrap
        {
            page.hits.push_back(hit);
        }
        for hit in &mut page.hits {
            hit.total = total;
        }
        Ok(page)
    }

    /// Expand only a complete match in its original document context.
    /// Re-matching a sliced selection would invalidate anchors and boundaries.
    pub fn replacement_for(
        &self,
        text: &str,
        selected: Range<usize>,
        replacement: &str,
    ) -> Result<Option<String>, String> {
        if self.query.is_empty() {
            return Ok(None);
        }
        let re = self.compile()?;
        for captures in re.captures_iter(text) {
            let matched = captures.get(0).unwrap();
            if matched.start() > selected.start {
                break;
            }
            if matched.range() == selected {
                let mut output = String::new();
                self.expand(&captures, replacement, &mut output);
                return Ok(Some(output));
            }
        }
        Ok(None)
    }

    fn expand(&self, captures: &regex::Captures<'_>, replacement: &str, output: &mut String) {
        if self.regex {
            captures.expand(replacement, output);
        } else {
            output.push_str(replacement);
        }
    }

    pub fn replace_all(&self, text: &str, replacement: &str) -> Result<(String, usize), String> {
        if self.query.is_empty() {
            return Ok((text.to_owned(), 0));
        }
        let re = self.compile()?;
        let mut output = String::with_capacity(text.len());
        let mut count = 0;
        let mut previous = 0;
        for captures in re.captures_iter(text) {
            let matched = captures.get(0).unwrap();
            output.push_str(&text[previous..matched.start()]);
            self.expand(&captures, replacement, &mut output);
            count += 1;
            previous = matched.end();
        }
        output.push_str(&text[previous..]);
        Ok((output, count))
    }
}

#[derive(Copy, Clone, Debug)]
pub enum Format {
    Bold,
    Italic,
    Strike,
    Underline,
    Table,
    Divider,
    ToggleTask,
    Code,
    Link,
    Heading(u8),
    Bullet,
    Numbered,
    Task,
    Quote,
    Fence,
    Upper,
    Lower,
    Sort,
    Unique,
    Trim,
    Comment,
}

/// Both the input and returned selection are UTF-8 byte ranges.
/// Without a selection, case conversion and line cleanup affect the whole
/// document. Paragraph formatting changes the current line.
pub fn format(text: &str, selection: Range<usize>, action: Format) -> (String, Range<usize>) {
    use Format::*;
    let start = text.floor_char_boundary(selection.start.min(selection.end).min(text.len()));
    let end = text.ceil_char_boundary(selection.end.max(selection.start).min(text.len()));
    let mut range = start.min(text.len())..end.min(text.len());
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let code_delimiters;
    let wrappers = match action {
        Bold => Some(("**", "**")),
        Italic => Some(("_", "_")),
        Strike => Some(("~~", "~~")),
        Underline => Some(("<u>", "</u>")),
        Code => {
            code_delimiters = code_span_delimiters(&text[range.clone()]);
            Some((code_delimiters.0.as_str(), code_delimiters.1.as_str()))
        }
        Link => Some(("[", "](https://)")),
        _ => None,
    };
    let mut out = text.to_owned();
    if matches!(action, Table | Divider) {
        let insertion = text[..range.start].rfind('\n').map_or(0, |p| p + 1);
        let leading = if insertion == 0 { "" } else { eol };
        let snippet = if matches!(action, Table) {
            format!("| Column 1 | Column 2 |{eol}| --- | --- |{eol}|   |   |{eol}{eol}")
        } else {
            format!("---{eol}{eol}")
        };
        out.insert_str(insertion, &format!("{leading}{snippet}"));
        let at = insertion + leading.len();
        return (
            out,
            if matches!(action, Table) {
                at + 2..at + 10
            } else {
                at + snippet.len()..at + snippet.len()
            },
        );
    }
    if let Some((before, after)) = wrappers {
        if text[..start].ends_with(before) && text[end..].starts_with(after) {
            out.replace_range(end..end + after.len(), "");
            out.replace_range(start - before.len()..start, "");
            return (out, start - before.len()..end - before.len());
        }
        out.insert_str(end, after);
        out.insert_str(start, before);
        let inner = start + before.len()..end + before.len();
        if matches!(action, Link) && !inner.is_empty() {
            let url = inner.end + 2;
            return (out, url..url + "https://".len());
        }
        return (out, inner);
    }
    if range.is_empty() && matches!(action, Upper | Lower | Sort | Unique | Trim) {
        range = 0..text.len();
    }
    if !matches!(action, Upper | Lower) {
        // A selection ending at the next line's start excludes that line.
        range.start = text[..range.start].rfind('\n').map_or(0, |pos| pos + 1);
        if range.end > range.start && text[..range.end].ends_with('\n') {
            range.end -= 1;
        } else {
            range.end += text[range.end..]
                .find('\n')
                .unwrap_or(text.len() - range.end);
        }
        if text[range.clone()].ends_with('\r') {
            range.end -= 1;
        }
    }
    let body = &text[range.clone()];
    let replacement = match action {
        ToggleTask => body
            .split('\n')
            .map(|line| {
                let trimmed = line.trim_start();
                if trimmed.starts_with("- [ ]") {
                    line.replacen("[ ]", "[x]", 1)
                } else if trimmed.starts_with("- [x]") || trimmed.starts_with("- [X]") {
                    line.replacen(&trimmed[2..5], "[ ]", 1)
                } else {
                    format!("- [ ] {line}")
                }
            })
            .collect::<Vec<_>>()
            .join("\n"),
        Upper => body.to_uppercase(),
        Lower => body.to_lowercase(),
        Fence => {
            // A longer fence keeps embedded fenced fragments intact.
            let ticks = body
                .lines()
                .map(|s| s.trim_start().chars().take_while(|&c| c == '`').count())
                .max()
                .unwrap_or(0);
            let fence = "`".repeat((ticks + 1).max(3));
            let delimiter = format!("{fence}{eol}");
            let pos = range.start + delimiter.len();
            out.replace_range(range, &format!("{delimiter}{body}{eol}{fence}"));
            return (out, pos..pos + body.len());
        }
        Sort | Unique => {
            let mut lines: Vec<_> = body
                .split('\n')
                .map(|s| s.strip_suffix('\r').unwrap_or(s))
                .collect();
            if matches!(action, Sort) {
                lines.sort_unstable();
            } else {
                let mut seen = std::collections::HashSet::new();
                lines.retain(|&line| seen.insert(line));
            }
            lines.join(eol)
        }
        Trim => body
            .split('\n')
            .map(str::trim_end)
            .collect::<Vec<_>>()
            .join(eol),
        _ => mark_lines(body, action),
    };
    let end = range.start + replacement.len();
    let next = if range.is_empty() {
        end..end
    } else {
        range.start..end
    };
    out.replace_range(range, &replacement);
    (out, next)
}

fn code_span_delimiters(body: &str) -> (String, String) {
    let mut longest = 0;
    let mut run = 0;
    for byte in body.bytes() {
        run = if byte == b'`' { run + 1 } else { 0 };
        longest = longest.max(run);
    }
    let ticks = "`".repeat(longest + 1);
    // CommonMark strips one surrounding space when both are present. This
    // also separates literal edge backticks from the Markdown delimiters.
    if body.starts_with('`')
        || body.ends_with('`')
        || (body.starts_with(' ') && body.ends_with(' ') && !body.trim_matches(' ').is_empty())
    {
        (format!("{ticks} "), format!(" {ticks}"))
    } else {
        (ticks.clone(), ticks)
    }
}

fn mark_lines(body: &str, action: Format) -> String {
    use Format::*;
    let marker = match action {
        Heading(level) => format!("{} ", "#".repeat(level.clamp(1, 6) as usize)),
        Bullet => "- ".into(),
        Task => "- [ ] ".into(),
        Quote => "> ".into(),
        Comment => "// ".into(),
        Numbered => String::new(),
        _ => unreachable!(),
    };
    let numbered = |s: &str| {
        let digits = s.bytes().take_while(u8::is_ascii_digit).count();
        if digits > 0 && s[digits..].starts_with(". ") {
            digits + 2
        } else {
            0
        }
    };
    let remove = body.split('\n').all(|s| {
        let s = s.trim_start();
        if matches!(action, Numbered) {
            numbered(s) > 0
        } else {
            s.starts_with(&marker)
        }
    });
    let mut result = String::new();
    for (index, line) in body.split('\n').enumerate() {
        if index > 0 {
            result.push('\n');
        }
        let content = line.trim_start_matches([' ', '\t']);
        result.push_str(&line[..line.len() - content.len()]);
        match action {
            Numbered => {
                if !remove {
                    result.push_str(&format!("{}. ", index + 1));
                }
                result.push_str(&content[numbered(content)..]);
            }
            Heading(_) => {
                if !remove {
                    result.push_str(&marker);
                }
                let rest = content.trim_start_matches('#');
                let hashes = content.len() - rest.len();
                result.push_str(if (1..=6).contains(&hashes) {
                    rest.strip_prefix(' ').unwrap_or(content)
                } else {
                    content
                });
            }
            _ => {
                if !remove {
                    result.push_str(&marker);
                }
                result.push_str(content.strip_prefix(&marker).unwrap_or(content));
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn literal_search_handles_unicode_punctuation_and_dollars() {
        let mut search = Search {
            query: "C++".into(),
            whole_word: true,
            ..Search::default()
        };
        let text = "éC++ c++ C++x";
        let found = search.matches(text).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0], 6..9);
        assert_eq!(
            search.replace_all(text, "$1").unwrap(),
            ("éC++ $1 C++x".into(), 1)
        );
        search.case_sensitive = true;
        assert!(search.matches(text).unwrap().is_empty());
    }

    #[test]
    fn regex_replacements_use_capture_groups() {
        let mut search = Search {
            regex: true,
            query: r"(\w+):(\d+)".into(),
            ..Search::default()
        };
        assert_eq!(
            search.replace_all("é:1 foo:22", "$2=$1").unwrap(),
            ("1=é 22=foo".into(), 2)
        );
        search.query = "(".into();
        assert!(search.matches("abc").is_err());
        search.query.clear();
        assert_eq!(search.replace_all("abc", "x").unwrap(), ("abc".into(), 0));
    }

    #[test]
    fn navigation_uses_tab_order_wraps_and_skips_empty_tabs() {
        let search = Search {
            query: "a".into(),
            ..Search::default()
        };
        let tabs = [(0, "a"), (1, ""), (2, "🦀a a")];
        let next = |i, range, back| search.locate(tabs, i, range, back, false).unwrap().unwrap();
        let second = next(0, 0..1, false);
        assert_eq!(
            second,
            SearchHit {
                document: 2,
                range: 4..5,
                ordinal: 2,
                total: 3
            }
        );
        assert_eq!(next(2, 4..5, true).document, 0);
        assert_eq!(next(0, 0..1, true).range, 6..7);
        assert_eq!(next(2, 6..7, false).ordinal, 1);
        let single = search
            .locate([tabs[2]], 2, 6..7, false, false)
            .unwrap()
            .unwrap();
        assert_eq!((single.document, single.ordinal, single.total), (2, 1, 2));
    }

    #[test]
    fn empty_matches_advance_over_unicode_and_between_documents() {
        let search = Search {
            query: "(?:)".into(),
            regex: true,
            ..Search::default()
        };
        let tabs = [(0, "é🦀"), (1, "")];
        let hit = |tab, pos, back, skip| {
            search
                .locate(tabs, tab, pos..pos, back, skip)
                .unwrap()
                .unwrap()
        };
        assert_eq!(hit(0, 0, false, false).range, 0..0);
        assert_eq!(hit(0, 0, false, true).range, 2..2);
        assert_eq!(hit(0, 2, false, true).range, 6..6);
        assert_eq!(hit(0, 6, false, true).document, 1);
        assert_eq!(hit(1, 0, false, true).document, 0);
        assert_eq!(hit(1, 0, true, true).range, 6..6);
        assert_eq!(hit(0, 0, true, true).document, 1);
        assert_eq!(hit(0, 6, true, true).range, 2..2);
        assert_eq!(
            search.replace_all("é🦀", ".").unwrap(),
            (".é.🦀.".into(), 3)
        );
    }

    #[test]
    fn selected_replacements_preserve_anchors_and_expand_captures() {
        let mut search = Search {
            query: r"(?m)^(?<label>\w+):(\d+)".into(),
            regex: true,
            ..Search::default()
        };
        let source = "a:1\né:42";
        let template = "$2=$label $$";
        assert_eq!(
            search
                .replacement_for(source, 4..9, template)
                .unwrap()
                .as_deref(),
            Some("42=é $")
        );
        assert_eq!(
            search.replacement_for(source, 4..8, template).unwrap(),
            None
        );
        assert_eq!(
            search.replacement_for(" café:42", 1..9, template).unwrap(),
            None
        );
        search.query = "^".into();
        assert_eq!(
            search
                .replacement_for(source, 0..0, "x")
                .unwrap()
                .as_deref(),
            Some("x")
        );
        search.regex = false;
        search.query = "é".into();
        assert_eq!(
            search
                .replacement_for(source, 4..6, template)
                .unwrap()
                .as_deref(),
            Some(template)
        );
    }

    #[test]
    fn inline_edits_toggle_and_preserve_utf8() {
        let (text, selection) = format("é🐈", 2..6, Format::Bold);
        assert_eq!(text, "é**🐈**");
        assert_eq!(&text[selection.clone()], "🐈");
        assert_eq!(format(&text, selection, Format::Bold), ("é🐈".into(), 2..6));
        assert_eq!(format("ß", 0..2, Format::Upper), ("SS".into(), 0..2));
        assert_eq!(format("", 0..0, Format::Bold), ("****".into(), 2..2));
    }

    #[test]
    fn line_selection_respects_end_and_crlf() {
        let (out, range) = format("a\r\nb\r\nc", 0..6, Format::Numbered);
        assert_eq!(out, "1. a\r\n2. b\r\nc");
        assert_eq!(format(&out, range, Format::Numbered).0, "a\r\nb\r\nc");
        assert_eq!(format("  # abc", 6..6, Format::Heading(2)).0, "  ## abc");
        assert_eq!(format("b\na\nb\n", 1..1, Format::Unique).0, "b\na\n");
        assert_eq!(format("b\na\n", 1..1, Format::Sort).0, "a\nb\n");
    }

    #[test]
    fn markdown_wrappers_select_editable_content() {
        let (link, url) = format("🙂", 0..4, Format::Link);
        assert_eq!(link, "[🙂](https://)");
        assert_eq!(&link[url], "https://");
        let body = "  ```\ncode";
        let (fenced, range) = format(body, 0..body.len(), Format::Fence);
        assert_eq!(&fenced[range], body);
        assert!(fenced.starts_with("````\n"));
        assert_eq!(format("abc", 0..3, Format::Underline).0, "<u>abc</u>");
        let (code, selection) = format("`a`", 0..3, Format::Code);
        assert_eq!(code, "`` `a` ``");
        assert_eq!(format(&code, selection, Format::Code).0, "`a`");
    }

    #[test]
    fn markdown_table_insertion_and_task_state() {
        let (s, range) = format("Hello", 3..3, Format::Table);
        assert_eq!(&s[range], "Column 1");
        assert!(s.ends_with("Hello"));
        let (t, _) = format("- [ ] Test", 0..0, Format::ToggleTask);
        assert_eq!(t, "- [x] Test");
        assert_eq!(format(&t, 0..0, Format::ToggleTask).0, "- [ ] Test");
    }

    #[test]
    fn line_tools_preserve_indentation_and_newlines() {
        let original = "  alpha\n\tbeta\n";
        for action in [Format::Comment, Format::Bullet, Format::Quote, Format::Task] {
            let (edited, range) = format(original, 0..original.len(), action);
            assert_ne!(edited, original);
            assert_eq!(format(&edited, range, action).0, original);
        }
        assert_eq!(
            format(" x \r\ny\t\r\n", 0..0, Format::Trim).0,
            " x\r\ny\r\n"
        );
    }
}
