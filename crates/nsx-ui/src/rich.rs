//! Direct editing uses the same authoritative Iced buffer with style ranges.
use super::*;
use design::*;
use iced::{
    Center, Fill,
    widget::{button, container, row, text},
};
use nsx_application::rich::{Alignment, Face, Rich, Style};

pub(crate) mod pictures;
pub(crate) use pictures::LocalPictures;

#[derive(Clone, Copy, Debug)]
pub(super) enum Ink {
    Bold,
    Italic,
    Family(Face),
    Color(Option<u32>),
    Clear,
}
impl Ink {
    fn apply(self, current: Style, mut style: Style) -> Style {
        match self {
            Self::Bold => style.bold = !current.bold,
            Self::Italic => style.italic = !current.italic,
            Self::Family(face) => style.face = face,
            Self::Color(color) => style.color = color,
            Self::Clear => style = Style::default(),
        }
        style
    }
}
#[derive(Clone, Debug)]
pub(super) enum Action {
    New,
    Copy,
    Plain,
    Style(Ink),
    Align(Alignment),
    Embed,
    View,
    Hide,
    SelectPicture {
        tab: Id,
        revision: u64,
        index: usize,
        menu: Option<iced::Point>,
    },
    DeselectPicture,
    RemoveSelected,
    Place(usize),
    Remove(usize),
    Pictures(Id, u64, u64, Result<pictures::Pictures, String>),
}
impl App {
    pub(super) fn rich_markup(&mut self, action: Format) -> Task<Msg> {
        let ink = match action {
            Format::Bold => Ink::Bold,
            Format::Italic => Ink::Italic,
            Format::Code => Ink::Family(Face::Mono),
            _ => {
                self.tell(
                    "Use the rich toolbar for styling or create a plain text copy for Markdown.",
                );
                return Task::none();
            }
        };
        self.rich_action(Action::Style(ink))
    }
    pub(super) fn rich_action(&mut self, a: Action) -> Task<Msg> {
        use Action::*;
        if self.visual.is_some()
            && matches!(a, SelectPicture { .. } | DeselectPicture | RemoveSelected)
        {
            return self.visual_picture(a);
        }
        match a {
            New | Copy | Plain => {
                let (text, rich) = match a {
                    New => (String::new(), Some(Rich::default())),
                    Plain => (self.tab().source(), None),
                    _ if self.tab().language == "md" => {
                        let (text, styles) = import(&self.tab().source());
                        (text, Some(styles))
                    }
                    _ => (
                        self.tab().source(),
                        Some(self.tab().rich.as_deref().cloned().unwrap_or_default()),
                    ),
                };
                let fresh = matches!(a, New);
                self.add(Snapshot {
                    text,
                    rich: rich.map(Arc::new),
                    dirty: !fresh,
                    manual_language: true,
                    ..Snapshot::default()
                });
                if !fresh {
                    self.tell("Created a separate draft. The original is unchanged.");
                }
            }
            Style(ink) if self.tab().rich.is_some() => {
                let t = self.tab_mut();
                let current = t.current_style();
                let text = t.source();
                let range = t.selection(&text);
                if range.is_empty() {
                    t.typing_style = Some(ink.apply(current, current));
                } else {
                    let mut rich = t.rich.as_deref().unwrap().clone();
                    rich.change(range, |s| ink.apply(current, s));
                    t.typing_style = None;
                    t.set_rich(rich);
                    self.changed();
                }
            }
            Align(alignment) if self.tab().rich.is_some() => {
                let mut rich = self.tab().rich.as_deref().unwrap().clone();
                let cursor = self.tab().buffer.cursor();
                let anchor = cursor.selection.unwrap_or(cursor.position);
                let (first, last) = if cursor.position.line <= anchor.line {
                    (cursor.position, anchor)
                } else {
                    (anchor, cursor.position)
                };
                let end = last.line + usize::from(first.line == last.line || last.column > 0);
                if first.line == 0 && end == self.tab().buffer.line_count() {
                    rich.alignment = alignment;
                    rich.paragraphs.clear();
                } else {
                    rich.align_lines(first.line..end, alignment);
                }
                self.tab_mut().set_rich(rich);
                self.changed();
            }
            View | Embed => return self.load_pictures(matches!(a, Embed)),
            Pictures(id, rev, token, r) => {
                self.finish_pictures(id, rev, token, r);
                return Task::none();
            }
            SelectPicture {
                tab,
                revision,
                index,
                menu,
            } => {
                let t = self.tab_mut();
                if t.id != tab
                    || t.history.revision != revision
                    || !t
                        .rich
                        .as_ref()
                        .is_some_and(|r| index < r.images.len() && r.positions.contains_key(&index))
                {
                    return Task::none();
                }
                let c = t.buffer.cursor();
                if c.selection.is_some() {
                    t.move_caret(c.position, c.position);
                }
                t.media.selected = Some(index);
                if let Some(point) = menu {
                    self.menus.origin = point;
                    self.menu = Some(Menu::Context);
                }
            }
            DeselectPicture => self.tab_mut().media.selected = None,
            RemoveSelected => {
                if let Some(i) = self.tab().media.selected {
                    return self.rich_action(Remove(i));
                }
            }
            Place(i) => {
                if let Some(mut rich) = self.tab().rich.as_deref().cloned()
                    && i < rich.images.len()
                {
                    rich.positions
                        .insert(i, self.tab().buffer.cursor().position.line);
                    self.tab_mut().set_rich(rich);
                    self.changed();
                }
            }
            Remove(i) => {
                if let Some(mut rich) = self.tab().rich.as_deref().cloned()
                    && i < rich.images.len()
                {
                    rich.remove_image(i);
                    self.tab_mut().media.partial.clear();
                    if rich.images.is_empty() {
                        self.tab_mut().media.gallery = false;
                    }
                    self.tab_mut().set_rich(rich);
                    if i < self.tab().pictures.len() {
                        self.tab_mut().pictures.remove(i);
                    }
                    self.changed();
                }
            }
            Hide => self.hide_pictures(),
            _ => {}
        }
        focus_editor()
    }
    pub(super) fn rich_toolbar(&self, p: Palette) -> El<'_> {
        let t = self.tab();
        let rich = t.rich.as_ref().unwrap();
        if let Some(index) = t.media.selected {
            return container(
                row![
                    icon("image", p.accent, 17.),
                    text(format!("Picture {} of {}", index + 1, rich.images.len()))
                        .size(14)
                        .font(strong())
                        .color(p.ink),
                    separator(p),
                    pill(
                        p,
                        if t.media.gallery {
                            "Hide gallery"
                        } else {
                            "Show gallery"
                        },
                        Msg::Rich(if t.media.gallery {
                            Action::Hide
                        } else {
                            Action::View
                        }),
                        t.media.gallery
                    ),
                    gap(),
                    pill(p, "Done", Msg::Rich(Action::DeselectPicture), false),
                    action(p, "Remove picture", Msg::Rich(Action::RemoveSelected), true)
                ]
                .spacing(9)
                .align_y(Center),
            )
            .width(Fill)
            .center_y(40)
            .padding([0, 12])
            .style(move |_| surface(p.bg, 0.))
            .into();
        }
        let style = t.current_style();
        let ink = |action| Msg::Rich(Action::Style(action));
        let mut bar = row![
            label("Rich", 12, p.dim),
            tool(p, "bold", "Bold", ink(Ink::Bold), style.bold),
            tool(p, "italic", "Italic", ink(Ink::Italic), style.italic),
            separator(p),
        ]
        .spacing(3)
        .align_y(Center);
        for (face, name) in [
            (Face::Sans, "Sans"),
            (Face::Serif, "Serif"),
            (Face::Mono, "Mono"),
        ] {
            bar = bar.push(pill(p, name, ink(Ink::Family(face)), style.face == face));
        }
        bar = bar.push(separator(p));
        for c in [
            None,
            Some(0xbd4164),
            Some(0x5184de),
            Some(0x159471),
            Some(0x9c63d9),
            Some(0xc37b28),
        ] {
            bar = bar.push(
                button(text("●").size(16).color(c.map_or(p.ink, rgb)))
                    .padding([2, 5])
                    .on_press(ink(Ink::Color(c)))
                    .style(move |_, s| base(p, s, style.color == c)),
            );
        }
        if self.width >= 850. {
            bar = bar.push(pill(p, "Clear", ink(Ink::Clear), false));
        }
        bar = bar.push(separator(p));
        for (name, alignment) in [
            ("Left", Alignment::Left),
            ("Center", Alignment::Center),
            ("Right", Alignment::Right),
        ] {
            bar = bar.push(pill(
                p,
                name,
                Msg::Rich(Action::Align(alignment)),
                rich.alignment_at(t.buffer.cursor().position.line) == alignment,
            ));
        }
        bar = bar.push(gap()).push(tool(
            p,
            "image",
            "Embed picture after paragraph",
            Msg::Rich(Action::Embed),
            false,
        ));
        if !rich.images.is_empty() {
            bar = bar.push(pill(
                p,
                if self.width >= 850. {
                    format!("Pictures ({})", rich.images.len())
                } else {
                    format!("({})", rich.images.len())
                },
                Msg::Rich(if !t.media.gallery {
                    Action::View
                } else {
                    Action::Hide
                }),
                t.media.gallery,
            ));
        }
        container(bar)
            .width(Fill)
            .clip(true)
            .center_y(40)
            .padding([0, 10])
            .style(move |_| surface(p.bg, 0.))
            .into()
    }
}

