//! Draw against visible shaped runs. Spell ranges use UTF-8 byte offsets;
//! glyph positions already include wrapping, ligatures and font fallback.
use super::*;
use iced::{
    Pixels,
    advanced::{
        graphics::text::Editor,
        text::{self, Renderer as _},
    },
    alignment,
};

impl Source<'_> {
    pub(super) fn background(&self, r: &mut Renderer, area: Rectangle, e: &Editor) {
        if let Some(v) = self.visual.filter(|v| !v.decorations.is_empty()) {
            use crate::visual::Block;
            for run in e.buffer().layout_runs() {
                let Some(kind) = v.decorations.get(&run.line_i) else {
                    continue;
                };
                let mut rect = Rectangle {
                    x: area.x,
                    y: area.y + run.line_top,
                    width: area.width,
                    height: run.line_height,
                };
                let color = match kind {
                    Block::Rule => {
                        rect.y += rect.height * 0.5;
                        rect.height = 1.;
                        self.colors.dim
                    }
                    Block::Header => self.colors.ink.scale_alpha(0.08),
                    Block::Row => self.colors.ink.scale_alpha(0.025),
                    Block::Code(_) => {
                        let theme = if self.prefs.dark {
                            Theme::Dark
                        } else {
                            Theme::Light
                        };
                        match iced::widget::container::dark(&theme).background {
                            Some(iced::Background::Color(color)) => color,
                            _ => self.colors.paper,
                        }
                    }
                };
                if let Some(visible) = rect.intersection(&area) {
                    quad(r, visible, color, 0.)
                }
            }
        }
        if let Some(v) = self.visual {
            let style = crate::markdown_style::style(self.prefs.dark);
            let highlight = style.inline_code_highlight;
            for run in e.buffer().layout_runs() {
                let Some((base, ranges)) = v.inline_code(run.line_i) else {
                    continue;
                };
                // Use the actual glyph advances so wrapping and proportional
                // text before the span do not affect its background.
                let mut glyphs = run.glyphs.iter().peekable();
                while let Some(g) = glyphs.next() {
                    let index = ranges.partition_point(|range| range.end <= base + g.start);
                    let Some(range) = ranges.get(index).filter(|range| range.start < base + g.end)
                    else {
                        continue;
                    };
                    let mut right = g.x + g.w;
                    while let Some(next) =
                        glyphs.next_if(|next| range.contains(&(base + next.start)))
                    {
                        right = next.x + next.w;
                    }
                    let bounds = Rectangle {
                        x: area.x + g.x,
                        y: area.y + run.line_top,
                        width: right - g.x,
                        height: run.line_height,
                    }
                    .expand(style.inline_code_padding);
                    if let Some(bounds) = bounds.intersection(&area) {
                        r.fill_quad(
                            renderer::Quad {
                                bounds,
                                border: highlight.border,
                                ..Default::default()
                            },
                            highlight.background,
                        );
                    }
                }
            }
        }
        if self.gutter == 0. {
            return;
        }
        let p = self.colors;
        let cursor = self.tab.display().cursor().position;
        let buffer = e.buffer();
        let mut numbered = None;
        // The software renderer computes damage from the anchor towards
        // the right, including for right-aligned text. Use a left anchor
        // and pad monospace digits so scrolling repaints each old label.
        let digits = self.tab.buffer.line_count().max(99).ilog10() as usize + 1;
        let size = buffer.metrics().font_size * 0.8;
        let label_width = size * 0.63 * digits as f32;
        r.with_layer(
            Rectangle {
                x: area.x - self.gutter - f32::from(padding(false)[1]),
                ..area
            }
            .expand(iced::Padding::default().right(self.gutter + f32::from(padding(false)[1]))),
            |r| {
                for run in buffer.layout_runs() {
                    let active = run.line_i == cursor.line;
                    let y = area.y + run.line_top;
                    if active {
                        quad(
                            r,
                            Rectangle {
                                y,
                                height: run.line_height,
                                ..area
                            },
                            p.tint.scale_alpha(0.40),
                            0.,
                        );
                    }
                    if numbered == Some(run.line_i) {
                        continue;
                    }
                    numbered = Some(run.line_i);
                    let line = self.tab.original_line(run.line_i);
                    let folded = self.tab.folded(line);
                    let hint = if folded {
                        "+"
                    } else if run.text.trim_end().ends_with(['{', '[', '(', ':']) {
                        "-"
                    } else {
                        " "
                    };
                    let bounds = Rectangle {
                        x: area.x - label_width - 22.,
                        y,
                        width: label_width + 19.,
                        height: run.line_height,
                    };
                    r.fill_text(
                        text::Text {
                            content: format!("{hint} {:>digits$}", line + 1),
                            bounds: bounds.size(),
                            size: Pixels(size),
                            line_height: text::LineHeight::Absolute(Pixels(run.line_height)),
                            font: crate::design::mono(),
                            align_x: text::Alignment::Left,
                            align_y: alignment::Vertical::Top,
                            shaping: text::Shaping::Basic,
                            wrapping: text::Wrapping::None,
                        },
                        Point::new(bounds.x, y),
                        if active || folded { p.accent } else { p.dim },
                        bounds,
                    );
                }
            },
        );
    }
    pub(super) fn carets(&self, r: &mut Renderer, area: Rectangle, e: &Editor, x: f32) {
        if self.tab.extra.is_empty() {
            return;
        }
        for run in e.buffer().layout_runs() {
            for caret in self.tab.extra.iter().filter(|p| p.line == run.line_i) {
                let column = caret.column;
                let left = if let Some(g) = run
                    .glyphs
                    .iter()
                    .find(|g| g.start <= column && column < g.end)
                {
                    if g.level.is_rtl() { g.x + g.w } else { g.x }
                } else if column == run.text.len()
                    && (run.glyphs.is_empty() || run.glyphs.iter().any(|g| g.end == column))
                {
                    if run.rtl { 0. } else { run.line_w }
                } else {
                    continue;
                };
                quad(
                    r,
                    Rectangle {
                        x: area.x + left - x,
                        y: area.y + run.line_top,
                        width: 2.,
                        height: run.line_height,
                    },
                    self.colors.accent,
                    0.,
                );
            }
        }
    }
    pub(super) fn squiggles(&self, r: &mut Renderer, area: Rectangle, e: &Editor, x: f32) {
        if !self.tab.strikes.is_empty() {
            for run in e.buffer().layout_runs() {
                let Some(&base) = self.tab.spelling_lines.get(run.line_i) else {
                    continue;
                };
                let y = (area.y + run.line_y
                    - run
                        .glyphs
                        .first()
                        .map_or(e.buffer().metrics().font_size, |g| g.font_size)
                        * 0.30)
                    .round();
                for glyph in run.glyphs {
                    let marks = &self.tab.strikes;
                    let index = marks.partition_point(|m| m.end <= base + glyph.start);
                    if marks.get(index).is_some_and(|m| m.start < base + glyph.end) {
                        quad(
                            r,
                            Rectangle {
                                x: area.x + glyph.x - x,
                                y,
                                width: glyph.w,
                                height: 1.4,
                            },
                            self.colors.ink,
                            0.,
                        );
                    }
                }
            }
        }
        let errors = &self.tab.spelling;
        if errors.is_empty() || !matches!(self.tab.language.as_str(), "txt" | "md") {
            return;
        }
        let red = if self.colors.paper.r < 0.5 {
            crate::design::rgb(0xff7a88)
        } else {
            crate::design::rgb(0xd52241)
        };
        let typing = self
            .tab
            .typing
            .filter(|pos| *pos == self.tab.buffer.cursor().position);
        for run in e.buffer().layout_runs() {
            let Some(&base) = self.tab.spelling_lines.get(run.line_i) else {
                continue;
            };
            let y = (area.y + run.line_y + 3.)
                .round()
                .min(area.y + run.line_top + run.line_height - 3.);
            let mut span: Option<(f32, f32)> = None;
            for glyph in run.glyphs {
                let left = area.x + glyph.x - x;
                let right = (left + glyph.w).min(area.x + area.width);
                if right <= area.x || left >= area.x + area.width {
                    continue;
                }
                let start = base + glyph.start;
                let Some(error) = errors.get(errors.partition_point(|w| w.range.end <= start))
                else {
                    continue;
                };
                if error.range.start >= base + glyph.end {
                    continue;
                }
                if typing.is_some_and(|pos| {
                    pos.line == run.line_i
                        && (error.range.start..=error.range.end).contains(&(base + pos.column))
                }) {
                    continue;
                }
                let left = left.max(area.x).round();
                let right = right.round();
                if let Some((start, end)) = span {
                    if left <= end && right >= start {
                        span = Some((start.min(left), end.max(right)));
                        continue;
                    }
                    wave(r, red, start, end, y);
                }
                span = Some((left, right));
            }
            if let Some((start, end)) = span {
                wave(r, red, start, end, y);
            }
        }
    }
}

// Draw one cached strip per visible word instead of one quad per pixel.
// Limit the set of raster sizes even on very wide displays and long words.
fn wave(r: &mut Renderer, color: Color, mut x: f32, end: f32, y: f32) {
    use iced::advanced::svg::{Handle, Renderer as _, Svg};
    use std::sync::OnceLock;
    const TILE: usize = 128;
    static TILES: [OnceLock<Handle>; TILE] = [const { OnceLock::new() }; TILE];
    while x < end {
        let width = ((end - x) as usize).clamp(1, TILE);
        let handle = TILES[width - 1].get_or_init(|| {
            let segments = "l2 2 2 -2".repeat(width.div_ceil(4));
            let svg = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="4">
                <path fill="none" stroke="black" stroke-width="1.3"
                stroke-linejoin="round" d="M0 1{segments}"/></svg>"#
            );
            Handle::from_memory(svg.into_bytes())
        });
        let bounds = Rectangle {
            x,
            y,
            width: width as f32,
            height: 4.,
        };
        r.draw_svg(Svg::new(handle.clone()).color(color), bounds, bounds);
        x += width as f32;
    }
}
