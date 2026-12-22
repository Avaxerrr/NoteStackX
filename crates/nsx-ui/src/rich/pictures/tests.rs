use super::*;
use std::path::Path;

#[test]
fn local_path_rules_apply_after_decoding() {
    let doc = Some(Path::new("notes/chapters/test.md"));
    for name in [
        "x.png",
        "./images/a%20b.jpeg",
        "assets/vector.svg",
        "a/b/真.webp",
        "X.GIF",
    ] {
        assert!(matches!(Source::parse(name, doc), Some(Source::Local(_))));
    }
    for name in ["../x.png", "%2e%2e/x.png", "a/../../x.png"] {
        assert!(matches!(Source::parse(name, doc), Some(Source::Parent(_))));
    }
    for name in [
        "%2Fx.png",
        r"\\other\share\x.png",
        r"c:\x.jpg",
        "file:///test.png",
        "a%3A%3Ax.png",
        "nul.png",
        "com1.jpg",
        "lpt9.png",
        "path.%20/test.png",
        "./a.txt",
        "..%5cpath/x.png",
        "../a%00.png",
        "./image//x.png",
        "//host/photo.jpg",
        "http://example.org/logo.png",
        "https://private@example.org/x.png",
    ] {
        assert!(Source::parse(name, doc).is_none(), "{name}");
    }
    assert!(Source::parse("a.png", None).is_none());
    assert_eq!(
        Source::parse("https://example.org/path?x=y", None),
        Some(Source::Remote)
    );
    assert!(Source::parse("https://example.org:8090/a.jpg", None).is_none());
}

#[test]
fn decodes_static_gif_webp_and_vector_without_external_svg_resources() {
    use ::image::{
        ExtendedColorType, ImageEncoder,
        codecs::{gif::GifEncoder, webp::WebPEncoder},
    };
    let color = [198, 20, 10, 255];
    let mut gif = Vec::new();
    GifEncoder::new(&mut gif)
        .encode(&color, 1, 1, ExtendedColorType::Rgba8)
        .unwrap();
    let mut webp = Vec::new();
    WebPEncoder::new_lossless(&mut webp)
        .write_image(&color, 1, 1, ExtendedColorType::Rgba8)
        .unwrap();
    for bytes in [gif, webp] {
        assert!(matches!(
            thumbnail(&bytes),
            Ok(Handle::Rgba {
                width: 1,
                height: 1,
                ..
            })
        ));
    }
    let svg = |body: &str| {
        format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="1000" height="500">{body}</svg>"#)
    };
    assert!(matches!(
        thumbnail(svg(r#"<rect width="32" height="32" fill="blue"/>"#).as_bytes()),
        Ok(Handle::Rgba {
            width: 800,
            height: 400,
            ..
        })
    ));
    for body in [
        r#"<image href="file:///tmp/picture.png"/>"#,
        r#"<image href="https://example.org/photo"/>"#,
        "<script/>",
        "<foreignObject/>",
        "<filter/>",
    ] {
        assert!(thumbnail(svg(body).as_bytes()).is_err());
    }
    assert!(thumbnail(b"broken").is_err());
    assert!(thumbnail(&vec![0; MAX_IMAGE_BYTES + 1]).is_err());
}
