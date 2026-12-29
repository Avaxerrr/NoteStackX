use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use nsx_application::rich::{Alignment, Face, MAX_IMAGE_BYTES, MAX_IMAGES};
use std::collections::HashMap;

fn style(r: Node<'_, '_>) -> Style {
    let mut style = Style::default();
    if let Some(props) = r.children().find(|n| tag(*n, "rPr")) {
        for p in props.children() {
            let val = attr(p, "val").unwrap_or("");
            let on = !matches!(val, "0" | "off" | "false");
            match p.tag_name().name() {
                "b" => style.bold = on,
                "i" => style.italic = on,
                "color" if val.len() == 6 => style.color = u32::from_str_radix(val, 16).ok(),
                "rFonts" => {
                    style.face = match attr(p, "ascii") {
                        Some("Consolas" | "Courier New") => Face::Mono,
                        Some("Times New Roman" | "Georgia" | "Cambria") => Face::Serif,
                        _ => Face::Sans,
                    }
                }
                _ => {}
            }
        }
    }
    style
}

pub(super) fn read(pkg: &mut Package<'_>, d: &mut Draft) -> Result<()> {
    let src = xml(pkg, "word/document.xml")?;
    let doc = parse(&src)?;
    let body = doc
        .descendants()
        .find(|n| tag(*n, "body"))
        .ok_or("Missing Word document body.")?;
    let rels = if pkg.index_for_name("word/_rels/document.xml.rels").is_some() {
        xml(pkg, "word/_rels/document.xml.rels")?
    } else {
        "<Relationships/>".into()
    };
    let rels = parse(&rels)?;
    let images: HashMap<_, _> = rels
        .descendants()
        .filter(|n| tag(*n, "Relationship") && attr(*n, "TargetMode") != Some("External"))
        .filter_map(|n| Some((attr(n, "Id")?, attr(n, "Target")?)))
        .collect();
    let mut remaining = MAX_IMAGE_BYTES;
    let mut previous_row = None;
    let mut previous_cell = None;
    for (i, p) in body
        .descendants()
        .filter(|n| tag(*n, "p") && !n.ancestors().skip(1).any(|a| tag(a, "p") || tag(a, "del")))
        .enumerate()
    {
        let row = p.ancestors().find(|a| tag(*a, "tr"));
        let cell = p.ancestors().find(|a| tag(*a, "tc"));
        if i != 0 {
            d.plain(
                if row.is_some() && row == previous_row && cell != previous_cell {
                    "\t"
                } else {
                    "\n"
                },
            )?
        }
        previous_row = row;
        previous_cell = cell;
        let props = p.children().find(|n| tag(*n, "pPr"));
        let alignment = props
            .and_then(|n| n.children().find(|c| tag(*c, "jc")))
            .and_then(|n| attr(n, "val"));
        let alignment = match alignment {
            Some("center") => Alignment::Center,
            Some("right" | "end") => Alignment::Right,
            _ => Alignment::Left,
        };
        d.rich.align_lines(d.line..d.line + 1, alignment);
        if props.is_some_and(|n| n.children().any(|c| tag(c, "numPr"))) {
            d.plain("• ")?
        }
        let heading = props
            .and_then(|n| n.children().find(|c| tag(*c, "pStyle")))
            .and_then(|n| attr(n, "val"))
            .is_some_and(|s| s.starts_with("Heading"));
        for run in p
            .descendants()
            .filter(|n| tag(*n, "r") && !n.ancestors().any(|a| tag(a, "del")))
        {
            let mut st = style(run);
            st.bold |= heading;
            for n in run.children().filter(Node::is_element) {
                match n.tag_name().name() {
                    "t" => d.push(n.text().unwrap_or_default(), st)?,
                    "br" | "cr" => d.plain("\n")?,
                    "tab" => d.plain("\t")?,
                    "drawing" => {
                        let path = n
                            .descendants()
                            .find(|a| tag(*a, "blip"))
                            .and_then(|a| attr(a, "embed"))
                            .and_then(|id| images.get(id))
                            .map(|s| s.trim_start_matches("/word/"));
                        if let Some(path) = path
                            && path.starts_with("media/")
                            && !path.contains("..")
                            && d.rich.images.len() < MAX_IMAGES
                            && let Ok(data) = part(pkg, &format!("word/{path}"), remaining)
                            && (data.starts_with(b"\x89PNG\r\n\x1a\n")
                                || data.starts_with(&[255, 216, 255]))
                        {
                            remaining -= data.len();
                            d.rich.positions.insert(d.rich.images.len(), d.line);
                            d.rich.images.push(STANDARD.encode(data).into());
                        } else {
                            d.plain("[picture omitted]")?
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    Ok(())
}
