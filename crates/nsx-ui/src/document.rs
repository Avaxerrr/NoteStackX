mod bulk;
mod input;
mod multi;
mod projection;
mod stats;
mod styling;
mod undo;
use iced::widget::{
    markdown,
    text_editor::{self as ed, Cursor, Position},
};
use nsx_application::{
    FileInfo, Mode, Snapshot, Spelling,
    history::{Checkpoint, History},
};
use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::ops::Range;
type Content = ed::Content<crate::surface::Paint>;
pub type Id = u64;
pub struct Tab {
    /// Display only. Imported originals are never bound as save destinations.
    pub(crate) import_name: Option<String>,
    pub(crate) extra_view: crate::formats::View,
    /// An explicit Source choice lasts for this tab. Recovery stores only
    /// the authoritative Markdown, so Source snapshots reopen formatted.
    pub show_source: bool,
    pub strikes: Vec<Range<usize>>,
    /// Markdown visual mode only. Source and recovery store the original markers.
    pub headings: Option<std::sync::Arc<std::collections::BTreeMap<usize, u8>>>,
    pub media: crate::rich::pictures::Cache,
    pub rich: Option<nsx_application::RichData>,
    pub typing_style: Option<nsx_application::rich::Style>,
    pub pictures: Vec<(String, iced::widget::image::Handle)>,
    pub id: Id,
    pub number: u64,
    pub buffer: Content,
    pub file: Option<FileInfo>,
    pub language: String,
    pub manual_language: bool,
    pub mode: Mode,
    pub pinned: bool,
    pub history: History,
    pub preview: Vec<markdown::Item>,
    pub words: usize,
    pub chars: usize,
    pub spelling: Vec<Spelling>,
    pub inspected: Option<u64>,
    pub spelling_lines: Vec<usize>,
    pub typing: Option<Position>,
    pub stats_dirty: bool,
    pending_line: Option<stats::LineCounts>,
    pub scroll: i32,
    pub restore_scroll: bool,
    pub source_offset: Cell<Option<nsx_application::SourceOffset>>,
    pub initial_scroll: Cell<Option<nsx_application::SourceOffset>>,
    pub preview_offset: f32,
    pub restore_preview: bool,
    pub extra: Vec<Position>,
    projection: Option<projection::Projection>,
    pub viewport: Cell<f32>,
    pub page_rows: Cell<f32>,
    pub scroll_range: Cell<f32>,
    pairs: input::Pairs,
    bytes: Cell<usize>,
    pub(super) rendered: RefCell<Option<iced::advanced::graphics::text::editor::Weak>>,
}

pub(crate) fn offset(text: &str, p: Position) -> usize {
    let start = if p.line == 0 {
        0
    } else {
        text.match_indices('\n')
            .nth(p.line - 1)
            .map_or(text.len(), |(i, _)| i + 1)
    };
    text.floor_char_boundary(
        start
            + p.column
                .min(text[start..].find('\n').unwrap_or(text.len() - start)),
    )
}
pub(crate) fn position(text: &str, index: usize) -> Position {
    let before = &text[..text.floor_char_boundary(index.min(text.len()))];
    Position {
        line: before.bytes().filter(|b| *b == b'\n').count(),
        column: before.rsplit('\n').next().unwrap_or("").len(),
    }
}
// Iced returns owned lines. Reuse the first line allocation, append LF once
// per following line and resolve both offsets during that same traversal.
// Only retain a capacity hint. The editor stays the sole source of truth.
fn capture(buffer: &Content, revision: u64, bytes: &Cell<usize>) -> Checkpoint {
    capture_lines(buffer, revision, bytes, buffer.lines().map(|l| l.text))
}
fn capture_lines<'a>(
    buffer: &Content,
    revision: u64,
    bytes: &Cell<usize>,
    lines: impl Iterator<Item = Cow<'a, str>>,
) -> Checkpoint {
    let c = buffer.cursor();
    let anchor = c.selection.unwrap_or(c.position);
    let mut result = Checkpoint {
        rich: None,
        text: String::new(),
        cursor: 0,
        anchor: 0,
        revision,
    };
    let count = buffer.line_count();
    for (n, line) in lines.enumerate() {
        if n > 0 {
            result.text.push('\n');
        }
        let index =
            |p: Position| result.text.len() + line.floor_char_boundary(p.column.min(line.len()));
        if n == c.position.line {
            result.cursor = index(c.position);
        }
        if n == anchor.line {
            result.anchor = index(anchor);
        }
        if n == 0 {
            result.text = line.into_owned();
            if count > 1 {
                let remaining = bytes.get().saturating_sub(result.text.len());
                // An edit can shrink a large file to just a few lines.
                result
                    .text
                    .reserve_exact(remaining.min(count.saturating_mul(1024)) + 256);
            }
        } else {
            result.text.push_str(&line);
        }
    }
    bytes.set(result.text.len());
    result
}

