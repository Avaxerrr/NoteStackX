//! Bound both the input size and decoded working set. Animated formats
//! use their first frame, with no timer or retained animation frames.
use super::{MAX_IMAGE_BYTES, image};
use ::image::{ImageFormat, ImageReader, Limits};
use std::io::Cursor;

const FAILED: &str = "Picture is damaged, too large or unsupported.";

pub(crate) fn thumbnail(bytes: &[u8]) -> Result<image::Handle, String> {
    if bytes.len() > MAX_IMAGE_BYTES || bytes.is_empty() {
        return Err(FAILED.into());
    }
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| FAILED)?;
    match reader.format() {
        None => return vector(bytes),
        Some(ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::Gif | ImageFormat::WebP) => {}
        _ => return Err(FAILED.into()),
    }
    let mut limits = Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(64 * 1024 * 1024);
    reader.limits(limits);
    let img = reader.decode().map_err(|_| FAILED)?;
    let img = if img.width() > 800 || img.height() > 600 {
        img.thumbnail(800, 600)
    } else {
        img
    };
    let rgba = img.into_rgba8();
    Ok(image::Handle::from_rgba(
        rgba.width(),
        rgba.height(),
        rgba.into_raw(),
    ))
}

fn vector(bytes: &[u8]) -> Result<image::Handle, String> {
    use resvg::{
        tiny_skia::{Pixmap, Transform},
        usvg,
    };
    if bytes.len() > 512 * 1024 {
        return Err(FAILED.into());
    }
    let xml = std::str::from_utf8(bytes).map_err(|_| FAILED)?;
    // Bound complexity before calling the renderer. No external resources,
    // scripts, compressed SVG, recursive uses, filter surfaces or DTDs.
    let doc = roxmltree::Document::parse_with_options(
        xml,
        roxmltree::ParsingOptions {
            nodes_limit: 8192,
            allow_dtd: false,
        },
    )
    .map_err(|_| FAILED)?;
    if doc.root_element().tag_name().name() != "svg"
        || doc.descendants().filter(|n| n.is_element()).any(|n| {
            n.ancestors().take(65).count() > 64
                || matches!(
                    n.tag_name().name(),
                    "script"
                        | "image"
                        | "foreignObject"
                        | "use"
                        | "filter"
                        | "pattern"
                        | "marker"
                        | "mask"
                        | "style"
                )
                || n.attributes()
                    .any(|a| a.name() == "href" || a.name().starts_with("on"))
        })
    {
        return Err(FAILED.into());
    }
    let opts = usvg::Options {
        image_href_resolver: usvg::ImageHrefResolver {
            resolve_data: Box::new(|_, _, _| None),
            resolve_string: Box::new(|_, _| None),
        },
        ..Default::default()
    };
    let tree = usvg::Tree::from_str(xml, &opts).map_err(|_| FAILED)?;
    let size = tree.size();
    if size.width() > 8192. || size.height() > 8192. {
        return Err(FAILED.into());
    }
    let scale = (800. / size.width()).min(600. / size.height()).min(1.);
    let (w, h) = (
        (size.width() * scale).ceil() as u32,
        (size.height() * scale).ceil() as u32,
    );
    let mut pix = Pixmap::new(w, h).ok_or(FAILED)?;
    resvg::render(
        &tree,
        Transform::from_scale(scale, scale),
        &mut pix.as_mut(),
    );
    let mut rgba = pix.take();
    // Tiny-skia stores premultiplied channels. Iced expects straight alpha.
    for px in rgba.as_chunks_mut::<4>().0 {
        let a = px[3] as u16;
        if a != 0 && a != 255 {
            for c in &mut px[..3] {
                *c = ((*c as u16 * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
    Ok(image::Handle::from_rgba(w, h, rgba))
}
