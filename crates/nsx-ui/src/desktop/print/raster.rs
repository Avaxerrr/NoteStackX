//! Flatten a page onto opaque white. The print adapter requests only the
//! selected pages. This module never opens an image path or URL.
use super::layout::{HEIGHT, MARGIN, Page, WIDTH};
use ::image as image_rs;
use iced::{
    advanced::graphics::text::{
        cosmic_text::{Color, SwashCache},
        font_system,
    },
    widget::image,
};
use image_rs::{
    ImageBuffer, Rgba,
    imageops::{FilterType, resize},
};

pub(super) fn render(page: &Page, scale: u32) -> Vec<u8> {
    let (width, height) = (WIDTH * scale, HEIGHT * scale);
    let mut output = vec![255u8; (width * height * 4) as usize];
    let mut paint = |x: i32, y: i32, [r, g, b, a]: [u8; 4]| {
        if x < 0 || y < 0 || x >= width as i32 || y >= height as i32 || a == 0 {
            return;
        }
        let i = ((y as u32 * width + x as u32) * 4) as usize;
        for (dst, src) in output[i..i + 3].iter_mut().zip([r, g, b]) {
            *dst = ((u32::from(src) * a as u32 + u32::from(*dst) * (255 - a as u32) + 127) / 255)
                as u8;
        }
    };
    let scale = scale as f32;
    let mut cache = SwashCache::new();
    for (baseline, glyphs) in &page.lines {
        // Keep the shared font system available between lines while spooling.
        let mut fonts = font_system().write().expect("font system");
        for glyph in glyphs {
            let physical = glyph.physical((MARGIN * scale, baseline * scale), scale);
            let color = glyph.color_opt.unwrap_or(Color::rgb(0, 0, 0));
            cache.with_pixels(fonts.raw(), physical.cache_key, color, |x, y, c| {
                paint(physical.x + x, physical.y + y, c.as_rgba());
            });
            if glyph.metadata & 1 != 0 {
                let top = ((baseline - glyph.font_size * 0.3) * scale) as i32;
                let start = (MARGIN + glyph.x) * scale;
                for y in top..top + scale as i32 {
                    for x in start.floor() as i32..(start + glyph.w * scale).ceil() as i32 {
                        paint(x, y, color.as_rgba());
                    }
                }
            }
        }
    }
    for picture in &page.pictures {
        let image::Handle::Rgba {
            width,
            height,
            pixels,
            ..
        } = &picture.image
        else {
            continue;
        };
        if let Some(source) = ImageBuffer::<Rgba<u8>, _>::from_raw(*width, *height, &pixels[..]) {
            let scaled = resize(
                &source,
                (picture.width * scale).round().max(1.) as u32,
                (picture.height * scale).round().max(1.) as u32,
                FilterType::Triangle,
            );
            for (x, y, p) in scaled.enumerate_pixels() {
                paint(
                    (picture.x * scale).round() as i32 + x as i32,
                    (picture.y * scale).round() as i32 + y as i32,
                    p.0,
                );
            }
        }
    }
    output
}
