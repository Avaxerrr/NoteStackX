//! Keep v1 independently readable. v2/v3 contain a literal editable document.
use nsx_application::{RichData, rich::Rich};
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Styled<T, R> {
    v: u32,
    text: T,
    rich: R,
}

pub fn decode_document(json: &str) -> Result<(String, Option<RichData>), String> {
    if !json.trim_start().starts_with('{') {
        return Err("Expected a NoteStackX JSON object.".into());
    }
    #[derive(Deserialize)]
    struct Version {
        v: u32,
    }
    let version: Version =
        serde_json::from_str(json).map_err(|_| "Invalid NoteStackX document version.")?;
    match version.v {
        1 => super::decode_nsxd(json).map(|text| (text, None)),
        2 | 3 => {
            let doc: Styled<String, Rich> = serde_json::from_str(json).map_err(
                |_| "Invalid rich document or unsupported fields. The original file is unchanged.",
            )?;
            if u32::from(doc.rich.version()) != doc.v {
                return Err("Rich document version does not match its content.".into());
            }
            doc.rich.validate(&doc.text)?;
            Ok((doc.text, Some(doc.rich.into())))
        }
        _ => Err("Unsupported NoteStackX document version.".into()),
    }
}
pub fn encode_rich(text: &str, rich: &Rich) -> Result<String, String> {
    rich.validate(text)?;
    serde_json::to_string(&Styled {
        v: u32::from(rich.version()),
        text,
        rich,
    })
    .map_err(|_| "Could not encode the rich document.".into())
}

/// Only validated style values and base64 payloads enter attributes.
pub fn export_rich(text: &str, rich: &Rich) -> Result<String, String> {
    use nsx_application::rich::{Alignment, Face};
    use std::fmt::Write;
    rich.validate(text)?;
    let mut page = include_str!("header.html")
        .replace("default-src 'none';", "default-src 'none'; img-src data:;");
    let escape = |text: &str| {
        text.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    };
    let picture = |page: &mut String, image: &str| {
        let mime = if image.starts_with("iVBOR") {
            "png"
        } else {
            "jpeg"
        };
        let _ = write!(
            page,
            "<div><img alt=\"Embedded picture\" style=\"max-width:100%\" src=\"data:image/{mime};base64,{image}\"></div>"
        );
    };
    let mut start = 0;
    for (line, paragraph) in text.split('\n').enumerate() {
        let align = match rich.alignment_at(line) {
            Alignment::Left => "left",
            Alignment::Center => "center",
            Alignment::Right => "right",
        };
        let _ = write!(
            page,
            "<div style=\"white-space:pre-wrap;overflow-wrap:anywhere;text-align:{align}\">"
        );
        let end = start + paragraph.len();
        let mut pos = start;
        let first = rich.spans.partition_point(|s| s.end <= start);
        for span in rich.spans[first..].iter().take_while(|s| s.start < end) {
            let from = span.start.max(start);
            page.push_str(&escape(&text[pos..from]));
            let family = match span.style.face {
                Face::Sans => "sans-serif",
                Face::Serif => "serif",
                Face::Mono => "monospace",
            };
            let _ = write!(page, "<span style=\"font-family:{family};");
            if span.style.bold {
                page.push_str("font-weight:bold;")
            }
            if span.style.italic {
                page.push_str("font-style:italic;")
            }
            if let Some(c) = span.style.color {
                let _ = write!(page, "color:#{c:06x};");
            }
            page.push_str("\">");
            pos = span.end.min(end);
            page.push_str(&escape(&text[from..pos]));
            page.push_str("</span>");
        }
        page.push_str(&escape(&text[pos..end]));
        if paragraph.is_empty() {
            page.push_str("<br>");
        }
        for (&i, &at) in &rich.positions {
            if line == at {
                picture(&mut page, &rich.images[i]);
            }
        }
        page.push_str("</div>");
        start = end + 1;
    }
    for (i, image) in rich.images.iter().enumerate() {
        if !rich.positions.contains_key(&i) {
            picture(&mut page, image);
        }
    }
    page.push_str("</body></html>\n");
    Ok(page)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn paragraph_fixture_exports_positioned_pictures_and_rejects_invalid_positions() {
        let fixture = include_str!("../tests/rich-v3.nsx").trim();
        let (text, rich) = decode_document(fixture).unwrap();
        let rich = rich.unwrap();
        assert_eq!(encode_rich(&text, &rich).unwrap(), fixture);
        let html = export_rich(&text, &rich).unwrap();
        assert!(html.find("Above").unwrap() < html.find("<img").unwrap());
        assert!(html.find("<img").unwrap() < html.find("Below").unwrap());
        assert_eq!(html.matches("font-weight:bold").count(), 2);
        assert_eq!(html.matches("text-align:right").count(), 1);
        for (from, to) in [
            ("\"0\":0", "\"0\":1,\"0\":0"),
            ("\"v\":3", "\"v\":2"),
            ("\"0\":0", "\"0\":2"),
            ("\"0\":0", "\"1\":0"),
            ("\"1\":\"right\"", "\"2\":\"right\""),
        ] {
            assert!(decode_document(&fixture.replace(from, to)).is_err());
        }
    }
    #[test]
    fn fixture_and_downgrade_guards() {
        let fixture = include_str!("../tests/rich-v2.nsx").trim();
        let (text, rich) = decode_document(fixture).unwrap();
        let rich = rich.unwrap();
        assert_eq!(text, "A λ📝\n");
        assert_eq!(encode_rich(&text, &rich).unwrap(), fixture);
        let html = export_rich(&(text.clone() + "<script>alert(1)</script>"), &rich).unwrap();
        assert!(html.contains("font-weight:bold") && html.contains("text-align:center"));
        assert!(html.contains("&lt;script&gt;") && !html.contains("<script>"));
        assert!(super::super::decode_nsxd(fixture).is_err());
        for (from, to) in [
            ("\"v\":2", "\"v\":3"),
            ("\"text\":", "\"text\":\"x\",\"text\":"),
            ("\"rich\":", "\"extra\":{},\"rich\":"),
            ("\"bold\":", "\"field\":null,\"bold\":"),
            ("\"end\":4", "\"end\":3"),
            ("\"alignment\":", "\"unknown\":0,\"alignment\":"),
            ("\"images\":[]", "\"images\":[\"xyz\"]"),
        ] {
            assert!(decode_document(&fixture.replace(from, to)).is_err());
        }
    }
}
