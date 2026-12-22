//! NSX rich text uses UTF-8 byte ranges over the editable text. No UI or filesystem state.
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, ops::Range, sync::Arc};

pub const MAX_IMAGE_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_IMAGES: usize = 8;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Face {
    #[default]
    Sans,
    Serif,
    Mono,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Alignment {
    #[default]
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Style {
    pub face: Face,
    pub bold: bool,
    pub italic: bool,
    pub color: Option<u32>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Span {
    pub start: usize,
    pub end: usize,
    pub style: Style,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rich {
    pub spans: Vec<Span>,
    pub alignment: Alignment,
    /// Base64 of an embedded PNG or JPEG. There are never external paths here.
    pub images: Vec<Arc<str>>,
    /// Sparse overrides of the document alignment, indexed by LF paragraph.
    #[serde(
        default,
        skip_serializing_if = "BTreeMap::is_empty",
        deserialize_with = "sparse_map"
    )]
    pub paragraphs: BTreeMap<usize, Alignment>,
    /// Image index -> paragraph it follows. Unplaced images stay in the gallery.
    #[serde(
        default,
        skip_serializing_if = "BTreeMap::is_empty",
        deserialize_with = "sparse_map"
    )]
    pub positions: BTreeMap<usize, usize>,
}

// JSON maps normally keep only the last duplicate key. Reject ambiguous
// overrides instead of silently dropping information when the note is saved.
fn sparse_map<'de, D, V>(deserializer: D) -> Result<BTreeMap<usize, V>, D::Error>
where
    D: serde::Deserializer<'de>,
    V: Deserialize<'de>,
{
    use serde::de::{Error, MapAccess, Visitor};
    struct Sparse<V>(std::marker::PhantomData<V>);
    impl<'de, V: Deserialize<'de>> Visitor<'de> for Sparse<V> {
        type Value = BTreeMap<usize, V>;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("a nonempty map with unique integer keys")
        }
        fn visit_map<A: MapAccess<'de>>(self, mut it: A) -> Result<Self::Value, A::Error> {
            let mut values = BTreeMap::new();
            while let Some((k, v)) = it.next_entry::<usize, V>()? {
                if values.insert(k, v).is_some() {
                    return Err(A::Error::custom("duplicate position"));
                }
            }
            if values.is_empty() {
                return Err(A::Error::custom("omit empty layout maps"));
            }
            Ok(values)
        }
    }
    deserializer.deserialize_map(Sparse(std::marker::PhantomData))
}

impl Rich {
    pub fn version(&self) -> u8 {
        if self.paragraphs.is_empty() && self.positions.is_empty() {
            2
        } else {
            3
        }
    }
    pub fn alignment_at(&self, line: usize) -> Alignment {
        self.paragraphs
            .get(&line)
            .copied()
            .unwrap_or(self.alignment)
    }
    pub fn align_lines(&mut self, lines: Range<usize>, value: Alignment) {
        for i in lines {
            if self.alignment == value {
                self.paragraphs.remove(&i);
            } else {
                self.paragraphs.insert(i, value);
            }
        }
    }
    pub fn remove_image(&mut self, i: usize) {
        self.images.remove(i);
        self.positions = std::mem::take(&mut self.positions)
            .into_iter()
            .filter(|&(index, _)| index != i)
            .map(|(index, line)| (index - usize::from(index > i), line))
            .collect();
    }

    /// Keep the first paragraph's style on merges and inherit it on splits.
    /// A new line at the end of a paragraph starts below its pictures.
    pub fn rebase_paragraphs(&mut self, old: &str, range: Range<usize>, inserted: &str) {
        if self.paragraphs.is_empty() && self.positions.is_empty() {
            return;
        }
        let count = |s: &str| s.bytes().filter(|&b| b == b'\n').count();
        let removed = count(&old[range.clone()]);
        let added = count(inserted);
        if removed == added {
            return;
        }
        let first = count(&old[..range.start]);
        let last = first + removed;
        let alignment = self.alignment_at(first);
        let following = self.paragraphs.split_off(&(last + 1));
        drop(self.paragraphs.split_off(&first));
        self.align_lines(first..first + added + 1, alignment);
        for (line, a) in following {
            self.paragraphs.insert(line - removed + added, a);
        }
        let suffix = &old[range.end..];
        for line in self.positions.values_mut() {
            if *line > last {
                *line = *line - removed + added;
            } else if *line >= first {
                *line = if *line == first && (suffix.is_empty() || suffix.starts_with('\n')) {
                    first
                } else {
                    first + added
                };
            }
        }
    }

