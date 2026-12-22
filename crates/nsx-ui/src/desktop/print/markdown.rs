//! Conservative Markdown for paper. Unknown HTML is literal and links
//! never resolve. Only decoded images supplied with the snapshot can print.
use super::layout::{SIZE, Styled, attrs};
use iced::{advanced::graphics::text::cosmic_text as ct, widget::image};
use nsx_application::rich::{Alignment, Face, Style};
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};

#[derive(Clone, Copy, Default)]
struct Appearance {
    style: Style,
    strike: bool,
}
#[derive(Default)]
struct Line {
    text: Vec<(String, ct::Attrs<'static>)>,
    appearance: Appearance,
    stack: Vec<Appearance>,
    heading: Option<usize>,
    bytes: usize,
}
impl Line {
    fn push(&mut self, s: &str) -> Result<(), String> {
        self.bytes += s.len();
        if self.bytes > 128 * 1024 {
            return Err("A paragraph is too long for formatted printing.".into());
        }
        let ink = attrs(self.appearance.style).metadata(usize::from(self.appearance.strike));
        if let Some((prev, style)) = self.text.last_mut()
            && *style == ink
        {
            prev.push_str(s);
        } else if !s.is_empty() {
            self.text.push((s.to_owned(), ink));
        }
        Ok(())
    }
    fn flush(&mut self, doc: &mut Styled) -> Result<(), String> {
        if !self.text.is_empty() {
            let size = self
                .heading
                .map_or(SIZE, |level| [28., 24., 21., 19., 17., 16.][level - 1]);
            doc.paragraph(
                self.text.iter().map(|(s, a)| (s.as_str(), a.clone())),
                Alignment::Left,
                size,
            )?;
            self.text.clear();
            self.bytes = 0;
        }
        Ok(())
    }
}

impl Styled {
    pub fn markdown(
        mut self,
        source: &str,
        pictures: &[(String, image::Handle)],
    ) -> Result<Self, String> {
        let mut line = Line::default();
        let mut lists: Vec<Option<u64>> = Vec::new();
        let mut skip_alt = 0;
        let mut code = false;
        let mut num_images = 0;
        let options =
            Options::ENABLE_TASKLISTS | Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH;
        for event in Parser::new_ext(source, options) {
            if skip_alt != 0 {
                match event {
                    Event::Start(Tag::Image { .. }) => skip_alt += 1,
                    Event::End(TagEnd::Image) => skip_alt -= 1,
                    _ => {}
                }
                continue;
            }
            match event {
                Event::Start(Tag::Image { dest_url, .. }) => {
                    line.flush(&mut self)?;
                    if let Some((_, handle)) =
                        pictures.iter().find(|(key, _)| key == dest_url.as_ref())
                    {
                        num_images += 1;
                        if num_images > 256 {
                            return Err("Too many pictures to print.".into());
                        }
                        self.picture(handle.clone(), Alignment::Center)?;
                        skip_alt = 1;
                    } else {
                        // Unavailable images keep their alt text, so process
                        // the matching end tag with a balanced style stack.
                        line.stack.push(line.appearance);
                        self.missing = true;
                        line.push("[Image unavailable] ")?;
                    }
                }
                Event::Start(tag) => {
                    line.stack.push(line.appearance);
                    match tag {
                        Tag::Heading { level, .. } => {
                            line.flush(&mut self)?;
                            self.space(8.);
                            line.heading = Some(level as usize);
                            line.appearance.style.bold = true;
                        }
                        Tag::Strong | Tag::TableHead => line.appearance.style.bold = true,
                        Tag::Emphasis => line.appearance.style.italic = true,
                        Tag::Strikethrough => line.appearance.strike = true,
                        Tag::Link { .. } => line.appearance.style.color = Some(0x224fac),
                        Tag::BlockQuote(_) => {
                            line.flush(&mut self)?;
                            line.appearance.style.italic = true;
                            line.appearance.style.color = Some(0x44556a);
                            line.push("│  ")?;
                        }
                        Tag::List(start) => lists.push(start),
                        Tag::Item => {
                            line.flush(&mut self)?;
                            line.push(&"   ".repeat(lists.len().saturating_sub(1).min(12)))?;
                            if let Some(Some(n)) = lists.last_mut() {
                                line.push(&format!("{n}. "))?;
                                *n = n.saturating_add(1);
                            } else {
                                line.push("•  ")?;
                            }
                        }
                        Tag::CodeBlock(_) => {
                            line.flush(&mut self)?;
                            line.appearance.style.face = Face::Mono;
                            code = true;
                        }
                        Tag::TableCell => line.push("  │  ")?,
                        _ => {}
                    }
                }
                Event::End(tag) => {
                    match tag {
                        TagEnd::Heading(_)
                        | TagEnd::Paragraph
                        | TagEnd::CodeBlock
                        | TagEnd::BlockQuote(_)
                        | TagEnd::List(_)
                        | TagEnd::Table => {
                            line.flush(&mut self)?;
                            self.space(6.);
                            line.heading = None;
                            code = false;
                            if let TagEnd::List(_) = tag {
                                lists.pop();
                            }
                        }
                        TagEnd::TableRow | TagEnd::TableHead | TagEnd::Item => {
                            line.flush(&mut self)?
                        }
                        _ => {}
                    }
                    line.appearance = line.stack.pop().unwrap_or_default();
                }
                Event::Text(s) if code => {
                    for chunk in s.split_inclusive('\n') {
                        line.push(chunk.trim_end_matches('\n'))?;
                        if chunk.ends_with('\n') {
                            if line.text.is_empty() {
                                line.push(" ")?;
                            }
                            line.flush(&mut self)?;
                        }
                    }
                }
                Event::Text(s) | Event::Html(s) | Event::InlineHtml(s) => line.push(&s)?,
                Event::Code(s) => {
                    let old = line.appearance.style.face;
                    line.appearance.style.face = Face::Mono;
                    line.push(&s)?;
                    line.appearance.style.face = old;
                }
                Event::SoftBreak => line.push(" ")?,
                Event::HardBreak => line.flush(&mut self)?,
                Event::TaskListMarker(checked) => {
                    if let Some((label, _)) = line.text.last_mut()
                        && label.ends_with("•  ")
                    {
                        label.truncate(label.len() - "•  ".len());
                    }
                    line.push(if checked { "☑ " } else { "☐ " })?
                }
                Event::Rule => {
                    line.flush(&mut self)?;
                    line.push("─────────────────────────────────────────────")?;
                    line.flush(&mut self)?;
                }
                _ => {}
            }
        }
        line.flush(&mut self)?;
        Ok(self)
    }
}
