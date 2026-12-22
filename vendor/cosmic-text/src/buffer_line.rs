#[cfg(not(feature = "std"))]
use alloc::{string::String, vec::Vec};
use core::mem;

use crate::{
    Align, Attrs, AttrsList, Cached, FontSystem, LayoutLine, LineEnding, ShapeLine, Shaping, Wrap,
};

/// A line (or paragraph) of text that is shaped and laid out
#[derive(Clone, Debug)]
pub struct BufferLine {
    text: String,
    ending: LineEnding,
    attrs_list: AttrsList,
    align: Option<Align>,
    shape_opt: Cached<ShapeLine>,
    layout_opt: Cached<Vec<LayoutLine>>,
    evicted_rows: u32,
    attachment_rows: u16,
    editor_metrics: Option<crate::Metrics>,
    editor_table: bool,
    shaping: Shaping,
    metadata: Option<usize>,
}

impl BufferLine {
    /// Create a new line with the given text and attributes list
    /// Cached shaping and layout can be done using the [`Self::shape`] and
    /// [`Self::layout`] functions
    pub fn new<T: Into<String>>(
        text: T,
        ending: LineEnding,
        attrs_list: AttrsList,
        shaping: Shaping,
    ) -> Self {
        Self {
            text: text.into(),
            ending,
            attrs_list,
            align: None,
            shape_opt: Cached::Empty,
            layout_opt: Cached::Empty,
            evicted_rows: 0,
            attachment_rows: 0,
            editor_metrics: None,
            editor_table: false,
            shaping,
            metadata: None,
        }
    }

    /// Resets the current line with new internal values.
    ///
    /// Avoids deallocating internal caches so they can be reused.
    pub fn reset_new<T: Into<String>>(
        &mut self,
        text: T,
        ending: LineEnding,
        attrs_list: AttrsList,
        shaping: Shaping,
    ) {
        self.text = text.into();
        self.ending = ending;
        self.attrs_list = attrs_list;
        self.align = None;
        self.attachment_rows = 0;
        self.editor_metrics = None;
        self.editor_table = false;
        self.shape_opt.set_unused();
        self.evicted_rows = 0;
        self.layout_opt.set_unused();
        self.shaping = shaping;
        self.metadata = None;
    }

    /// Get current text
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Set text and attributes list
    ///
    /// Will reset shape and layout if it differs from current text and attributes list.
    /// Returns true if the line was reset
    pub fn set_text<T: AsRef<str>>(
        &mut self,
        text: T,
        ending: LineEnding,
        attrs_list: AttrsList,
    ) -> bool {
        let text = text.as_ref();
        if text != self.text || ending != self.ending || attrs_list != self.attrs_list {
            self.text.clear();
            self.text.push_str(text);
            self.ending = ending;
            self.attrs_list = attrs_list;
            self.reset();
            true
        } else {
            false
        }
    }

    /// Consume this line, returning only its text contents as a String.
    pub fn into_text(self) -> String {
        self.text
    }

    /// Get line ending
    pub const fn ending(&self) -> LineEnding {
        self.ending
    }

    /// Set line ending
    ///
    /// Will reset shape and layout if it differs from current line ending.
    /// Returns true if the line was reset
    pub fn set_ending(&mut self, ending: LineEnding) -> bool {
        if ending != self.ending {
            self.ending = ending;
            self.reset_shaping();
            true
        } else {
            false
        }
    }

    /// Get attributes list
    pub const fn attrs_list(&self) -> &AttrsList {
        &self.attrs_list
    }

    /// Set attributes list
    ///
    /// Will reset shape and layout if it differs from current attributes list.
    /// Returns true if the line was reset
    pub fn set_attrs_list(&mut self, attrs_list: AttrsList) -> bool {
        #[cfg(feature = "std")]
        if let Some((align, rows, metrics, table)) = EDITOR_PARAGRAPH.take() {
            self.set_align(Some(align));
            if self.attachment_rows != rows || self.editor_metrics != metrics || self.editor_table != table {
                self.editor_table = table;
                self.attachment_rows = rows;
                self.editor_metrics = metrics;
                self.reset_layout();
            }
        }
        if attrs_list != self.attrs_list {
            self.attrs_list = attrs_list;
            self.reset_shaping();
            true
        } else {
            false
        }
    }

    /// Get the Text alignment
    pub const fn align(&self) -> Option<Align> {
        self.align
    }

    /// Set the text alignment
    ///
    /// Will reset layout if it differs from current alignment.
    /// Setting to None will use `Align::Right` for RTL lines, and `Align::Left` for LTR lines.
    /// Returns true if the line was reset
    pub fn set_align(&mut self, align: Option<Align>) -> bool {
        if align != self.align {
            self.align = align;
            self.reset_layout();
            true
        } else {
            false
        }
    }

