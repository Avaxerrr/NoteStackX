//! One fixed portrait layout, shared between preview and the native print job.
//! Retain shaped glyphs, never bitmaps for the entire document.
use super::raster;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use iced::{
    advanced::graphics::text::{cosmic_text as ct, font_system},
    widget::image,
};
use nsx_application::rich::{Alignment, Face, Rich, Style};

pub(super) const WIDTH: u32 = 684;
pub(super) const HEIGHT: u32 = 968;
pub(super) const MARGIN: f32 = 38.;
const BODY: f32 = WIDTH as f32 - 2. * MARGIN;
const BOTTOM: f32 = HEIGHT as f32 - MARGIN;
const MAX_GLYPHS: usize = 350_000;
const MAX_PAGES: usize = 2000;
const TOO_BIG: &str = "This document is too large for formatted printing. Print a smaller section or choose Print as plain text from the command palette.";
pub(super) const SIZE: f32 = 15.;

#[derive(Default)]
pub(super) struct Page {
    pub lines: Vec<(f32, Vec<ct::LayoutGlyph>)>,
    pub pictures: Vec<Picture>,
}
pub(super) struct Picture {
    pub image: image::Handle,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

pub(super) struct Styled {
    pub pages: Vec<Page>,
    pub missing: bool,
    cursor: f32,
    glyphs: usize,
    tab: u16,
}

pub(super) fn attrs(s: Style) -> ct::Attrs<'static> {
    let font = match s.face {
        Face::Sans if cfg!(windows) => ct::Family::Name("Segoe UI"),
        Face::Mono if cfg!(windows) => ct::Family::Name("Consolas"),
        Face::Sans => ct::Family::SansSerif,
        Face::Mono => ct::Family::Monospace,
        Face::Serif => ct::Family::Serif,
    };
    let rgb = s.color.unwrap_or(0x141414);
    ct::Attrs::new()
        .family(font)
        .color(ct::Color::rgb(
            (rgb >> 16) as u8,
            (rgb >> 8) as u8,
            rgb as u8,
        ))
        .style(if s.italic {
            ct::Style::Italic
        } else {
            ct::Style::Normal
        })
        .weight(if s.bold {
            ct::Weight::BOLD
        } else {
            ct::Weight::NORMAL
        })
}

impl Styled {
    pub fn new(source: &str, tab: usize) -> Result<Self, String> {
        if source.len() > 4 * 1024 * 1024 {
            return Err(TOO_BIG.into());
        }
        Ok(Self {
            pages: vec![Page::default()],
            missing: false,
            cursor: MARGIN,
            glyphs: 0,
            tab: tab.clamp(1, 8) as u16,
        })
    }
    fn reserve(&mut self, h: f32) -> Result<f32, String> {
        if self.cursor + h > BOTTOM {
            if self.pages.len() >= MAX_PAGES {
                return Err(TOO_BIG.into());
            }
            self.pages.push(Page::default());
            self.cursor = MARGIN;
        }
        let top = self.cursor;
        self.cursor += h;
        Ok(top)
    }
    pub fn space(&mut self, h: f32) {
        if self.cursor > MARGIN {
            self.cursor += h;
        }
    }
    pub fn paragraph<'a>(
        &mut self,
        spans: impl Iterator<Item = (&'a str, ct::Attrs<'static>)>,
        align: Alignment,
        size: f32,
    ) -> Result<(), String> {
        let align = match align {
            Alignment::Left => ct::Align::Left,
            Alignment::Right => ct::Align::Right,
            Alignment::Center => ct::Align::Center,
        };
        let mut bytes = 0;
        let mut parts = Vec::new();
        for (s, attributes) in spans {
            bytes += s.len();
            if bytes > 128 * 1024 {
                return Err("A paragraph is too long for formatted printing.".into());
            }
            if !s.is_empty() {
                parts.push((s, attributes));
            }
        }
        let leading = (size * 1.35).ceil();
        if parts.is_empty() {
            self.reserve(leading)?;
            return Ok(());
        }
        let mut fonts = font_system().write().expect("font system");
        let fonts = fonts.raw();
        let mut buffer = ct::Buffer::new(fonts, ct::Metrics::new(size, leading));
        buffer.set_size(fonts, Some(BODY), None);
        buffer.set_wrap(fonts, ct::Wrap::WordOrGlyph);
        buffer.set_tab_width(fonts, self.tab);
        buffer.set_rich_text(
            fonts,
            parts,
            &ct::Attrs::new(),
            ct::Shaping::Advanced,
            Some(align),
        );
        for run in buffer.layout_runs() {
            self.glyphs += run.glyphs.len();
            if self.glyphs > MAX_GLYPHS {
                return Err(TOO_BIG.into());
            }
            let baseline = self.reserve(run.line_height)? + (run.line_y - run.line_top);
            self.pages
                .last_mut()
                .unwrap()
                .lines
                .push((baseline, run.glyphs.to_vec()));
        }
        Ok(())
    }
    pub fn picture(&mut self, image: image::Handle, align: Alignment) -> Result<(), String> {
        let image::Handle::Rgba { width, height, .. } = image else {
            return Err("Picture unavailable.".into());
        };
        if width == 0 || height == 0 {
            return Err("Invalid picture size.".into());
        }
        let scale = (BODY / width as f32).min(450. / height as f32).min(1.);
        let (width, height) = (width as f32 * scale, height as f32 * scale);
        let x = MARGIN
            + match align {
                Alignment::Left => 0.,
                Alignment::Right => BODY - width,
                Alignment::Center => (BODY - width) / 2.,
            };
        let y = self.reserve(height + 12.)? + 6.;
        self.pages.last_mut().unwrap().pictures.push(Picture {
            image,
            x,
            y,
            width,
            height,
        });
        Ok(())
    }
    pub fn rich(mut self, source: &str, rich: &Rich) -> Result<Self, String> {
        rich.validate(source)?;
        let mut base = 0;
        for (number, line) in source.split('\n').enumerate() {
            let end = base + line.len();
            let first = rich.spans.partition_point(|s| s.end <= base);
            let mut start = base;
            let mut parts = Vec::new();
            for span in rich.spans[first..].iter().take_while(|s| s.start < end) {
                if start < span.start {
                    parts.push((&source[start..span.start], attrs(Style::default())));
                }
                let stop = span.end.min(end);
                parts.push((&source[start.max(span.start)..stop], attrs(span.style)));
                start = stop;
            }
            if start < end {
                parts.push((&source[start..end], attrs(Style::default())));
            }
            let align = rich.alignment_at(number);
            self.paragraph(parts.into_iter(), align, SIZE)?;
            for (&index, _) in rich.positions.iter().filter(|&(_, n)| *n == number) {
                self.embed(&rich.images[index], align)?;
            }
            base = end + 1;
        }
        for (i, data) in rich.images.iter().enumerate() {
            if !rich.positions.contains_key(&i) {
                self.embed(data, Alignment::Center)?;
            }
        }
        Ok(self)
    }
    fn embed(&mut self, data: &str, align: Alignment) -> Result<(), String> {
        let bytes = STANDARD
            .decode(data)
            .map_err(|_| "Invalid embedded picture.")?;
        self.picture(crate::rich::pictures::thumbnail(&bytes)?, align)
    }
    pub fn preview(&self, index: usize) -> image::Handle {
        image::Handle::from_rgba(WIDTH, HEIGHT, raster::render(&self.pages[index], 1))
    }
}

impl Page {
    pub fn render(&self, scale: u32) -> Vec<u8> {
        raster::render(self, scale)
    }
}