impl Tab {
    pub fn from(id: Id, mut s: Snapshot) -> Self {
        if s.rich.is_some() {
            s.mode = Mode::Source;
            s.manual_language = true;
            s.language = "txt".into();
        }
        let mut t = Self {
            import_name: None,
            extra_view: Default::default(),
            id,
            number: if s.number == 0 { id } else { s.number },
            file: s.file,
            rich: s.rich,
            typing_style: None,
            media: Default::default(),
            pictures: vec![],
            strikes: vec![],
            headings: None,
            show_source: s.language == "md" && s.text.len() > crate::visual::MAX_VISUAL,
            manual_language: s.manual_language,
            language: s.language,
            mode: s.mode,
            pinned: s.pinned,
            buffer: bulk::content(&s.text),
            history: History::new(s.dirty),
            preview: vec![],
            words: 0,
            chars: 0,
            spelling: vec![],
            inspected: None,
            spelling_lines: vec![],
            typing: None,
            stats_dirty: true,
            pending_line: None,
            scroll: s.scroll.max(0),
            restore_scroll: s.source_offset.is_none() && s.scroll > 0,
            initial_scroll: Cell::new(None),
            source_offset: Cell::new(s.source_offset),
            preview_offset: s.preview_offset.max(0.),
            restore_preview: s.preview_offset > 0.,
            extra: vec![],
            projection: None,
            viewport: Cell::new(0.),
            page_rows: Cell::new(1.),
            scroll_range: Cell::new(0.),
            pairs: input::Pairs::default(),
            bytes: Cell::new(s.text.len()),
            rendered: RefCell::default(),
        };
        t.locate(&s.text, s.cursor, s.anchor);
        t.initial_scroll.set(s.source_offset);
        t.refresh_text(&s.text);
        t
    }
    pub fn highlight_language(&self) -> &str {
        if self.chars > 1_500_000 {
            "txt"
        } else {
            &self.language
        }
    }
    pub fn title(&self) -> String {
        self.file
            .as_ref()
            .and_then(|f| f.path.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .or_else(|| self.import_name.clone())
            .unwrap_or_else(|| {
                if self.number == 1 {
                    "Untitled".into()
                } else {
                    format!("Untitled {}", self.number)
                }
            })
    }
    fn capture_current(&self) -> Checkpoint {
        let mut cp = self.capture_text();
        cp.rich = self.rich.clone();
        cp
    }
    fn capture_text(&self) -> Checkpoint {
        // Content::lines allocates one string per row. An unchanged editor
        // lets us borrow the actual lines, including in inactive tabs.
        // Iced expires the weak handle on mutation. Never keep a strong
        // reference across an edit, and fall back before the first draw.
        if let Some(editor) = self.rendered.borrow().as_ref().and_then(|w| w.upgrade()) {
            return capture_lines(
                &self.buffer,
                self.history.revision,
                &self.bytes,
                editor
                    .buffer()
                    .lines
                    .iter()
                    .map(|l| Cow::Borrowed(l.text())),
            );
        }
        capture(&self.buffer, self.history.revision, &self.bytes)
    }
    pub fn source(&self) -> String {
        self.capture_current().text
    }
    pub fn snapshot(&self) -> Snapshot {
        let v = self.capture_current();
        Snapshot {
            rich: self.rich.clone(),
            number: self.number,
            text: v.text,
            file: self.file.clone(),
            dirty: self.history.dirty(),
            cursor: v.cursor,
            anchor: v.anchor,
            mode: self.mode,
            language: self.language.clone(),
            manual_language: self.manual_language,
            pinned: self.pinned,
            scroll: self.scroll,
            source_offset: self.source_offset.get(),
            preview_offset: self.preview_offset,
        }
    }
    pub fn selection(&self, text: &str) -> Range<usize> {
        let c = self.buffer.cursor();
        let i = offset(text, c.position);
        let j = c.selection.map_or(i, |p| offset(text, p));
        i.min(j)..i.max(j)
    }
    pub fn locate(&mut self, text: &str, cursor: usize, anchor: usize) {
        let pos = position(text, cursor);
        self.move_caret(pos, position(text, anchor));
    }
    pub fn move_caret(&mut self, pos: Position, anchor: Position) {
        self.media.selected = None;
        self.initial_scroll.take();
        self.projection = None;
        self.extra.clear();
        self.pairs = input::Pairs::default();
        // move_to(None) leaves the previous selection in Iced 0.14.
        // An empty Some selection consumes the next backspace.
        if pos == anchor && self.buffer.cursor().selection.is_some() {
            self.buffer.perform(ed::Action::Move(ed::Motion::Right));
        }
        self.buffer.move_to(Cursor {
            position: pos,
            selection: (pos != anchor).then_some(anchor),
        });
    }
    fn invalidate(&mut self) {
        self.media.selected = None;
        self.projection = None;
        self.extra.clear();
        self.stats_dirty = true;
        self.pending_line = None;
        self.typing = None;
        self.pairs = input::Pairs::default();
        self.spelling_lines.clear();
        self.spelling.clear();
        self.inspected = None;
    }
    pub fn edit(&mut self, action: ed::Action) {
        self.initial_scroll.take();
        if self.project_input(&action) {
            return;
        }
        if !matches!(action, ed::Action::Scroll { .. }) {
            self.media.selected = None;
            self.extra.clear();
        }
        if self.rich.is_some() {
            if let ed::Action::Edit(edit) = action {
                self.edit_rich(edit);
                return;
            }
            if !matches!(action, ed::Action::Scroll { .. }) {
                self.typing_style = None;
            }
        }
        self.pairs = input::Pairs::default();
        self.typing = None;
        let typing = matches!(&action,ed::Action::Edit(ed::Edit::Insert(c)) if c.is_alphabetic() || *c=='\'');
        // A mouse or key action in the freshly opened view takes precedence.
        self.restore_scroll = false;
        if let ed::Action::Edit(ed::Edit::Paste(ref text)) = action
            && bulk::large(text)
        {
            self.paste_lines(text);
            return;
        }
        if let ed::Action::Scroll { lines } = action {
            self.scroll = self
                .scroll
                .saturating_add(lines)
                .clamp(0, self.buffer.line_count() as i32);
        }
        if let ed::Action::Edit(edit) = action {
            self.apply_edit(edit);
            if typing {
                self.typing = Some(self.buffer.cursor().position);
            }
            return;
        }
        self.history.break_group();
        let semantic = matches!(action, ed::Action::SelectWord | ed::Action::SelectLine);
        self.buffer.perform(action);
        // Iced's semantic selections report the click position at both ends.
        // Materialize their real extent for wrapping, bulk paste, and undo.
        if semantic && let Some(selected) = self.buffer.selection().filter(|s| !s.is_empty()) {
            self.buffer.perform(ed::Action::Move(ed::Motion::Left));
            let start = self.buffer.cursor().position;
            let mut end = position(&selected, selected.len());
            if end.line == 0 {
                end.column += start.column;
            }
            end.line += start.line;
            self.move_caret(end, start);
        }
    }
    pub fn replace(&mut self, text: &str, selection: Range<usize>) {
        let previous = self.capture_current();
        if previous.text != text {
            if self.rich.is_some() {
                self.restyle_replacement(&previous.text, text);
            }
            self.history.record(previous);
            self.invalidate();
            self.bytes.set(text.len());
            self.buffer = bulk::content(text);
        }
        self.locate(text, selection.end, selection.start);
    }
    pub fn set_language(&mut self, language: String, manual: bool) {
        self.projection = None;
        self.manual_language = manual;
        if self.language != language {
            self.pairs = input::Pairs::default();
            self.show_source = false;
            self.language = language;
            self.spelling.clear();
            self.spelling_lines.clear();
            self.inspected = None;
        }
        if self.language != "md" {
            self.mode = Mode::Source;
        }
    }
    pub fn refresh(&mut self) {
        if self.mode == Mode::Source {
            self.refresh_source_counts();
        } else {
            self.refresh_text(&self.source());
        }
    }
    pub(super) fn refresh_stats(&mut self, text: &str) {
        self.pending_line = None;
        if self.detect_language()
            && let Some(lang) = super::syntax::detect(text)
        {
            self.set_language(lang.into(), false);
        }
        self.words = text.split_whitespace().count();
        self.chars = text.chars().count();
        self.stats_dirty = false;
    }
    pub(super) fn refresh_text(&mut self, text: &str) {
        self.refresh_stats(text);
        self.preview = if self.mode != Mode::Source {
            markdown::parse(text).collect()
        } else {
            vec![]
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn large_source_snapshot_and_undo_retain_offsets() {
        let mut source = "αβγ hello!\n".repeat(20_000);
        let anchor = source.len();
        source.push_str("кіт\n");
        let mut t = Tab::from(
            1,
            Snapshot {
                text: source.clone(),
                cursor: source.len(),
                anchor,
                ..Snapshot::default()
            },
        );
        let before = t.snapshot();
        assert_eq!((before.anchor, before.cursor), (anchor, source.len()));
        assert_eq!(before.text, source);
        t.edit(ed::Action::Edit(ed::Edit::Insert('🦀')));
        assert_eq!(t.snapshot().cursor, anchor + 4);
        t.step(false);
        let after = t.snapshot();
        assert_eq!((after.anchor, after.cursor), (anchor, source.len()));
        assert_eq!(after.text, source);
    }

    #[test]
    #[ignore = "manual release comparison of large-document checkpoints"]
    fn benchmark_checkpoint() {
        use std::{hint::black_box, time::Instant};
        let text = "export const value = 'syntax text λ with a longer line for checkpoints.';\n"
            .repeat(20000);
        let t = Tab::from(
            1,
            Snapshot {
                text: text.clone(),
                cursor: text.len(),
                anchor: text.len() / 2,
                ..Snapshot::default()
            },
        );
        let old = || {
            let text = nsx_application::normalized(&t.buffer.text());
            let c = t.buffer.cursor();
            let cursor = offset(&text, c.position);
            Checkpoint {
                rich: None,
                anchor: c.selection.map_or(cursor, |p| offset(&text, p)),
                cursor,
                text,
                revision: 0,
            }
        };
        let new = || capture(&t.buffer, 0, &t.bytes);
        let first = old();
        let second = new();
        assert_eq!(first.text, second.text);
        assert_eq!((first.cursor, first.anchor), (second.cursor, second.anchor));
        let mut timings = [Vec::new(), Vec::new()];
        for i in 0..40 {
            for j in 0..2 {
                let n = (i + j) % 2;
                let start = Instant::now();
                let value = if n == 0 { old() } else { new() };
                timings[n].push(start.elapsed().as_micros());
                black_box(value);
            }
        }
        for (name, mut samples) in ["previous", "single pass"].into_iter().zip(timings) {
            samples.sort_unstable();
            println!(
                "{name} {} bytes, 40 iterations median={}us p95={}us",
                text.len(),
                (samples[19] + samples[20]) / 2,
                samples[37]
            );
        }
    }

    #[test]
    fn buffer_preserves_unicode_and_line_endings() {
        for source in ["λ🦀\n漢字\n", "abc", "\n", "a\n\n", ""] {
            let mut tab = Tab::from(
                1,
                Snapshot {
                    text: source.to_owned(),
                    cursor: source.len(),
                    anchor: 0,
                    ..Snapshot::default()
                },
            );
            assert_eq!(tab.source(), source);
            assert_eq!(tab.selection(source), 0..source.len());
            tab.replace("test", 4..4);
            tab.step(false);
            assert_eq!(tab.source(), source);
        }
    }
}
