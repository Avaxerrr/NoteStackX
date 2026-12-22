//! Inline editing of rendered Markdown. The real tab stays in source mode.
//! The disposable projection never participates in recovery, saves or undo.
mod blocks;
mod links;
mod projection;
pub(super) use links::{Input, Link};
mod inline;
mod interaction;
use super::*;
pub(super) use blocks::Block;
use document::{offset, position};
use projection::Projection;

pub(super) const MAX_VISUAL: usize = 256 * 1024;
pub(super) struct Editor {
    pub tab: Tab,
    map: Projection,
    pub(super) revision: u64,
    dark: bool,
    code_lines: Vec<usize>,
    raw_cursor: ed::Cursor,
    pending: Vec<Format>,
    active_marks: Vec<Format>,
    picture_ranges: Vec<std::ops::Range<usize>>,
    pub(super) decorations: Arc<std::collections::BTreeMap<usize, Block>>,
    pub(super) checks: std::collections::BTreeMap<(usize, usize), usize>,
    picture_ids: Vec<iced::advanced::image::Id>,
}

impl Editor {
    pub(super) fn inline_code(&self, line: usize) -> Option<(usize, &[std::ops::Range<usize>])> {
        let base = *self.code_lines.get(line)?;
        let end = self
            .code_lines
            .get(line + 1)
            .copied()
            .unwrap_or(self.map.shown.len());
        let start = self.map.code.partition_point(|r| r.end <= base);
        let count = self.map.code[start..].partition_point(|r| r.start < end);
        (count > 0).then_some((base, &self.map.code[start..start + count]))
    }
    pub(super) fn has_images(&self) -> bool {
        !self.map.images.is_empty()
    }
    fn build(t: &Tab, dark: bool, previous: Option<Self>) -> Option<Self> {
        if !t.stats_dirty && t.chars > MAX_VISUAL {
            return None;
        }
        let raw = t.source();
        if raw.len() > MAX_VISUAL {
            return None;
        }
        let (mut map, rich) = Projection::new(raw, dark);
        let mut tab = if let Some(old) = previous.filter(|e| e.tab.source() == map.shown) {
            old.tab
        } else {
            Tab::from(
                t.id,
                Snapshot {
                    text: map.shown.clone(),
                    manual_language: true,
                    ..Snapshot::default()
                },
            )
        };
        tab.history.revision = tab.history.revision.wrapping_add(1);
        tab.media.selected = None;
        tab.rich = Some(Arc::new(rich));
        tab.headings =
            (!map.headings.is_empty()).then(|| Arc::new(std::mem::take(&mut map.headings)));
        tab.words = map
            .shown
            .split_whitespace()
            .filter(|s| !matches!(*s, "│" | "☐" | "☑" | "•"))
            .count();
        tab.chars = map.shown.chars().count();
        tab.strikes = std::mem::take(&mut map.strikes);
        if !tab.strikes.is_empty() {
            tab.spelling_lines = std::iter::once(0)
                .chain(map.shown.match_indices('\n').map(|(i, _)| i + 1))
                .collect();
        }
        let (decorations, checks) = map.decorations();
        let mut editor = Self {
            tab,
            code_lines: if map.code.is_empty() {
                Vec::new()
            } else {
                std::iter::once(0)
                    .chain(map.shown.match_indices('\n').map(|(n, _)| n + 1))
                    .collect()
            },
            map,
            dark,
            raw_cursor: t.buffer.cursor(),
            pending: vec![],
            active_marks: vec![],
            revision: t.history.revision,
            picture_ids: vec![],
            picture_ranges: vec![],
            decorations: Arc::new(decorations),
            checks,
        };
        editor.set_cursor(t.buffer.cursor());
        editor.pictures(t);
        editor.spelling(t);
        Some(editor)
    }
    // Suggestions and their original ranges belong only to the source.
    // Skip checks inside hidden URLs or Markdown punctuation.
    pub(super) fn spelling(&mut self, t: &Tab) {
        self.tab.spelling.clear();
        self.tab.typing = t
            .typing
            .map(|p| position(&self.map.shown, self.map.display(offset(&self.map.raw, p))));
        for s in &t.spelling {
            let range = self.map.display(s.range.start)..self.map.display(s.range.end);
            if !range.is_empty() && self.map.shown.get(range.clone()) == Some(&s.word) {
                self.tab.spelling.push(Spelling {
                    range,
                    word: String::new(),
                    suggestions: Vec::new(),
                });
            }
        }
        if self.tab.strikes.is_empty() {
            self.tab.spelling_lines.clear();
            if !self.tab.spelling.is_empty() {
                self.tab.spelling_lines = std::iter::once(0)
                    .chain(self.map.shown.match_indices('\n').map(|(n, _)| n + 1))
                    .collect();
            }
        }
    }
    fn pictures(&mut self, t: &Tab) {
        if self
            .picture_ids
            .iter()
            .copied()
            .eq(t.pictures.iter().map(|(_, h)| h.id()))
        {
            return;
        }
        self.tab.media.selected = None;
        self.picture_ids = t.pictures.iter().map(|(_, h)| h.id()).collect();
        self.tab.pictures.clear();
        self.picture_ranges.clear();
        self.tab.history.revision = self.tab.history.revision.wrapping_add(1);
        let rich = Arc::make_mut(self.tab.rich.as_mut().unwrap());
        rich.positions.clear();
        for (url, line, range) in &self.map.images {
            if self.tab.pictures.len() >= nsx_application::rich::MAX_IMAGES {
                break;
            }
            if let Some(picture) = t.pictures.iter().find(|(name, _)| name == url) {
                rich.positions.insert(self.tab.pictures.len(), *line);
                self.tab.pictures.push(picture.clone());
                self.picture_ranges.push(range.clone());
            }
        }
    }
    fn set_cursor(&mut self, c: ed::Cursor) {
        self.raw_cursor = c;
        self.refresh_marks();
        self.pending.clear();
        let project = |pos| self.map.display(offset(&self.map.raw, pos));
        self.tab.locate(
            &self.map.shown,
            project(c.position),
            project(c.selection.unwrap_or(c.position)),
        );
    }
    pub fn sync_selection(&mut self, t: &mut Tab) {
        let c = self.tab.buffer.cursor();
        let (i, j) = (
            offset(&self.map.shown, c.position),
            offset(&self.map.shown, c.selection.unwrap_or(c.position)),
        );
        let range = self.map.range(i.min(j)..i.max(j));
        let (a, b) = if i < j {
            (range.start, range.end)
        } else {
            (range.end, range.start)
        };
        t.move_caret(position(&self.map.raw, a), position(&self.map.raw, b));
        self.raw_cursor = t.buffer.cursor();
        self.refresh_marks();
    }
    pub fn raw_offset(&self, pos: ed::Position) -> usize {
        self.map.caret(offset(&self.map.shown, pos))
    }
}

