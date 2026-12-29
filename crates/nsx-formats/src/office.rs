//! Bounded, offline conversion. No relationship is ever opened outside the archive.
mod export;
mod rtf;
mod word;
pub use export::docx;
use nsx_application::rich::{Rich, Span, Style};
use roxmltree::{Document, Node};
use std::io::{Cursor, Read};
use zip::ZipArchive;

const MAX: usize = 16 * 1024 * 1024;
type Result<T> = std::result::Result<T, String>;
type Package<'a> = ZipArchive<Cursor<&'a [u8]>>;

#[derive(Default)]
struct Draft {
    text: String,
    rich: Rich,
    line: usize,
}
impl Draft {
    fn push(&mut self, s: &str, style: Style) -> Result<()> {
        if self.text.len() + s.len() > MAX || self.rich.spans.len() >= 200_000 {
            return Err("Imported document exceeds the editing limit.".into());
        }
        let start = self.text.len();
        self.text.push_str(s);
        self.line += s.bytes().filter(|b| *b == b'\n').count();
        if !s.is_empty() && style != Style::default() {
            if let Some(last) = self.rich.spans.last_mut()
                && last.end == start
                && last.style == style
            {
                last.end = self.text.len()
            } else {
                self.rich.spans.push(Span {
                    start,
                    end: self.text.len(),
                    style,
                })
            }
        }
        Ok(())
    }
    fn plain(&mut self, s: &str) -> Result<()> {
        self.push(s, Style::default())
    }
}

fn part(pkg: &mut Package<'_>, name: &str, limit: usize) -> Result<Vec<u8>> {
    let file = pkg
        .by_name(name)
        .map_err(|_| format!("Missing or unreadable document part: {name}"))?;
    if file.size() > limit as u64 {
        return Err("Office document part is too large.".into());
    }
    let mut bytes = Vec::new();
    file.take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "Corrupt Office document part.")?;
    if bytes.len() > limit {
        return Err("Office document exceeds import limits.".into());
    }
    Ok(bytes)
}
fn xml(pkg: &mut Package<'_>, name: &str) -> Result<String> {
    String::from_utf8(part(pkg, name, MAX)?).map_err(|_| "Expected UTF-8 XML.".into())
}
fn parse(s: &str) -> Result<Document<'_>> {
    Document::parse_with_options(
        s,
        roxmltree::ParsingOptions {
            nodes_limit: 500_000,
            ..Default::default()
        },
    )
    .map_err(|_| "Malformed or oversized document XML.".into())
}
fn attr<'a>(n: Node<'a, '_>, name: &str) -> Option<&'a str> {
    n.attributes().find(|a| a.name() == name).map(|a| a.value())
}
fn tag(n: Node<'_, '_>, name: &str) -> bool {
    n.is_element() && n.tag_name().name() == name
}

pub fn import(kind: nsx_application::ImportKind, bytes: &[u8]) -> Result<(String, Option<Rich>)> {
    use nsx_application::ImportKind::*;
    let mut draft = Draft::default();
    if kind == Rtf {
        rtf::read(bytes, &mut draft)?;
    } else {
        let mut pkg = ZipArchive::new(Cursor::new(bytes))
            .map_err(|_| "Invalid or encrypted Office document.")?;
        if pkg.len() > 4096 {
            return Err("Too many Office document parts.".into());
        }
        match kind {
            Docx => word::read(&mut pkg, &mut draft)?,
            Odt => odt(&xml(&mut pkg, "content.xml")?, &mut draft)?,
            Xlsx => return Ok((sheet(&mut pkg)?, None)),
            Rtf => unreachable!(),
        }
    }
    draft.rich.validate(&draft.text)?;
    Ok((draft.text, Some(draft.rich)))
}
fn odt(src: &str, d: &mut Draft) -> Result<()> {
    let doc = parse(src)?;
    let body = doc
        .descendants()
        .find(|n| tag(*n, "text"))
        .ok_or("Missing ODT text.")?;
    let mut first = true;
    for p in body.descendants().filter(|n| tag(*n, "p") || tag(*n, "h")) {
        if !first {
            d.plain("\n")?
        }
        first = false;
        let style = Style {
            bold: tag(p, "h"),
            ..Default::default()
        };
        for n in p.descendants() {
            if n.is_text() {
                d.push(n.text().unwrap_or_default(), style)?
            } else if tag(n, "tab") {
                d.plain("\t")?
            } else if tag(n, "line-break") {
                d.plain("\n")?
            } else if tag(n, "s") {
                let count = attr(n, "c")
                    .unwrap_or("1")
                    .parse::<usize>()
                    .ok()
                    .filter(|x| *x <= 65536)
                    .ok_or("Unexpected ODT space count.")?;
                d.plain(&" ".repeat(count))?
            }
        }
    }
    Ok(())
}