    /// Append line at end of this line
    ///
    /// The wrap setting of the appended line will be lost
    pub fn append(&mut self, other: &Self) {
        let len = self.text.len();
        self.text.push_str(other.text());

        // To preserve line endings, we use the one from the other line
        self.ending = other.ending();

        if other.attrs_list.defaults() != self.attrs_list.defaults() {
            // If default formatting does not match, make a new span for it
            self.attrs_list
                .add_span(len..len + other.text().len(), &other.attrs_list.defaults());
        }

        for (other_range, attrs) in other.attrs_list.spans_iter() {
            // Add previous attrs spans
            let range = other_range.start + len..other_range.end + len;
            self.attrs_list.add_span(range, &attrs.as_attrs());
        }

        self.reset();
    }

    /// Split off new line at index
    pub fn split_off(&mut self, index: usize) -> Self {
        let text = self.text.split_off(index);
        let attrs_list = self.attrs_list.split_off(index);
        self.reset();

        let mut new = Self::new(text, self.ending, attrs_list, self.shaping);
        // To preserve line endings, it moves to the new line
        self.ending = LineEnding::None;
        new.align = self.align;
        new
    }

    /// Reset shaping, layout, and metadata caches
    pub fn reset(&mut self) {
        self.metadata = None;
        self.reset_shaping();
    }

    /// Reset shaping and layout caches
    pub fn reset_shaping(&mut self) {
        self.shape_opt.set_unused();
        self.reset_layout();
    }

    /// NoteStackX image space. Never insert placeholder characters into text.
    pub fn attachment_rows(&self) -> usize {
        usize::from(self.attachment_rows)
    }

    /// Last measured number of visual rows, even after releasing offscreen glyphs.
    /// Returns zero when unmeasured or invalidated.
    pub fn measured_rows(&self) -> usize {
        self.layout_opt()
            .map_or(self.evicted_rows as usize, Vec::len)
    }

    /// Total measured editor height, retaining attachment rows at body size.
    pub fn measured_height(&self, body: f32) -> f32 {
        let rows = self.measured_rows();
        let attachments = self.attachment_rows().min(rows);
        let height = self.editor_metrics.map_or(body, |m| m.line_height);
        (rows - attachments) as f32 * height + attachments as f32 * body
    }

    pub(crate) fn release_layout(&mut self) {
        if matches!(self.layout_opt, Cached::Empty) && matches!(self.shape_opt, Cached::Empty) {
            return;
        }
        self.evicted_rows = self.measured_rows() as u32;
        self.layout_opt = Cached::Empty;
        self.shape_opt = Cached::Empty;
    }

    /// Reset only layout cache
    pub fn reset_layout(&mut self) {
        self.evicted_rows = 0;
        self.layout_opt.set_unused();
    }

    /// Shape line, will cache results
    #[allow(clippy::missing_panics_doc)]
    pub fn shape(&mut self, font_system: &mut FontSystem, tab_width: u16) -> &ShapeLine {
        if self.shape_opt.is_unused() {
            let mut line = self
                .shape_opt
                .take_unused()
                .unwrap_or_else(ShapeLine::empty);
            line.build(
                font_system,
                &self.text,
                &self.attrs_list,
                self.shaping,
                tab_width,
            );
            self.shape_opt.set_used(line);
            self.evicted_rows = 0;
            self.layout_opt.set_unused();
        }
        self.shape_opt.get().expect("shape not found")
    }

    /// Get line shaping cache
    pub const fn shape_opt(&self) -> Option<&ShapeLine> {
        self.shape_opt.get()
    }

    /// Layout line, will cache results
    #[allow(clippy::missing_panics_doc)]
    pub fn layout(
        &mut self,
        font_system: &mut FontSystem,
        font_size: f32,
        width_opt: Option<f32>,
        wrap: Wrap,
        match_mono_width: Option<f32>,
        tab_width: u16,
    ) -> &[LayoutLine] {
        if self.layout_opt.is_unused() {
            let align = self.align;
            let mut layout = self
                .layout_opt
                .take_unused()
                .unwrap_or_else(|| Vec::with_capacity(1));
            // Use the same metrics for shaping, wrapping and hit testing.
            let metrics = self.editor_metrics;
            let font_size = metrics.map_or(font_size, |m| m.font_size);
            let shape = self.shape(font_system, tab_width);
            shape.layout_to_buffer(
                &mut font_system.shape_buffer,
                font_size,
                width_opt,
                wrap,
                align,
                &mut layout,
                match_mono_width,
            );
            if let (true, [row]) = (self.editor_table, layout.as_mut_slice()) {
                align_table_row(row, &self.text, font_size, width_opt);
            }
            if let Some(metrics) = metrics {
                for row in &mut layout {
                    row.line_height_opt = Some(metrics.line_height);
                }
            }
            // Reserve normal-height attachment rows after the text.
            for _ in 0..self.attachment_rows {
                layout.push(LayoutLine {
                    w: 0.0,
                    max_ascent: 0.0,
                    max_descent: 0.0,
                    line_height_opt: None,
                    glyphs: Vec::new(),
                });
            }
            self.layout_opt.set_used(layout);
        }
        self.layout_opt.get().expect("layout not found")
    }