impl App {
    pub(super) fn open_visual(&mut self) -> Task<Msg> {
        if self.tab().language != "md" || self.tab().rich.is_some() {
            self.tell("Formatted editing is available in Markdown notes.");
            return Task::none();
        }
        if self.visual.is_some() {
            return focus_editor();
        }
        self.visual = Editor::build(self.tab(), self.prefs.dark, None);
        let fallback = self.visual.is_none();
        if fallback {
            self.tell("Using Source for Markdown larger than 256 KiB.");
        }
        self.workspace.companion = None;
        let t = self.tab_mut();
        t.show_source = fallback;
        t.mode = Mode::Source;
        t.extra.clear();
        t.preview.clear();
        self.pending = true;
        focus_editor()
    }
    pub(super) fn sync_visual(&mut self) {
        let t = self.tab();
        if t.show_source
            || t.language != "md"
            || t.rich.is_some()
            || t.mode != Mode::Source
            || self.workspace.companion.is_some()
            || !t.extra.is_empty()
            || t.collapsed()
        {
            self.visual = None;
            return;
        }
        let dark = self.prefs.dark;
        let Some(mut editor) = self.visual.take().filter(|v| v.tab.id == self.tab().id) else {
            self.visual = Editor::build(self.tab(), dark, None);
            if self.visual.is_none() {
                self.tab_mut().show_source = true;
            }
            return;
        };
        let t = self.tab();
        if editor.revision != t.history.revision || editor.dark != dark {
            self.visual = Editor::build(t, dark, Some(editor));
            if self.visual.is_none() {
                self.tab_mut().show_source = true;
                self.tell("Switched to source for a large Markdown note.")
            }
        } else {
            if t.buffer.cursor() != editor.raw_cursor {
                editor.set_cursor(t.buffer.cursor());
            }
            editor.pictures(t);
            self.visual = Some(editor);
        }
    }
    pub(super) fn edit_visual(&mut self, a: ed::Action) -> Task<Msg> {
        self.last_hit = None;
        let Some(mut editor) = self.visual.take() else {
            return Task::none();
        };
        if let ed::Action::Edit(ed::Edit::Paste(ref text)) = a
            && (text.len() > MAX_VISUAL || text.match_indices('\n').nth(511).is_some())
        {
            // Reuse the source buffer's bounded multiline insertion. This
            // avoids repeatedly shifting every following line in the shadow.
            let task = self.handle_edit(Msg::Edit(a));
            self.visual = Some(editor);
            return task;
        }
        if !matches!(a, ed::Action::Edit(_)) {
            let scroll = matches!(a, ed::Action::Scroll { .. });
            editor.tab.edit(a);
            if !scroll {
                editor.pending.clear();
                editor.sync_selection(self.tab_mut());
            }
            self.pending = true;
        } else {
            // Let the same text engine handle grapheme deletion, IME commits
            // and selections. Bound the diff to the old and new carets so a
            // repeated letter can't move an edit across an invisible marker.
            let raw_sel = self.tab().selection(&editor.map.raw);
            if let ed::Action::Edit(edit) = &a {
                let change = editor.map.structural(raw_sel.clone(), edit).or_else(|| {
                    if !raw_sel.is_empty() {
                        return None;
                    }
                    editor
                        .styled_insert(raw_sel.start, edit)
                        .map(|(s, i)| (s, i..i))
                });
                if let Some((raw, range)) = change {
                    let changed = raw != editor.map.raw;
                    self.tab_mut().replace(&raw, range);
                    if changed {
                        self.changed();
                    }
                    self.visual = Some(editor);
                    return Task::none();
                }
            }
            let old = &editor.map.shown;
            let selection = editor.tab.selection(old);
            editor.tab.buffer.perform(a.clone());
            let new = editor.tab.source();
            let cursor = offset(&new, editor.tab.buffer.cursor().position);
            if *old != new {
                let common = old
                    .bytes()
                    .zip(new.bytes())
                    .take_while(|(a, b)| a == b)
                    .count();
                let start = old.floor_char_boundary(common.min(selection.start).min(cursor));
                let tail = old[selection.end..]
                    .bytes()
                    .rev()
                    .zip(new[cursor..].bytes().rev())
                    .take_while(|(a, b)| a == b)
                    .count();
                let end = old.ceil_char_boundary(old.len() - tail);
                let cut = new.len() - (old.len() - end);
                let insert = &new[start..cut];
                let (raw, pos) = if start == end
                    && raw_sel.is_empty()
                    && editor.map.display(raw_sel.start) == start
                    && raw_sel.start > editor.map.caret(start)
                {
                    // An explicit style exit or an inserted link leaves the
                    // caret *after* its closing punctuation.
                    let mut raw = editor.map.raw.clone();
                    raw.insert_str(raw_sel.start, insert);
                    (raw, raw_sel.start + insert.len())
                } else {
                    editor.map.replace(start..end, insert)
                };
                if raw == editor.map.raw {
                    self.visual = Editor::build(self.tab(), editor.dark, None);
                    return Task::none();
                }
                // Most keystrokes translate to the identical source edit.
                // Preserve the normal bounded splice history and typing groups.
                let old_raw = &editor.map.raw;
                let range = self.tab().selection(old_raw);
                if matches!(a,ed::Action::Edit(ed::Edit::Insert(c)) if
                    pos==range.start+c.len_utf8() && raw.len()==old_raw.len()-range.len()+c.len_utf8()
                    && raw[..pos].ends_with(c)
                    && raw[..range.start]==old_raw[..range.start]
                    && raw[pos..]==old_raw[range.end..])
                {
                    self.tab_mut().edit(a);
                } else {
                    self.tab_mut().replace(&raw, pos..pos);
                }
                self.changed();
            } else {
                editor.sync_selection(self.tab_mut());
            }
        }
        self.visual = Some(editor);
        Task::none()
    }
}
