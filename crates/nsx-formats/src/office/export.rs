use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use nsx_application::rich::{Alignment, Face};
use std::io::Write;
use zip::{ZipWriter, write::SimpleFileOptions};

fn entry(zip: &mut ZipWriter<Cursor<Vec<u8>>>, name: &str, bytes: &[u8]) -> Result<()> {
    zip.start_file(name, SimpleFileOptions::default())
        .map_err(|e| e.to_string())?;
    zip.write_all(bytes).map_err(|e| e.to_string())
}
fn run(xml: &mut String, text: &str, st: Style) {
    xml.push_str("<w:r><w:rPr>");
    if st.bold {
        xml.push_str("<w:b/>")
    }
    if st.italic {
        xml.push_str("<w:i/>")
    }
    if let Some(c) = st.color {
        xml.push_str(&format!("<w:color w:val=\"{c:06X}\"/>"))
    }
    let font = match st.face {
        Face::Sans => "Calibri",
        Face::Mono => "Consolas",
        Face::Serif => "Cambria",
    };
    xml.push_str(&format!(
        "<w:rFonts w:ascii=\"{font}\" w:hAnsi=\"{font}\"/></w:rPr><w:t xml:space=\"preserve\">"
    ));
    for ch in text.chars() {
        match ch {
            '&' => xml.push_str("&amp;"),
            '<' => xml.push_str("&lt;"),
            '>' => xml.push_str("&gt;"),
            '\t' => xml.push_str("</w:t><w:tab/><w:t xml:space=\"preserve\">"),
            c => xml.push(c),
        }
    }
    xml.push_str("</w:t></w:r>");
}
pub fn docx(text: &str, rich: Option<&Rich>) -> Result<Vec<u8>> {
    let empty = Rich::default();
    let rich = rich.unwrap_or(&empty);
    rich.validate(text)?;
    if text.len() > MAX
        || text
            .chars()
            .any(|c| matches!(c, '\u{fffe}' | '\u{ffff}') || (c < ' ' && !matches!(c, '\t' | '\n')))
    {
        return Err("Unsupported control characters or oversized document.".into());
    }
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    entry(&mut zip,"[Content_Types].xml",br#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/><Default Extension="jpg" ContentType="image/jpeg"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#)?;
    entry(&mut zip,"_rels/.rels",br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#)?;
    let mut rels = String::from(
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
    );
    let mut sizes = Vec::new();
    for (i, encoded) in rich.images.iter().enumerate() {
        let bytes = STANDARD
            .decode(encoded.as_bytes())
            .map_err(|e| e.to_string())?;
        let ext = if bytes.starts_with(&[255, 216]) {
            "jpg"
        } else {
            "png"
        };
        let (w, h) = image::ImageReader::new(Cursor::new(&bytes))
            .with_guessed_format()
            .map_err(|e| e.to_string())?
            .into_dimensions()
            .map_err(|_| "Cannot determine picture size.")?;
        if w == 0 || h == 0 {
            return Err("Invalid picture dimensions.".into());
        }
        let scale = 9525_f64
            .min(5_486_400.0 / w as f64)
            .min(7_315_200.0 / h as f64);
        sizes.push((
            (w as f64 * scale).round().max(1.) as u32,
            (h as f64 * scale).round().max(1.) as u32,
        ));
        entry(&mut zip, &format!("word/media/pic{i}.{ext}"), &bytes)?;
        rels.push_str(&format!(r#"<Relationship Id="pic{i}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/pic{i}.{ext}"/>"#));
    }
    rels.push_str("</Relationships>");
    entry(&mut zip, "word/_rels/document.xml.rels", rels.as_bytes())?;
    let mut xml = String::from(
        r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture"><w:body>"#,
    );
    let last = text.bytes().filter(|b| *b == b'\n').count();
    let mut pos = 0;
    for (line, s) in text.split('\n').enumerate() {
        let align = match rich.alignment_at(line) {
            Alignment::Left => "left",
            Alignment::Center => "center",
            Alignment::Right => "right",
        };
        xml.push_str(&format!("<w:p><w:pPr><w:jc w:val=\"{align}\"/></w:pPr>"));
        let end = pos + s.len();
        while pos < end {
            let index = rich.spans.partition_point(|s| s.end <= pos);
            let next = rich
                .spans
                .get(index)
                .map_or(end, |s| if s.start <= pos { s.end } else { s.start })
                .min(end);
            run(&mut xml, &text[pos..next], rich.at(pos));
            if xml.len() > MAX {
                return Err("Word export exceeds 16 MiB of XML.".into());
            }
            pos = next;
        }
        for (i, (width, height)) in sizes.iter().enumerate() {
            if rich.positions.get(&i).copied().unwrap_or(last) != line {
                continue;
            }
            let id = i + 1;
            xml.push_str(&format!(r#"<w:r><w:drawing><wp:inline><wp:extent cx="{width}" cy="{height}"/><wp:docPr id="{id}" name="Picture {id}"/><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic><pic:nvPicPr><pic:cNvPr id="{id}" name="Picture {id}"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="pic{i}"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{width}" cy="{height}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r>"#))
        }
        xml.push_str("</w:p>");
        if xml.len() > MAX {
            return Err("Word export exceeds 16 MiB of XML.".into());
        }
        pos += 1;
    }
    xml.push_str("</w:body></w:document>");
    entry(&mut zip, "word/document.xml", xml.as_bytes())?;
    zip.finish()
        .map(|c| c.into_inner())
        .map_err(|e| e.to_string())
}