// Strip only emphasis delimiters the rich format can represent. Keep
// unsupported constructs as editable source in this separate draft.
fn import(source: &str) -> (String, Rich) {
    use pulldown_cmark::{Event, Parser, Tag, TagEnd};
    let mut edits = vec![];
    for (event, r) in Parser::new(source).into_offset_iter() {
        let (start, n) = match event {
            Event::Start(Tag::Strong) => (true, 2),
            Event::End(TagEnd::Strong) => (false, 2),
            Event::Start(Tag::Emphasis) => (true, 1),
            Event::End(TagEnd::Emphasis) => (false, 1),
            _ => continue,
        };
        let at = if start { r.start } else { r.end - n };
        edits.push((at, n, start));
    }
    let mut rich = Rich::default();
    let mut text = String::new();
    let mut at = 0;
    let mut style = Style::default();
    for (i, n, start) in edits {
        if i < at || !source.is_char_boundary(i + n) {
            continue;
        }
        let len = text.len();
        text.push_str(&source[at..i]);
        if len < text.len() && style != Style::default() {
            rich.spans.push(nsx_application::rich::Span {
                start: len,
                end: text.len(),
                style,
            });
        }
        if n == 1 {
            style.italic = start;
        } else {
            style.bold = start;
        }
        at = i + n;
    }
    text.push_str(&source[at..]);
    (text, rich)
}
