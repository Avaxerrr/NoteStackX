//! Keep one pre-edit line's totals until the next refresh. LF separates
//! independent words, so a same-line change cannot affect adjacent lines.
use super::*;
use crate::syntax;

#[derive(Clone, Copy)]
pub(super) struct LineCounts {
    index: usize,
    chars: usize,
    words: usize,
}
impl LineCounts {
    fn new(index: usize, line: &str) -> Self {
        Self {
            index,
            chars: line.chars().count(),
            words: line.split_whitespace().count(),
        }
    }
}

impl Tab {
    // Borrow the rendered line only while it is still current. Content::line
    // otherwise gives us an owned string, including before the first draw.
    pub(crate) fn with_line<T>(&self, index: usize, read: impl FnOnce(&str) -> T) -> Option<T> {
        if let Some(editor) = self.rendered.borrow().as_ref().and_then(|w| w.upgrade()) {
            return editor
                .buffer()
                .lines
                .get(index)
                .map(|line| read(line.text()));
        }
        self.buffer.line(index).map(|line| read(&line.text))
    }

    pub(super) fn before_line_edit(
        &self,
        index: usize,
        captured: Option<&str>,
    ) -> Option<LineCounts> {
        if self.mode != Mode::Source {
            return None;
        }
        if self.stats_dirty {
            // Never re-enable a partial count after an untracked edit.
            return self.pending_line.filter(|old| old.index == index);
        }
        let count = |line: &str| LineCounts::new(index, line);
        match captured {
            Some(line) => Some(count(line)),
            None => self.with_line(index, count),
        }
    }

    pub(super) fn detect_language(&self) -> bool {
        self.file.is_none()
            && !self.manual_language
            && self.mode == Mode::Source
            && self.language == "txt"
    }

    fn detect_prefix(&self) -> Option<&'static str> {
        let limit = syntax::DETECTION_BYTES;
        let mut prefix = String::with_capacity(self.bytes.get().min(limit));
        for index in 0..self.buffer.line_count() {
            if index > 0 {
                prefix.push('\n');
            }
            let truncated = self.with_line(index, |line| {
                let end = line.floor_char_boundary(line.len().min(limit - prefix.len()));
                prefix.push_str(&line[..end]);
                end < line.len()
            })?;
            if truncated || prefix.len() == limit {
                break;
            }
        }
        syntax::detect(&prefix)
    }

    pub(crate) fn refresh_source_counts(&mut self) {
        debug_assert_eq!(self.mode, Mode::Source);
        if !self.refresh_line_counts() {
            // A join, paste or undo may touch arbitrary lines. Count in place
            // without constructing a second document just for the status bar.
            let lines = self.buffer.line_count();
            let mut words = 0;
            let mut chars = lines.saturating_sub(1); // LF between lines
            for index in 0..lines {
                self.with_line(index, |line| {
                    words += line.split_whitespace().count();
                    chars += line.chars().count();
                })
                .expect("valid editor line");
            }
            self.words = words;
            self.chars = chars;
        }
        if self.detect_language()
            && let Some(lang) = self.detect_prefix()
        {
            self.set_language(lang.into(), false);
        }
        self.preview.clear();
        self.stats_dirty = false;
    }

    fn refresh_line_counts(&mut self) -> bool {
        let Some(old) = self.pending_line.take() else {
            return false;
        };
        if self.mode != Mode::Source {
            return false;
        }
        let Some(new) = self.with_line(old.index, |line| LineCounts::new(old.index, line)) else {
            return false;
        };
        self.words = self.words - old.words + new.words;
        self.chars = self.chars - old.chars + new.chars;
        true
    }
}
