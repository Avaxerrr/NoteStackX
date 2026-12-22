//! Inline pictures share the editor viewport and its wrapped paragraph layout.
//! A thumbnail is drawn only into the reserved rows of a visible paragraph.
use super::*;
use iced::advanced::{
    graphics::text::Editor,
    image::{Handle, Image, Renderer as _},
};
use nsx_application::rich::{Alignment, Rich};

// Use the exact clipped rectangles that reached the compositor. An empty
// note has no shaped editor handle and uses a different thumbnail layout.
#[derive(Default)]
pub(super) struct Hits {
    revision: u64,
    area: Rectangle,
    visible: Vec<(usize, Rectangle)>,
}
impl Hits {
    pub(super) fn begin(&mut self, revision: u64, area: Rectangle) {
        self.revision = revision;
        self.area = area;
        self.visible.clear();
    }
    pub(super) fn at(&self, tab: &Tab, area: Rectangle, point: Point) -> Option<usize> {
        if self.area != area || self.revision != tab.history.revision {
            return None;
        }
        self.visible.iter().find_map(|(index, bounds)| {
            (bounds.contains(point) && tab.pictures.get(*index).is_some()).then_some(*index)
        })
    }
}

impl Source<'_> {
    pub(super) fn inline_pictures(
        &self,
        renderer: &mut Renderer,
        area: Rectangle,
        clip: Rectangle,
        editor: Option<&Editor>,
        rich: &Rich,
        hits: &mut Hits,
    ) {
        let buffer = editor.map(Editor::buffer);
        let height = buffer.map_or(self.prefs.font_size as f32 * 1.5, |b| {
            b.metrics().line_height
        });
        let mut block = height * f32::from(PICTURE_ROWS);
        // Without source text Iced draws no editor or scrollbar. Fit all
        // thumbnails below the blank first row and keep the gallery usable.
        if buffer.is_none() {
            block = block.min((area.height - height).max(0.) / rich.positions.len().max(1) as f32);
            if block <= 0. {
                return;
            }
        }
        let scroll = buffer.map(|b| b.scroll()).unwrap_or_default();
        let mut top = area.y - scroll.vertical;
        for line in scroll.line..self.tab.buffer.line_count() {
            if top >= area.y + area.height {
                break;
            }
            if let Some(buffer) = buffer {
                let Some(paragraph) = buffer.lines.get(line) else {
                    break;
                };
                if paragraph.layout_opt().is_none() {
                    break;
                }
                top += paragraph.measured_height(height);
                if paragraph.attachment_rows() == 0 {
                    continue;
                }
                top -= paragraph.attachment_rows() as f32 * height;
            } else if line == 0 {
                // An empty editor only emits a placeholder in Iced.
                top += height;
            } else {
                break;
            }
            for (&index, _) in rich.positions.iter().filter(|&(_, at)| *at == line) {
                let y = top;
                top += block;
                let Some((_, handle @ Handle::Rgba { width, height, .. })) =
                    self.tab.pictures.get(index)
                else {
                    continue;
                };
                let (w, h) = (*width as f32, *height as f32);
                if w == 0. || h == 0. {
                    continue;
                }
                let scale = (area.width / w)
                    .min((block - 12f32.min(block * 0.2)) / h)
                    .min(1.);
                let size = Size::new(w * scale, h * scale);
                let left = match rich.alignment_at(line) {
                    Alignment::Left => 0.,
                    Alignment::Center => (area.width - size.width) / 2.,
                    Alignment::Right => area.width - size.width,
                };
                let bounds = Rectangle::new(
                    Point::new(area.x + left, y + (block - size.height) / 2.),
                    size,
                );
                if let Some(visible) = bounds.intersection(&clip) {
                    renderer.draw_image(Image::new(handle.clone()), bounds, visible);
                    if index < rich.images.len() || self.visual.is_some() {
                        hits.visible.push((index, visible));
                        if self.tab.media.selected == Some(index) {
                            renderer.fill_quad(
                                renderer::Quad {
                                    bounds: bounds.expand(3.),
                                    border: iced::Border::default()
                                        .width(2)
                                        .rounded(4)
                                        .color(self.colors.accent),
                                    ..Default::default()
                                },
                                Color::TRANSPARENT,
                            );
                        }
                    }
                }
            }
        }
    }
}
