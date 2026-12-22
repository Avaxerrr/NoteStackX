//! NoteStackX editor cache. Plain paragraph buffers retain upstream behavior.
use super::{Buffer, BufferLine};
use core::ops::Range;

// Leave a few screens on either side for short wheel reversals.
pub(super) const MARGIN: usize = 128;

#[derive(Clone, Debug, Default)]
pub(super) struct Cache {
    active: bool,
    lines: usize,
    touched: Range<usize>,
    caret: usize,
}

impl Buffer {
    pub(crate) fn prepare_viewport(&mut self, caret: usize) {
        let cache = &mut self.viewport;
        let len = self.lines.len();
        if !cache.active || len != cache.lines {
            // A structural edit can move cached lines and the old caret. Reconcile
            // once, not on every scroll step or ordinary single-line edit.
            cache.touched = 0..len;
            cache.lines = len;
            cache.active = true;
        } else if cache.caret != caret && !cache.touched.contains(&cache.caret) {
            if let Some(line) = self.lines.get_mut(cache.caret) {
                line.release_layout();
            }
        }
        cache.caret = caret;
    }
}

impl Cache {
    pub(super) fn touch(&mut self, line: usize) {
        if self.active && line != self.caret {
            if self.touched.is_empty() {
                self.touched = line..line + 1;
            } else {
                self.touched.start = self.touched.start.min(line);
                self.touched.end = self.touched.end.max(line + 1);
            }
        }
    }

    pub(super) fn trim(&mut self, lines: &mut [BufferLine], visible: Range<usize>) {
        if !self.active {
            return;
        }
        let keep = visible.start.saturating_sub(MARGIN)..visible.end.saturating_add(MARGIN);
        let start = self.touched.start.min(lines.len());
        let end = self.touched.end.min(lines.len());
        // Only walk ranges leaving the window. Iced reads the caret layout even
        // when the cursor is offscreen, so always keep its line available.
        for i in (start..end.min(keep.start)).chain(start.max(keep.end)..end) {
            if i != self.caret {
                lines[i].release_layout();
            }
        }
        self.touched = start.max(keep.start)..end.min(keep.end);
    }
}
