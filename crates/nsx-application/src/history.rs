//! Bounded, reversible undo groups. Coordinates within a line are UTF-8 byte offsets.
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

#[derive(Debug)]
pub struct Checkpoint {
    pub rich: Option<crate::RichData>,
    pub text: String,
    pub cursor: usize,
    pub anchor: usize,
    pub revision: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Location {
    pub line: usize,
    pub column: usize,
}

/// Replace start..end with text and restore the original directed selection.
/// restored_end is the end of that same range after replay.
#[derive(Debug)]
pub struct Splice {
    pub start: Location,
    pub end: Location,
    pub restored_end: Location,
    pub text: String,
    pub cursor: Location,
    pub anchor: Location,
    pub revision: u64,
}

#[derive(Debug)]
pub enum Change {
    Document(Checkpoint),
    Range(Splice),
}
impl Change {
    fn bytes(&self) -> usize {
        match self {
            Self::Document(c) => c.text.capacity() + c.rich.as_ref().map_or(0, |r| r.bytes()),
            Self::Range(s) => s.text.capacity(),
        }
    }
    fn revision(&self) -> u64 {
        match self {
            Self::Document(c) => c.revision,
            Self::Range(s) => s.revision,
        }
    }
}

#[derive(Default)]
struct Stack {
    entries: VecDeque<Change>,
    bytes: usize,
}
impl Stack {
    fn push(&mut self, change: Change) {
        self.bytes += change.bytes();
        self.entries.push_back(change);
        while self.entries.len() > 1 && (self.bytes > 16 * 1024 * 1024 || self.entries.len() > 150)
        {
            self.bytes -= self.entries.pop_front().unwrap().bytes();
        }
    }
    fn pop(&mut self) -> Option<Change> {
        let item = self.entries.pop_back()?;
        self.bytes -= item.bytes();
        Some(item)
    }
}
#[derive(Default)]
pub struct History {
    past: Stack,
    future: Stack,
    typing: Option<Instant>,
    pub revision: u64,
    saved: Option<u64>,
    next: u64,
}
impl History {
    pub fn new(dirty: bool) -> Self {
        Self {
            saved: (!dirty).then_some(0),
            ..Self::default()
        }
    }
    pub fn dirty(&self) -> bool {
        self.saved != Some(self.revision)
    }
    pub fn mark_saved(&mut self, revision: u64) {
        self.saved = Some(revision);
        self.break_group();
    }
    pub fn break_group(&mut self) {
        self.typing = None;
    }
    pub fn record(&mut self, point: Checkpoint) {
        self.past.push(Change::Document(point));
        self.advance(false);
    }
    pub fn record_range(&mut self, edit: Splice, typing: bool) {
        // Extend only contiguous typing. A selection replaced by the first
        // keystroke is retained exactly once, even as the new word grows.
        if typing
            && edit.start == edit.restored_end
            && self
                .typing
                .is_some_and(|at| at.elapsed() < Duration::from_millis(700))
            && let Some(Change::Range(last)) = self.past.entries.back_mut()
            && last.end == edit.start
        {
            last.end = edit.end;
        } else {
            self.past.push(Change::Range(edit));
        }
        self.advance(typing);
    }
    fn advance(&mut self, typing: bool) {
        self.typing = typing.then(Instant::now);
        self.future = Stack::default();
        self.next += 1;
        self.revision = self.next;
    }
    pub fn step(&mut self, redo: bool, inverse: impl FnOnce(&Change) -> Change) -> Option<Change> {
        self.break_group();
        let (from, to) = if redo {
            (&mut self.future, &mut self.past)
        } else {
            (&mut self.past, &mut self.future)
        };
        let item = from.pop()?;
        to.push(inverse(&item));
        self.revision = item.revision();
        Some(item)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn point(revision: u64) -> Checkpoint {
        Checkpoint {
            rich: None,
            text: "λ".into(),
            cursor: 0,
            anchor: 0,
            revision,
        }
    }
    #[test]
    fn save_finishing_behind_new_edits_does_not_mark_them_saved() {
        let mut h = History::new(false);
        h.record(point(0));
        h.record(point(1));
        h.mark_saved(1);
        assert!(h.dirty());
        assert_eq!(
            h.step(false, |_| Change::Document(point(2)))
                .unwrap()
                .revision(),
            1
        );
        assert!(!h.dirty());
        h.record(point(1));
        assert!(h.step(true, |_| unreachable!()).is_none());
        assert_eq!(h.revision, 3);
    }
    #[test]
    fn stack_evicts_oldest_and_retains_a_single_oversize_change() {
        let mut stack = Stack::default();
        for n in 0..160 {
            stack.push(Change::Document(point(n)));
        }
        assert_eq!(stack.entries.len(), 150);
        assert_eq!(stack.entries.front().unwrap().revision(), 10);
        stack.push(Change::Document(Checkpoint {
            rich: None,
            text: String::with_capacity(17 * 1024 * 1024),
            ..point(160)
        }));
        assert_eq!(stack.entries.len(), 1);
        assert_eq!(stack.pop().unwrap().revision(), 160);
        assert_eq!(stack.bytes, 0);
    }
}
