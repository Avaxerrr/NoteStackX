use super::*;
use ::image::{ColorType, ImageEncoder, codecs::png::PngEncoder};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use nsx_application::rich::{Alignment, Rich, Span, Style};

#[test]
fn rich_color_paragraph_alignment_and_image_order_reach_both_resolutions() {
    let mut png = Vec::new();
    PngEncoder::new(&mut png)
        .write_image(
            &[0, 200, 0, 255].repeat(16 * 10),
            16,
            10,
            ColorType::Rgba8.into(),
        )
        .unwrap();
    let rich = Rich {
        images: vec![STANDARD.encode(png).into()],
        positions: [(0, 0)].into(),
        paragraphs: [(1, Alignment::Right)].into(),
        spans: vec![Span {
            start: 0,
            end: 4,
            style: Style {
                color: Some(0xcc0033),
                bold: true,
                italic: true,
                ..Style::default()
            },
        }],
        ..Rich::default()
    };
    let source = "Test\nTest";
    let doc = Styled::new(source, 4).unwrap().rich(source, &rich).unwrap();
    let page = &doc.pages[0];
    assert_eq!(page.lines.len(), 2);
    assert!(page.lines[0].1[0].x < 2.);
    assert!(page.lines[1].1[0].x > 400.);
    let image = &page.pictures[0];
    assert!(image.y > page.lines[0].0 && image.y + image.height < page.lines[1].0);
    for scale in [1, PRINT_SCALE] {
        let bitmap = page.render(scale);
        assert_eq!(bitmap.len(), (WIDTH * HEIGHT * scale * scale * 4) as usize);
        assert!(
            bitmap
                .as_chunks::<4>()
                .0
                .iter()
                .any(|p| p[0] > 180 && p[1] < 125 && p[2] < 180)
        );
        let i = (((image.y as u32 + 2) * scale * WIDTH * scale + (image.x as u32 + 3) * scale) * 4)
            as usize;
        assert_eq!(&bitmap[i..i + 4], &[0, 200, 0, 255]);
    }
}

#[test]
fn markdown_prints_headings_and_loaded_pictures_and_flags_missing_ones() {
    let source = "# Big\n\nA **bold** and ~~struck~~ paragraph.\n\n![A](cat.png)\n\n![B](https://example.invalid/missing.jpg)";
    let cache = vec![(
        "cat.png".into(),
        image::Handle::from_rgba(10, 10, [10u8, 30, 40, 255].repeat(100)),
    )];
    let doc = Styled::new(source, 4)
        .unwrap()
        .markdown(source, &cache)
        .unwrap();
    assert!(doc.missing);
    let page = &doc.pages[0];
    assert_eq!(page.pictures.len(), 1);
    assert!(page.lines[0].1[0].font_size > page.lines[1].1[0].font_size);
    assert!(page.lines[1].1.iter().any(|g| g.metadata == 1));
    assert!(page.lines[1].1.iter().any(|g| g.font_weight.0 >= 700));
    assert!(page.pictures[0].y > page.lines[1].0);
    assert!(page.pictures[0].y < page.lines[2].0);
}

#[test]
fn styled_pages_wrap_and_bound_expensive_inputs() {
    let source = "* hello world 🐦\n".repeat(100);
    let doc = Styled::new(&source, 4)
        .unwrap()
        .markdown(&source, &[])
        .unwrap();
    assert!(doc.pages.len() >= 3);
    assert_eq!(doc.pages.iter().map(|p| p.lines.len()).sum::<usize>(), 100);
    assert!(
        doc.pages
            .iter()
            .all(|p| p.lines.last().unwrap().0 < HEIGHT as f32)
    );
    let huge = "a".repeat(129 * 1024);
    assert!(
        Styled::new(&huge, 4)
            .unwrap()
            .rich(&huge, &Rich::default())
            .is_err()
    );
}
