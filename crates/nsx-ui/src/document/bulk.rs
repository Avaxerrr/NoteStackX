//! Cosmic Text inserts middle lines at the same Vec index repeatedly.
//! Append bounded groups in order to keep shifts small. The caller owns the
//! single undo record, so intermediate chunks never escape to the UI.
use super::*;
use ed::{Action, Edit};
use std::sync::Arc;

const GROUP: usize = 32;
pub(super) const BULK_LINES: usize = 512;
pub(super) fn large(text: &str) -> bool {
    text.len() >= BULK_LINES && text.match_indices('\n').nth(BULK_LINES - 1).is_some()
}

fn append(buffer: &mut Content, text: &str) {
    let paste = |buffer: &mut Content, s: &str| {
        buffer.perform(Action::Edit(Edit::Paste(Arc::new(s.into()))))
    };
    let origin = buffer.cursor();
    // Iced remembers only the most recent changed line. Insert the first
    // line last so a reused syntax parser restarts at the original caret.
    let (first, rest) = text.split_at(text.find('\n').unwrap() + 1);
    let mut offset = 0;
    for (i, _) in rest.match_indices('\n').skip(GROUP - 1).step_by(GROUP) {
        paste(buffer, &rest[offset..=i]);
        offset = i + 1;
    }
    if offset < rest.len() {
        paste(buffer, &rest[offset..]);
    }
    let mut end = buffer.cursor();
    end.position.line += 1;
    buffer.move_to(origin);
    paste(buffer, first);
    buffer.move_to(end);
}

pub(super) fn content(text: &str) -> Content {
    // Bound layout before inserting lines, including short notes and hidden tabs.
    // The size threshold for splitting interactive pastes is independent.
    let multiline = text.contains('\n');
    if !multiline && text.len() < 4096 {
        return Content::with_text(text);
    }
    let mut buffer = crate::surface::Paint::bounded_content();
    if multiline {
        append(&mut buffer, text);
    } else {
        // Let the first visible layout shape long paragraphs at the actual
        // window width instead of shaping them first with unbounded metrics.
        buffer.perform(Action::Edit(Edit::Paste(Arc::new(text.into()))));
    }
    buffer
}