    pub fn validate(&self, text: &str) -> Result<(), String> {
        if text.contains('\r') || text.contains('\0') {
            return Err("Rich text must use LF line endings and no null characters.".into());
        }
        if self.version() == 3 {
            let last_line = text.bytes().filter(|&b| b == b'\n').count();
            if self.paragraphs.keys().any(|&i| i > last_line)
                || self
                    .positions
                    .iter()
                    .any(|(&index, &line)| index >= self.images.len() || line > last_line)
            {
                return Err("Invalid paragraph or picture position.".into());
            }
        }
        let mut last = 0;
        for s in &self.spans {
            if s.start < last
                || s.start >= s.end
                || !text.is_char_boundary(s.start)
                || !text.is_char_boundary(s.end)
                || s.style.color.is_some_and(|c| c > 0xffffff)
            {
                return Err("Invalid rich text range or color.".into());
            }
            last = s.end;
        }
        if self.images.len() > MAX_IMAGES {
            return Err("At most eight pictures per note.".into());
        }
        let mut remaining = MAX_IMAGE_BYTES;
        for image in &self.images {
            if image.len() > remaining.div_ceil(3) * 4 {
                return Err("Pictures exceed 4 MiB total.".into());
            }
            let bytes = STANDARD
                .decode(image.as_bytes())
                .map_err(|_| "Invalid embedded picture.")?;
            if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") && !bytes.starts_with(&[255, 216, 255]) {
                return Err("Only PNG and JPEG pictures are supported.".into());
            }
            remaining = remaining
                .checked_sub(bytes.len())
                .ok_or("Pictures exceed 4 MiB total.")?;
        }
        Ok(())
    }
    pub fn bytes(&self) -> usize {
        self.spans.len() * std::mem::size_of::<Span>()
            + (self.paragraphs.len() + self.positions.len()) * 3 * std::mem::size_of::<usize>()
            + self.images.iter().map(|i| i.len()).sum::<usize>()
    }
    pub fn at(&self, pos: usize) -> Style {
        self.spans
            .get(self.spans.partition_point(|s| s.end <= pos))
            .filter(|s| s.start <= pos)
            .map(|s| s.style)
            .unwrap_or_default()
    }

    /// Rebase all affected spans after one replacement. Unchanged ends
    /// retain their styles, including when deleting a multibyte selection.
    pub fn splice(&mut self, range: Range<usize>, len: usize, style: Style) {
        let mut out = Vec::new();
        for s in self.spans.iter().take_while(|s| s.start < range.start) {
            push(&mut out, s.start..s.end.min(range.start), s.style);
        }
        let new_end = range.start + len;
        push(&mut out, range.start..new_end, style);
        for s in self.spans.iter().filter(|s| s.end > range.end) {
            push(
                &mut out,
                (s.start.max(range.end) - range.end + new_end)..(s.end - range.end + new_end),
                s.style,
            );
        }
        self.spans = out;
    }

    pub fn change(&mut self, range: Range<usize>, change: impl Fn(Style) -> Style) {
        let mut out = Vec::new();
        let mut pos = range.start;
        for s in &self.spans {
            if s.end <= range.start {
                push(&mut out, s.start..s.end, s.style);
                continue;
            }
            if s.start < range.start {
                push(&mut out, s.start..range.start, s.style);
            }
            let gap_end = s.start.min(range.end);
            if gap_end > pos {
                push(&mut out, pos..gap_end, change(Style::default()));
                pos = gap_end;
            }
            let end = s.end.min(range.end);
            if end > pos {
                push(&mut out, pos..end, change(s.style));
                pos = end;
            }
            if s.end > range.end {
                push(&mut out, s.start.max(range.end)..s.end, s.style);
            }
        }
        push(&mut out, pos..range.end, change(Style::default()));
        self.spans = out;
    }
}
fn push(out: &mut Vec<Span>, range: Range<usize>, style: Style) {
    if range.is_empty() || style == Style::default() {
        return;
    }
    if let Some(last) = out.last_mut()
        && last.end == range.start
        && last.style == style
    {
        last.end = range.end;
    } else {
        out.push(Span {
            start: range.start,
            end: range.end,
            style,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn paragraph_indices_survive_unicode_splits_joins_and_removal() {
        let mut r = Rich {
            images: vec!["iVBORw0KGgo=".into(), "iVBORw0KGgo=".into()],
            ..Default::default()
        };
        r.positions.insert(0, 1);
        r.positions.insert(1, 2);
        r.align_lines(1..2, Alignment::Right);
        r.rebase_paragraphs("a\nλb\nc", 4..4, "\n");
        assert_eq!(r.alignment_at(2), Alignment::Right);
        assert_eq!(r.positions[&0], 2);
        assert_eq!(r.positions[&1], 3);
        r.rebase_paragraphs("a\nλ\nb\nc", 4..5, "");
        assert_eq!(r.alignment_at(1), Alignment::Right);
        assert_eq!(r.alignment_at(2), Alignment::Left);
        assert_eq!(r.positions[&0], 1);
        r.rebase_paragraphs("a\nλb\nc", 5..5, "\n");
        assert_eq!(r.positions[&0], 1);
        assert_eq!(r.positions[&1], 3);
        r.remove_image(0);
        assert_eq!(r.positions, BTreeMap::from([(0, 3)]));
        r.validate("a\nλb\n\nc").unwrap();
    }
    #[test]
    fn overlapping_styles_and_replacements_keep_scalar_boundaries() {
        let mut rich = Rich::default();
        rich.change(1..6, |s| Style { bold: true, ..s });
        rich.change(3..7, |s| Style { italic: true, ..s });
        rich.validate("aλ中字").unwrap_err();
        rich.validate("aλ中b").unwrap();
        assert!(rich.at(1).bold && !rich.at(1).italic);
        assert!(rich.at(3).bold && rich.at(3).italic);
        rich.splice(1..6, 4, Style::default());
        rich.validate("a🌍b").unwrap();
        assert_eq!(rich.spans.len(), 1);
        assert!(rich.at(5).italic);
    }
}