    /// Get line layout cache
    pub const fn layout_opt(&self) -> Option<&Vec<LayoutLine>> {
        self.layout_opt.get()
    }

    /// Get line metadata. This will be None if [`BufferLine::set_metadata`] has not been called
    /// after the last reset of shaping and layout caches
    pub const fn metadata(&self) -> Option<usize> {
        self.metadata
    }

    /// Set line metadata. This is stored until the next line reset
    pub fn set_metadata(&mut self, metadata: usize) {
        self.metadata = Some(metadata);
    }

    /// Makes an empty buffer line.
    ///
    /// The buffer line is in an invalid state after this is called. See [`Self::reset_new`].
    pub(crate) fn empty() -> Self {
        Self {
            text: String::default(),
            ending: LineEnding::None,
            attrs_list: AttrsList::new(&Attrs::new()),
            align: None,
            shape_opt: Cached::Empty,
            layout_opt: Cached::Empty,
            evicted_rows: 0,
            attachment_rows: 0,
            editor_metrics: None,
            editor_table: false,
            shaping: Shaping::Advanced,
            metadata: None,
        }
    }

    /// Reclaim attributes list memory that isn't needed any longer.
    ///
    /// The buffer line is in an invalid state after this is called. See [`Self::reset_new`].
    pub(crate) fn reclaim_attrs(&mut self) -> AttrsList {
        mem::replace(&mut self.attrs_list, AttrsList::new(&Attrs::new()))
    }

    /// Reclaim text memory that isn't needed any longer.
    ///
    /// The buffer line is in an invalid state after this is called. See [`Self::reset_new`].
    pub(crate) fn reclaim_text(&mut self) -> String {
        let mut text = mem::take(&mut self.text);
        text.clear();
        text
    }
}

// Use the same advances for painting, selection, and pointer hit testing.
// Wrapped, bidirectional and oversized rows retain the ordinary text layout.
fn align_table_row(row: &mut LayoutLine, text: &str, size: f32, width: Option<f32>) {
    let mut dividers = Vec::new();
    for (i, glyph) in row.glyphs.iter().enumerate() {
        if glyph.level.is_rtl() {
            return;
        }
        if text.get(glyph.start..glyph.end) == Some("│") {
            dividers.push(i);
        }
    }
    if dividers.first() == Some(&0) {
        dividers.remove(0);
    }
    let columns = dividers.len() + usize::from(!text.trim_end().ends_with('│'));
    if columns == 0 || columns > 32 || dividers.is_empty() {
        return;
    }
    let step = ((width.unwrap_or(f32::MAX) - size) / columns as f32).min(16.0 * size);
    let mut shift = 0.0;
    for (column, &index) in dividers.iter().enumerate() {
        let target = (column + 1) as f32 * step;
        let next = target - row.glyphs[index].x;
        if next < shift {
            return;
        }
        shift = next;
    }
    if width.is_some_and(|w| row.w + shift > w) {
        return;
    }
    let mut start = 0;
    shift = 0.0;
    for (column, index) in dividers.into_iter().enumerate() {
        for glyph in &mut row.glyphs[start..index] {
            glyph.x += shift;
        }
        let next = (column + 1) as f32 * step - row.glyphs[index].x;
        row.glyphs[index - 1].w += next - shift;
        start = index;
        shift = next;
    }
    for glyph in &mut row.glyphs[start..] {
        glyph.x += shift;
    }
    row.w += shift;
}

// NoteStackX: Iced calls highlight_line and set_attrs_list synchronously,
// including empty paragraphs. Scope data to this draw and consume it once.
#[cfg(feature = "std")]
std::thread_local! {
    static EDITOR_PARAGRAPH: core::cell::Cell<Option<(Align, u16, Option<crate::Metrics>, bool)>> = const { core::cell::Cell::new(None) };
}

#[cfg(feature = "std")]
pub fn editor_paragraph(align: Align, attachment_rows: u16, metrics: Option<crate::Metrics>, table: bool) {
    EDITOR_PARAGRAPH.set(Some((align, attachment_rows, metrics, table)));
}

#[cfg(feature = "std")]
pub fn with_editor_paragraphs(paint: impl FnOnce()) {
    struct Reset(Option<(Align, u16, Option<crate::Metrics>, bool)>);
    impl Drop for Reset {
        fn drop(&mut self) {
            EDITOR_PARAGRAPH.set(self.0);
        }
    }
    let _reset = Reset(EDITOR_PARAGRAPH.take());
    paint();
}