impl Tab {
    pub(super) fn paste_lines(&mut self, text: &str) {
        let cursor = self.buffer.cursor();
        if cursor.selection.is_none()
            && cursor.position.line + 1 == self.buffer.line_count()
            && self
                .buffer
                .line(cursor.position.line)
                .is_some_and(|l| cursor.position.column == l.text.len())
        {
            self.checkpoint();
            self.bytes.set(self.bytes.get() + text.len());
            append(&mut self.buffer, text);
            return;
        }
        // Shifting an existing suffix on every insertion would still be
        // quadratic. Splice once into the snapshot and rebuild by appending.
        let old = self.capture_current();
        let start = old.cursor.min(old.anchor);
        let end = old.cursor.max(old.anchor);
        let mut next = String::with_capacity(old.text.len() - (end - start) + text.len());
        next.push_str(&old.text[..start]);
        next.push_str(text);
        next.push_str(&old.text[end..]);
        self.history.record(old);
        self.invalidate();
        self.bytes.set(next.len());
        self.buffer = content(&next);
        self.locate(&next, start + text.len(), start + text.len());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multiline_restore_preserves_selection_and_first_undo() {
        for lines in [1, 2, GROUP, GROUP + 1, 500, 511, 512] {
            for suffix in ["", "last 🦀"] {
                let text = "λ\t  \n".repeat(lines) + suffix;
                for (cursor, anchor) in [
                    (0, 0),
                    (text.len(), text.len()),
                    (text.len(), 2),
                    (2, text.len()),
                ] {
                    let mut tab = Tab::from(
                        1,
                        Snapshot {
                            text: text.clone(),
                            cursor,
                            anchor,
                            ..Snapshot::default()
                        },
                    );
                    layout_buffer(&tab.buffer);
                    assert_eq!(tab.source(), text);
                    assert_eq!(tab.buffer.line_count(), lines + 1);
                    assert!(!tab.history.dirty());
                    tab.edit(Action::Edit(Edit::Insert('X')));
                    let mut expected = text.clone();
                    expected.replace_range(cursor.min(anchor)..cursor.max(anchor), "X");
                    assert_eq!(tab.source(), expected);
                    tab.step(false);
                    let restored = tab.snapshot();
                    assert_eq!(restored.text, text);
                    assert_eq!((restored.cursor, restored.anchor), (cursor, anchor));
                }
            }
        }
    }

    fn layout_buffer(buffer: &Content) {
        use iced::{
            Size, Theme,
            advanced::{Widget, layout, widget::Tree},
        };
        let mut e: ed::TextEditor<'_, _, crate::Msg, Theme, crate::surface::Paint> =
            ed::TextEditor::new(buffer)
                .font(crate::design::ui_font())
                .size(16.)
                .height(iced::Fill)
                .on_action(crate::Msg::Edit);
        let mut tree = Tree {
            tag: e.tag(),
            state: e.state(),
            children: e.children(),
        };
        let node = e.layout(
            &mut tree,
            &crate::surface::Paint::default(),
            &layout::Limits::new(Size::ZERO, Size::new(960., 680.)),
        );
        assert!(node.size().height > 0.);
    }
    #[test]
    #[ignore = "manual release comparison of multiline note construction and first layout"]
    fn benchmark_note_layout() {
        for rows in [1, 16, 100, 500] {
            let text = "A note with a short line of text for testing the editor.\n".repeat(rows);
            let mut times = [Vec::new(), Vec::new()];
            for i in 0..32 {
                for n in [i % 2, 1 - i % 2] {
                    let start = std::time::Instant::now();
                    let mut buffer = if n == 0 {
                        Content::with_text(&text)
                    } else {
                        content(&text)
                    };
                    buffer.move_to(Cursor {
                        position: Position { line: 0, column: 0 },
                        selection: None,
                    });
                    layout_buffer(&buffer);
                    if i >= 2 {
                        times[n].push(start.elapsed().as_micros());
                    }
                    assert_eq!(buffer.line_count(), rows + 1);
                }
            }
            for (name, mut samples) in ["previous", "bounded"].into_iter().zip(times) {
                samples.sort_unstable();
                println!(
                    "{rows} rows {name} median={}us p95={}us",
                    (samples[14] + samples[15]) / 2,
                    samples[28]
                );
            }
        }
    }

    #[test]
    #[ignore = "manual release timing of initial layout without rasterization"]
    fn benchmark_first_layout() {
        let text = "NoteStackX • alpha beta gamma delta abcdefghijklmnopqrstuvwxyz 0123456789 🦀\n"
            .repeat(20000);
        let mut times = [Vec::new(), Vec::new()];
        for i in 0..12 {
            for j in 0..2 {
                let n = (i + j) % 2;
                let start = std::time::Instant::now();
                let mut buffer = if n == 0 {
                    Content::new()
                } else {
                    crate::surface::Paint::bounded_content()
                };
                append(&mut buffer, &text);
                let line = if i % 2 == 0 { 0 } else { 20000 };
                buffer.move_to(Cursor {
                    position: Position { line, column: 0 },
                    selection: None,
                });
                layout_buffer(&buffer);
                if i >= 2 {
                    times[n].push(start.elapsed().as_micros());
                }
                assert_eq!(buffer.cursor().position.line, line);
                assert_eq!(buffer.line_count(), 20001);
            }
        }
        for (name, mut samples) in ["unbounded", "bounded"].into_iter().zip(times) {
            samples.sort_unstable();
            println!(
                "append and first layout {name} median={}us max={}us",
                (samples[4] + samples[5]) / 2,
                samples[9]
            );
        }
    }

    #[test]
    fn large_paste_is_one_edit_at_end_or_replacing_a_selection() {
        let src = "abc🙂\nxyz\né";
        for (cursor, anchor) in [
            (src.len(), src.len()),
            (7, 7),
            (3, 10),
            (10, 3),
            (src.len(), 0),
        ] {
            for text in ["λ🦀\n".repeat(512), format!("{}\nlast", "\n".repeat(543))] {
                let mut t = Tab::from(
                    1,
                    Snapshot {
                        text: src.into(),
                        cursor,
                        anchor,
                        ..Snapshot::default()
                    },
                );
                let expected = format!(
                    "{}{text}{}",
                    &src[..cursor.min(anchor)],
                    &src[cursor.max(anchor)..]
                );
                let caret = cursor.min(anchor) + text.len();
                t.edit(Action::Edit(Edit::Paste(Arc::new(text))));
                assert_eq!(t.source(), expected);
                assert_eq!(t.history.revision, 1);
                assert_eq!((t.snapshot().cursor, t.snapshot().anchor), (caret, caret));
                t.step(false);
                assert_eq!(t.source(), src);
                assert_eq!((t.snapshot().cursor, t.snapshot().anchor), (cursor, anchor));
                t.step(true);
                assert_eq!(t.source(), expected);
                assert_eq!(t.snapshot().cursor, caret);
            }
        }
    }
}
