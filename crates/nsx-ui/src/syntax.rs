//! Keep a separate parse cache per active document and reset it on a language change.
mod powershell;
use iced::{
    Color, Font,
    advanced::text::{Highlighter, highlighter::Format},
    highlighter as engine,
};
use std::ops::Range;
type Blocks = Option<std::sync::Arc<std::collections::BTreeMap<usize, crate::visual::Block>>>;
type Headings = Option<std::sync::Arc<std::collections::BTreeMap<usize, u8>>>;

#[derive(Clone, PartialEq)]
pub struct Settings {
    pub id: u64,
    pub token: String,
    pub rich: Option<nsx_application::RichData>,
    pub headings: Headings,
    pub blocks: Blocks,
    pub markdown_size: Option<u16>,
    pub dark: bool,
}

pub struct Syntax {
    rich: Option<nsx_application::RichData>,
    headings: Headings,
    blocks: Blocks,
    markdown: Option<iced::widget::markdown::Settings>,
    starts: Vec<usize>,
    parser: Option<engine::Highlighter>,
    fence: Option<Box<engine::Highlighter>>,
    next: usize,
    powershell: Option<Vec<powershell::Context>>,
    dark: bool,
}

impl Highlighter for Syntax {
    type Settings = Settings;
    type Highlight = Ink;
    type Iterator<'a> = Box<dyn Iterator<Item = (Range<usize>, Ink)> + 'a>;
    fn new(s: &Settings) -> Self {
        let powershell = s.token == "ps1";
        let parser = (s.token != "txt" && !powershell).then(|| {
            engine::Highlighter::new(&engine::Settings {
                token: if s.token == "jsx" {
                    "tsx".into()
                } else {
                    s.token.clone()
                },
                theme: engine::Theme::Base16Ocean,
            })
        });
        Self {
            parser,
            fence: None,
            rich: s.rich.clone(),
            headings: s.headings.clone(),
            blocks: s.blocks.clone(),
            markdown: s
                .markdown_size
                .map(|size| crate::markdown_style::settings(size, s.dark)),
            starts: Vec::new(),
            next: 0,
            powershell: powershell.then(Vec::new),
            dark: s.dark,
        }
    }
    fn update(&mut self, s: &Settings) {
        *self = Self::new(s);
    }
    fn change_line(&mut self, mut n: usize) {
        // Rewind to the start of a fenced block for multiline token state.
        if let Some(blocks) = &self.blocks {
            while n > 0 && matches!(blocks.get(&n), Some(crate::visual::Block::Code(None))) {
                n -= 1;
            }
            self.fence = None;
        }
        self.starts.truncate(n);
        self.next = self.next.min(n);
        if let Some(history) = &mut self.powershell {
            history.truncate(n);
        }
        if let Some(p) = &mut self.parser {
            p.change_line(n)
        }
    }
    fn current_line(&self) -> usize {
        self.parser
            .as_ref()
            .map_or(self.next, Highlighter::current_line)
    }
    fn highlight_line(&mut self, line: &str) -> Self::Iterator<'_> {
        self.next = self.next.saturating_add(1);
        if let Some(rich) = &self.rich {
            use iced::advanced::graphics::text::cosmic_text::{Align, editor_paragraph};
            use nsx_application::rich::Alignment;
            let paragraph = self.next - 1;
            let align = match rich.alignment_at(paragraph) {
                Alignment::Left => Align::Left,
                Alignment::Center => Align::Center,
                Alignment::Right => Align::Right,
            };
            let count = rich
                .positions
                .values()
                .filter(|&&at| at == paragraph)
                .count() as u16;
            let block = self.blocks.as_ref().and_then(|m| m.get(&paragraph));
            let heading = |line| {
                self.headings
                    .as_ref()
                    .and_then(|map| map.get(&line))
                    .copied()
            };
            let metrics = self.markdown.and_then(|settings| {
                crate::markdown_style::metrics(
                    settings,
                    heading(paragraph),
                    matches!(block, Some(crate::visual::Block::Code(_))),
                    line.is_empty(),
                    heading(paragraph + 1).is_some(),
                )
            });
            editor_paragraph(
                align,
                count.saturating_mul(crate::surface::PICTURE_ROWS),
                metrics,
                matches!(
                    block,
                    Some(crate::visual::Block::Header | crate::visual::Block::Row)
                ),
            );
            let markdown = self.markdown.map(|s| s.style);
            let start = self.starts.last().copied().unwrap_or_default();
            let end = start + line.len();
            self.starts.push(end + 1);
            if let (Some(theme), Some(crate::visual::Block::Code(language))) = (markdown, block) {
                if let Some(token) = language {
                    self.fence = (!token.is_empty()).then(|| {
                        Box::new(engine::Highlighter::new(&engine::Settings {
                            token: token.to_string(),
                            theme: engine::Theme::Base16Ocean,
                        }))
                    });
                }
                let font = theme.code_block_font;
                if let Some(parser) = &mut self.fence
                    && line.len() <= 64 * 1024
                {
                    return Box::new(parser.highlight_line(line).map(move |(range, token)| {
                        (
                            range,
                            Ink::Code(
                                token.color().unwrap_or(Color::WHITE),
                                token.font().unwrap_or(font),
                            ),
                        )
                    }));
                }
                return Box::new(std::iter::once((
                    0..line.len(),
                    Ink::Code(Color::WHITE, font),
                )));
            }
            let index = rich.spans.partition_point(|span| span.end <= start);
            return Box::new(
                rich.spans[index..]
                    .iter()
                    .take_while(move |span| span.start < end)
                    .filter_map(move |span| {
                        let range = span.start.saturating_sub(start)..(span.end.min(end) - start);
                        (!range.is_empty()).then(|| {
                            let ink = match markdown {
                                Some(theme) => Ink::Markdown(
                                    span.style,
                                    if span.style.face == nsx_application::rich::Face::Mono {
                                        theme.inline_code_font
                                    } else {
                                        theme.font
                                    },
                                ),
                                None => Ink::Rich(span.style),
                            };
                            (range, ink)
                        })
                    }),
            );
        }
        // Avoid pathological token counts on generated or minified lines.
        // Advance the parser one line, without changing the document.
        let line = if line.len() > 64 * 1024 { "" } else { line };
        if let Some(history) = &mut self.powershell {
            return Box::new(
                powershell::tokens(line, self.dark, history)
                    .into_iter()
                    .map(|(r, c)| (r, Ink::Syntax(c))),
            );
        }
        let Some(p) = &mut self.parser else {
            return Box::new(std::iter::empty());
        };
        let dark = self.dark;
        Box::new(p.highlight_line(line).filter_map(move |(range, style)| {
            style.color().map(|c| (range, Ink::Syntax(ink(c, dark))))
        }))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ink {
    Syntax(Color),
    Code(Color, Font),
    Rich(nsx_application::rich::Style),
    Markdown(nsx_application::rich::Style, Font),
}
pub fn format(ink: &Ink, _: &iced::Theme) -> Format<Font> {
    use iced::font::{Family, Style, Weight};
    use nsx_application::rich::Face;
    match *ink {
        Ink::Code(c, font) => Format {
            color: Some(c),
            font: Some(font),
        },
        Ink::Syntax(c) => Format {
            color: Some(c),
            font: None,
        },
        Ink::Rich(style) | Ink::Markdown(style, _) => {
            let family = match style.face {
                Face::Sans => super::design::ui_font().family,
                Face::Mono => super::design::mono().family,
                Face::Serif => Family::Serif,
            };
            Format {
                color: style.color.map(super::design::rgb),
                font: Some(Font {
                    family: if let Ink::Markdown(_, font) = ink {
                        font.family
                    } else {
                        family
                    },
                    weight: if style.bold {
                        Weight::Bold
                    } else {
                        Weight::Normal
                    },
                    style: if style.italic {
                        Style::Italic
                    } else {
                        Style::Normal
                    },
                    ..Font::default()
                }),
            }
        }
    }
}

fn ink(color: Color, dark: bool) -> Color {
    let [r, g, b, _] = color.into_rgba8();
    let original = u32::from_be_bytes([0, r, g, b]);
    let (light, night) = match original {
        0xb48ead => (0x6740bf, 0xc6a5ff),
        0xa3be8c => (0x147454, 0x8edcb1),
        0xbf616a => (0xb33254, 0xff90a8),
        0xd08770 => (0xa34717, 0xffad78),
        0xebcb8b => (0x885906, 0xf5d487),
        0x8fa1b3 => (0x2254b4, 0x88bcff),
        0x96b5b4 => (0x006e78, 0x75d7d7),
        0x65737e => (0x68748b, 0x929db5),
        _ => (0x202437, 0xf1f1fa),
    };
    super::design::rgb(if dark { night } else { light })
}

// Only strong signatures in an untitled source tab. Never guess a file format.
pub(super) const DETECTION_BYTES: usize = 8192;
pub fn detect(source: &str) -> Option<&'static str> {
    let s = source[..source.floor_char_boundary(source.len().min(DETECTION_BYTES))].trim_start();
    let first = s.lines().next()?;
    if first.starts_with("#!") {
        if first.contains("python") {
            return Some("py");
        }
        if first.ends_with("sh") {
            return Some("sh");
        }
        if first.contains("node") {
            return Some("js");
        }
    }
    let lower = first.to_ascii_lowercase();
    if lower.starts_with("write-host ")
        || lower.starts_with("[cmdletbinding(")
        || lower.starts_with("param([")
        || lower.starts_with("get-") && lower.contains(" | ")
    {
        return Some("ps1");
    }
    if lower == "@echo off" {
        return Some("bat");
    }
    if s.starts_with("<?php") {
        return Some("php");
    }
    if s.starts_with("<?xml") {
        return Some("xml");
    }
    if lower.starts_with("<!doctype html") {
        return Some("html");
    }
    if s.starts_with("#include <") {
        return Some(if s.contains("std::") || s.contains("<iostream>") {
            "cpp"
        } else {
            "c"
        });
    }
    if s.starts_with("package main") && s.contains("func ") {
        return Some("go");
    }
    if s.starts_with("using System;") {
        return Some("cs");
    }
    if s.starts_with("public class ") && s.contains('{') {
        return Some("java");
    }
    if s.starts_with("use std::")
        || s.lines().take(10).any(|l| {
            let l = l.trim_start();
            (l.starts_with("fn ") || l.starts_with("pub fn ") || l.starts_with("async fn "))
                && l.contains('(')
                && l.contains('{')
        })
    {
        return Some("rs");
    }
    if (first.starts_with("def ") || first.starts_with("async def "))
        && first.contains('(')
        && first.trim_end().ends_with(':')
    {
        return Some("py");
    }
    if s.starts_with("interface ") && s.contains('{') {
        return Some("ts");
    }
    if ((s.starts_with("function ") || s.starts_with("export function ")) && first.contains('('))
        || ((s.starts_with("const ") || s.starts_with("let "))
            && first.contains(" = ")
            && (first.contains("=>") || first.ends_with(';')))
    {
        return Some("js");
    }
    if source.len() <= 8192
        && (s.starts_with("{\"") || s.starts_with("[{") || s.starts_with("{\n"))
        && serde_json::from_str::<serde_json::Value>(s).is_ok()
    {
        return Some("json");
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn visual_headings_use_reader_metrics_for_layout_and_hit_testing() {
        use iced::advanced::graphics::text::{cosmic_text as ct, font_system};
        let mut system = font_system().write().unwrap();
        let fonts = system.raw();
        let mut buffer = ct::Buffer::new(fonts, ct::Metrics::new(16., 24.));
        buffer.set_size(fonts, Some(500.), None);
        let source = ["Heading"; 7].join("\n");
        buffer.set_text(
            fonts,
            &source,
            &ct::Attrs::new(),
            ct::Shaping::Advanced,
            None,
        );
        let mut settings = Settings {
            rich: Some(Default::default()),
            blocks: None,
            markdown_size: None,
            headings: Some(std::sync::Arc::new(
                (0..6).map(|i| (i, i as u8 + 1)).collect(),
            )),
            id: 1,
            token: "txt".into(),
            dark: false,
        };
        for styled in [true, false] {
            if !styled {
                settings.headings = None;
            }
            settings.markdown_size = styled.then_some(16);
            let mut highlighter = Syntax::new(&settings);
            ct::with_editor_paragraphs(|| {
                for line in &mut buffer.lines {
                    let _ = highlighter.highlight_line(line.text());
                    line.set_attrs_list(ct::AttrsList::new(&ct::Attrs::new()));
                }
            });
            buffer.shape_until_scroll(fonts, false);
            let runs = buffer.layout_runs().collect::<Vec<_>>();
            assert_eq!(runs.len(), 7);
            for (index, run) in runs.iter().enumerate() {
                let size = if styled {
                    [32., 28., 24., 20., 16., 16., 16.][index]
                } else {
                    16.
                };
                assert_eq!(run.glyphs[0].font_size, size);
                let height = if styled && index < 6 {
                    iced::widget::text::LineHeight::default()
                        .to_absolute(iced::Pixels(size))
                        .0
                } else {
                    24.
                };
                assert_eq!(run.line_height, height);
                assert_eq!(
                    buffer.hit(0., run.line_top + height * 0.9).unwrap().line,
                    index
                );
            }
        }
    }

    #[test]
    fn strong_signatures_enable_unsaved_source() {
        assert_eq!(detect("Write-Host $name"), Some("ps1"));
        assert_eq!(detect("async def hello():\n    pass"), Some("py"));
        assert_eq!(detect("export function greet(name) {"), Some("js"));
        assert_eq!(detect("Get a coffee with me"), None);
    }
    #[test]
    fn powershell_restarts_after_multiline_edit() {
        let mut parser = Syntax::new(&Settings {
            rich: None,
            headings: None,
            blocks: None,
            markdown_size: None,
            id: 1,
            token: "ps1".into(),
            dark: true,
        });
        let comment = parser.highlight_line("<# abc").next().unwrap().1;
        assert_eq!(
            parser.highlight_line("λ $v").collect::<Vec<_>>(),
            vec![(0..5, comment)]
        );
        let spans = parser.highlight_line("#> $x").collect::<Vec<_>>();
        assert_eq!(spans[0], (0..2, comment));
        assert_eq!(spans[1].0, 3..5);
        parser.change_line(1);
        assert_eq!(parser.highlight_line("still #>").next().unwrap().1, comment);
        let string = parser.highlight_line("$s = @'").last().unwrap().1;
        assert_eq!(parser.highlight_line("$x '' #").next().unwrap().1, string);
        assert_eq!(parser.highlight_line("'@; $x").count(), 2);
        parser.change_line(0);
        assert_ne!(parser.highlight_line("$x").next().unwrap().1, comment);
    }
    #[test]
    fn long_lines_skip_styling_and_resume_at_the_next_line() {
        let mut parser = Syntax::new(&Settings {
            rich: None,
            headings: None,
            blocks: None,
            markdown_size: None,
            id: 1,
            token: "rs".into(),
            dark: false,
        });
        assert_eq!(parser.highlight_line(&"fn ".repeat(23000)).count(), 0);
        assert_eq!(parser.current_line(), 1);
        assert!(
            parser
                .highlight_line("fn main() {}")
                .any(|(r, _)| !r.is_empty())
        );
    }
    #[test]
    fn supported_syntax() {
        let sample = [
            "# Header **hello**",
            "fn main() { let x = 1; }",
            "def greet(name): return 'hi'",
            "const x = 'ok';",
            "interface User { id: number }",
            "const x = <p>Hi</p>;",
            "const x: JSX.Element = <p>Hi</p>;",
            "<p class=\"hi\">hello</p>",
            "body { color: red; }",
            r#"{"number":42}"#,
            "key = \"text\"",
            "name: true",
            "<root id=\"one\"/>",
            "[section]\nvalue=1",
            "int a = 12;",
            "class Demo { int value; };",
            "public class Test {}",
            "package main",
            "public class Test {}",
            "local n = 42",
            "<?php echo 'hi';",
            "def hello; end",
            "SELECT * FROM test;",
            "$x = 'Hello'; Write-Host $x",
            "echo \"hi\"",
            "@echo off\nREM hello",
        ];
        assert_eq!(sample.len() + 1, crate::design::LANGS.len());
        let mut failed = vec![];
        for (&(key, _), code) in crate::design::LANGS.iter().skip(1).zip(sample) {
            let mut parser = Syntax::new(&Settings {
                rich: None,
                headings: None,
                blocks: None,
                markdown_size: None,
                id: 1,
                token: key.into(),
                dark: false,
            });
            if !code.lines().any(|line| {
                parser.highlight_line(line).any(|(r, c)| {
                    !r.is_empty() && c != Ink::Syntax(super::super::design::rgb(0x202437))
                })
            }) {
                failed.push(key);
            }
        }
        assert!(failed.is_empty(), "{failed:?}");
    }
}