fn strings(n: Node<'_, '_>) -> String {
    n.descendants()
        .filter(|n| tag(*n, "t"))
        .filter_map(|n| n.text())
        .collect()
}
fn sheet(pkg: &mut Package<'_>) -> Result<String> {
    let book = xml(pkg, "xl/workbook.xml")?;
    let book = parse(&book)?;
    let sheet = book
        .descendants()
        .find(|n| tag(*n, "sheet") && matches!(attr(*n, "state"), None | Some("visible")))
        .ok_or("No visible worksheet.")?;
    let id = attr(sheet, "id").ok_or("Missing worksheet relationship.")?;
    let rels = xml(pkg, "xl/_rels/workbook.xml.rels")?;
    let rels = parse(&rels)?;
    let target = rels
        .descendants()
        .find(|n| {
            tag(*n, "Relationship")
                && attr(*n, "Id") == Some(id)
                && attr(*n, "TargetMode") != Some("External")
        })
        .and_then(|n| attr(n, "Target"))
        .ok_or("Cannot locate worksheet.")?;
    let path = if let Some(t) = target.strip_prefix('/') {
        t.to_owned()
    } else {
        format!("xl/{target}")
    };
    if !path.starts_with("xl/worksheets/") || path.contains("..") {
        return Err("Unsupported worksheet path.".into());
    }
    let mut shared = Vec::new();
    if pkg.index_for_name("xl/sharedStrings.xml").is_some() {
        let data = xml(pkg, "xl/sharedStrings.xml")?;
        for n in parse(&data)?.descendants().filter(|n| tag(*n, "si")) {
            shared.push(strings(n))
        }
    }
    let data = xml(pkg, &path)?;
    let doc = parse(&data)?;
    let mut out = Draft::default();
    let mut row = 0;
    for r in doc.descendants().filter(|n| tag(*n, "row")) {
        let index = attr(r, "r")
            .map_or(Ok(row + 1), str::parse::<usize>)
            .map_err(|_| "Invalid row.")?;
        if index <= row || index > 100_000 {
            return Err("Unsupported worksheet row.".into());
        }
        out.plain(&"\n".repeat(index - row - usize::from(row == 0)))?;
        row = index;
        let mut col = 0usize;
        for c in r.children().filter(|n| tag(*n, "c")) {
            let next = if let Some(reference) = attr(c, "r") {
                reference
                    .bytes()
                    .take_while(u8::is_ascii_uppercase)
                    .fold(0usize, |a, b| {
                        a.saturating_mul(26).saturating_add((b - b'A' + 1) as usize)
                    })
            } else {
                col + 1
            };
            if next <= col || next > 16384 {
                return Err("Unsupported worksheet column.".into());
            }
            out.plain(&"\t".repeat(next - col - usize::from(col == 0)))?;
            col = next;
            let raw = c
                .children()
                .find(|n| tag(*n, "v"))
                .and_then(|n| n.text())
                .unwrap_or_default();
            let value = match attr(c, "t") {
                Some("s") => raw
                    .parse::<usize>()
                    .ok()
                    .and_then(|i| shared.get(i))
                    .ok_or("Missing cell text.")?
                    .clone(),
                Some("inlineStr") => strings(c),
                Some("b") => if raw == "1" { "TRUE" } else { "FALSE" }.into(),
                _ if raw.is_empty() && c.children().any(|n| tag(n, "f")) => "[uncalculated]".into(),
                _ => raw.into(),
            };
            if value.contains(['\n', '\t', '"']) {
                out.plain(&format!("\"{}\"", value.replace('"', "\"\"")))?
            } else {
                out.plain(&value)?
            }
        }
    }
    Ok(out.text)
}
