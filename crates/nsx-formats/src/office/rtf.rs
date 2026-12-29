//! Read an RTF text subset. Skip embedded objects, destinations and field instructions.
use super::*;
use nsx_application::rich::Alignment;
#[derive(Clone, Copy, Default)]
struct Group {
    style: Style,
    skip: bool,
    fallback: usize,
}

pub(super) fn read(data: &[u8], d: &mut Draft) -> Result<()> {
    if !data.starts_with(br"{\rtf1") || data.len() > MAX {
        return Err("Expected an RTF 1 document up to 16 MiB.".into());
    }
    let mut stack = Vec::new();
    let mut g = Group {
        fallback: 1,
        ..Default::default()
    };
    let mut i = 0;
    let mut skip = 0;
    let mut high = None;
    while i < data.len() {
        let b = data[i];
        i += 1;
        if stack.is_empty() && i > 1 && !b.is_ascii_whitespace() {
            return Err("Unexpected text outside RTF.".into());
        }
        let mut ch = match b {
            b'{' => {
                if stack.len() >= 256 {
                    return Err("RTF is nested too deeply.".into());
                }
                stack.push(g);
                continue;
            }
            b'}' => {
                g = stack.pop().ok_or("Unbalanced RTF group.")?;
                continue;
            }
            b'\r' | b'\n' => continue,
            b'\\' => {
                let symbol = *data.get(i).ok_or("Truncated RTF escape.")?;
                i += 1;
                match symbol {
                    b'\\' | b'{' | b'}' => symbol as char,
                    b'~' => '\u{a0}',
                    b'_' => '\u{2011}',
                    b'*' => {
                        g.skip = true;
                        continue;
                    }
                    b'\'' => {
                        let hex = data
                            .get(i..i + 2)
                            .and_then(|s| std::str::from_utf8(s).ok())
                            .and_then(|s| u8::from_str_radix(s, 16).ok())
                            .ok_or("Bad RTF hex escape.")?;
                        i += 2;
                        ansi(hex)
                    }
                    _ if symbol.is_ascii_alphabetic() => {
                        let start = i - 1;
                        while data.get(i).is_some_and(u8::is_ascii_alphabetic) {
                            i += 1
                        }
                        let key = &data[start..i];
                        let start = i;
                        if data.get(i) == Some(&b'-') {
                            i += 1
                        }
                        while data.get(i).is_some_and(u8::is_ascii_digit) {
                            i += 1
                        }
                        let num = if i == start {
                            None
                        } else {
                            Some(
                                std::str::from_utf8(&data[start..i])
                                    .unwrap()
                                    .parse::<i32>()
                                    .map_err(|_| "Bad RTF parameter.")?,
                            )
                        };
                        if data.get(i) == Some(&b' ') {
                            i += 1
                        }
                        if key == b"bin" {
                            let size = num
                                .and_then(|v| usize::try_from(v).ok())
                                .ok_or("Invalid binary data.")?;
                            i = i
                                .checked_add(size)
                                .filter(|j| *j <= data.len())
                                .ok_or("Truncated binary data.")?;
                            continue;
                        }
                        if g.skip {
                            continue;
                        }
                        match key {
                            b"fonttbl" | b"colortbl" | b"stylesheet" | b"info" | b"pict"
                            | b"object" | b"header" | b"footer" | b"fldinst" | b"listtable"
                            | b"listoverridetable" | b"generator" | b"filetbl" | b"datastore"
                            | b"themedata" | b"shp" => {
                                g.skip = true;
                                continue;
                            }
                            b"ansicpg" if num != Some(1252) => {
                                return Err("RTF import supports Unicode and Windows-1252.".into());
                            }
                            b"b" => {
                                g.style.bold = num != Some(0);
                                continue;
                            }
                            b"i" => {
                                g.style.italic = num != Some(0);
                                continue;
                            }
                            b"plain" => {
                                g.style = Style::default();
                                continue;
                            }
                            b"qc" | b"qr" | b"ql" | b"pard" => {
                                let a = match key {
                                    b"qc" => Alignment::Center,
                                    b"qr" => Alignment::Right,
                                    _ => Alignment::Left,
                                };
                                d.rich.align_lines(d.line..d.line + 1, a);
                                continue;
                            }
                            b"par" | b"line" | b"row" => '\n',
                            b"tab" | b"cell" => '\t',
                            b"emdash" => '—',
                            b"endash" => '–',
                            b"bullet" => '•',
                            b"lquote" => '‘',
                            b"rquote" => '’',
                            b"ldblquote" => '“',
                            b"rdblquote" => '”',
                            b"uc" => {
                                g.fallback = num
                                    .filter(|n| (0..=32).contains(n))
                                    .ok_or("Invalid RTF fallback.")?
                                    as usize;
                                continue;
                            }
                            b"u" => {
                                let v = num
                                    .filter(|n| (-32768..=65535).contains(n))
                                    .ok_or("Invalid RTF Unicode.")?
                                    as u16;
                                skip = g.fallback;
                                if (0xd800..=0xdbff).contains(&v) {
                                    high = Some(v);
                                    continue;
                                }
                                let point = if let Some(h) = high.take() {
                                    if !(0xdc00..=0xdfff).contains(&v) {
                                        return Err("Invalid RTF surrogate.".into());
                                    }
                                    65536 + ((h as u32 - 0xd800) << 10) + (v as u32 - 0xdc00)
                                } else {
                                    v as u32
                                };
                                let c = char::from_u32(point).ok_or("Invalid RTF character.")?;
                                d.push(c.encode_utf8(&mut [0; 4]), g.style)?;
                                continue;
                            }
                            _ => continue,
                        }
                    }
                    _ => continue,
                }
            }
            _ => ansi(b),
        };
        if g.skip {
            continue;
        }
        if skip > 0 {
            skip -= 1;
            continue;
        }
        if ch == '\r' {
            ch = '\n'
        }
        d.push(ch.encode_utf8(&mut [0; 4]), g.style)?;
    }
    if !stack.is_empty() || high.is_some() {
        return Err("Truncated RTF document.".into());
    }
    Ok(())
}
fn ansi(b: u8) -> char {
    if b.is_ascii() {
        b as char
    } else {
        encoding_rs::WINDOWS_1252
            .decode(&[b])
            .0
            .chars()
            .next()
            .unwrap_or('�')
    }
}
