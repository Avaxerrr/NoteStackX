//! Presentation tokens shared by the frame, document surface and overlays.
mod switch;
use super::*;
pub use crate::icons::{app_icon, icon, logo};
use iced::{
    Background, Border, Center, Color, Fill, Font, Padding, font,
    widget::{button, column, container, row, scrollable, space, text, text_input, tooltip},
};
pub use switch::toggle;
pub type El<'a> = Element<'a, Msg>;

pub const RESIZE_EDGE: f32 = 4.;
const SIDEBAR_RAIL: f32 = 16.;

pub fn ui_font() -> Font {
    if cfg!(windows) {
        Font::with_name("Segoe UI")
    } else {
        Font::DEFAULT
    }
}
pub fn strong() -> Font {
    Font {
        weight: font::Weight::Semibold,
        ..ui_font()
    }
}
pub fn mono() -> Font {
    if cfg!(windows) {
        Font::with_name("Consolas")
    } else {
        Font::MONOSPACE
    }
}
#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: Color,
    pub title: Color,
    pub paper: Color,
    pub ink: Color,
    pub dim: Color,
    pub line: Color,
    pub tint: Color,
    pub accent: Color,
    pub solid: Color,
    pub hover: Color,
    pub edge: Color,
    pub good: Color,
    pub danger: Color,
}
pub fn rgb(c: u32) -> Color {
    Color::from_rgb8((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

mod palette;
pub(crate) use palette::{ACCENTS, BASES, app_palette};

pub fn surface(color: Color, r: f32) -> container::Style {
    container::Style {
        background: Some(color.into()),
        border: Border::default().rounded(r),
        ..Default::default()
    }
}
pub fn card(p: Palette) -> container::Style {
    container::Style {
        border: Border::default().color(p.edge).width(1).rounded(10),
        // Tiny-skia paints a blurred shadow outside the dirty rectangle.
        // Keep popups opaque and use a border so partial repaints are stable.
        ..surface(p.paper, 10.)
    }
}
pub fn line<'a>(p: Palette) -> El<'a> {
    container(space())
        .width(Fill)
        .height(1)
        .style(move |_| surface(p.line, 0.))
        .into()
}
pub fn separator<'a>(p: Palette) -> El<'a> {
    container(space())
        .width(1)
        .height(17)
        .style(move |_| surface(p.line, 0.))
        .into()
}
pub fn gap<'a>() -> El<'a> {
    space().width(Fill).into()
}
pub fn label<'a>(s: impl Into<String>, size: u32, color: Color) -> El<'a> {
    text(s.into()).size(size).color(color).into()
}
pub fn base(p: Palette, status: button::Status, active: bool) -> button::Style {
    let bg = match status {
        button::Status::Pressed => p.tint,
        button::Status::Hovered if active => p.tint,
        button::Status::Hovered => p.hover,
        _ if active => p.tint,
        _ => Color::TRANSPARENT,
    };
    button::Style {
        background: Some(Background::Color(bg)),
        border: Border::default().rounded(6),
        text_color: if active || status == button::Status::Pressed {
            p.accent
        } else {
            p.ink
        },
        ..Default::default()
    }
}
pub fn pill<'a>(p: Palette, s: impl Into<String>, msg: Msg, active: bool) -> El<'a> {
    button(
        text(s.into())
            .size(13)
            .font(if active { strong() } else { ui_font() })
            .wrapping(text::Wrapping::None),
    )
    .padding([5, 9])
    .style(move |_, s| base(p, s, active))
    .on_press(msg)
    .into()
}
pub fn primary<'a>(p: Palette, title: &'static str, msg: Msg) -> El<'a> {
    action(p, title, msg, false)
}

fn shade(color: Color, factor: f32) -> Color {
    Color::from_rgb(color.r * factor, color.g * factor, color.b * factor)
}

fn action_color(p: Palette, destructive: bool, status: button::Status) -> Color {
    match (destructive, status) {
        (true, button::Status::Hovered) => rgb(0xa92341),
        (true, button::Status::Pressed) => rgb(0x921734),
        (true, _) => rgb(0xbd264d),
        (_, button::Status::Hovered) => shade(p.solid, 0.87),
        (_, button::Status::Pressed) => shade(p.solid, 0.74),
        _ => p.solid,
    }
}

pub fn action<'a>(p: Palette, title: &'static str, msg: Msg, destructive: bool) -> El<'a> {
    button(text(title).size(13).font(strong()))
        .padding([8, 16])
        .on_press(msg)
        .style(move |_, s| {
            let fill = action_color(p, destructive, s);
            button::Style {
                background: Some(fill.into()),
                text_color: Color::WHITE,
                ..base(p, s, false)
            }
        })
        .into()
}

pub fn tool<'a>(p: Palette, name: &str, hint: impl Into<String>, msg: Msg, active: bool) -> El<'a> {
    let b = button(container(icon(name, if active { p.accent } else { p.dim }, 17.)).center(30))
        .padding(0)
        .style(move |_, s| base(p, s, active))
        .on_press(msg);
    hinted(p, b.into(), hint)
}

pub fn hinted<'a>(p: Palette, b: El<'a>, hint: impl Into<String>) -> El<'a> {
    let hint = hint.into();
    let (description, keys) = hint.split_once("   ").unwrap_or((&hint, ""));
    let mut contents = row![text(description.to_owned()).size(12).color(p.ink)]
        .align_y(Center)
        .spacing(8);
    if !keys.is_empty() {
        contents = contents.push(keycap(p, keys));
    }
    tooltip(
        b,
        container(contents).padding([5, 8]).style(move |_| card(p)),
        tooltip::Position::FollowCursor,
    )
    .delay(Duration::from_millis(420))
    .gap(10)
    .into()
}

pub fn keycap<'a>(p: Palette, key: impl Into<String>) -> El<'a> {
    container(
        text(key.into())
            .font(ui_font())
            .size(11)
            .color(p.dim)
            .wrapping(text::Wrapping::None),
    )
    .padding([2, 5])
    .style(move |_| container::Style {
        border: Border::default().rounded(4).color(p.line).width(1),
        ..surface(p.bg, 4.)
    })
    .into()
}

pub fn field<'a>(p: Palette, placeholder: &str, value: &str) -> text_input::TextInput<'a, Msg> {
    text_input(placeholder, value)
        .size(14)
        .padding([7, 10])
        .style(move |_, status| {
            let (color, width) = match status {
                text_input::Status::Focused { .. } => (p.accent, 1.5),
                text_input::Status::Hovered => (p.dim, 1.),
                _ => (p.edge, 1.),
            };
            text_input::Style {
                background: p.paper.into(),
                border: Border::default().color(color).width(width).rounded(7),
                icon: p.accent,
                placeholder: p.dim,
                value: p.ink,
                selection: p.accent.scale_alpha(0.22),
            }
        })
}

pub fn scroll(p: Palette, theme: &Theme, status: scrollable::Status) -> scrollable::Style {
    let mut style = scrollable::default(theme, status);
    let active = matches!(
        status,
        scrollable::Status::Hovered {
            is_vertical_scrollbar_hovered: true,
            ..
        } | scrollable::Status::Dragged { .. }
    );
    style.vertical_rail.background = None;
    style.vertical_rail.scroller.background = if active {
        p.accent
    } else {
        p.dim.scale_alpha(0.55)
    }
    .into();
    style.vertical_rail.scroller.border = Border::default().rounded(5.);
    style.auto_scroll.background = p.paper.into();
    style.auto_scroll.icon = p.accent;
    style
}

pub fn section<'a>(p: Palette, title: &'static str) -> El<'a> {
    text(title).size(13).font(strong()).color(p.accent).into()
}

pub fn sidebar<'a>(
    app: &App,
    p: Palette,
    glyph: &str,
    title: &'static str,
    body: El<'a>,
) -> El<'a> {
    let nested = app.can_go_back_to_settings();
    let settings = app.panel == Some(Panel::Settings);
    let leading: El = if nested {
        tool(
            p,
            "left",
            "Back to Settings   Esc",
            Msg::BackToSettings,
            false,
        )
    } else {
        icon(glyph, p.accent, 19.)
    };
    let heading = row![
        leading,
        text(title).font(strong()).size(17).color(p.ink),
        gap(),
        tool(
            p,
            "close",
            if nested { "Close panel" } else { "Close   Esc" },
            Msg::Dismiss,
            false
        )
    ]
    .spacing(9)
    .align_y(Center);
    let scroller = scrollable(
        container(body).width(Fill).padding(
            Padding::default()
                .left(16)
                .right(SIDEBAR_RAIL + 4.)
                .top(16)
                .bottom(16),
        ),
    )
    .style(move |theme, status| {
        let mut style = scroll(p, theme, status);
        if settings {
            // Iced uses the thumb bounds for the grab offset. Inset the paint
            // only, so dragging at either edge never recenters the thumb.
            style.vertical_rail.scroller.border = Border::default().rounded(6).width(2).color(p.bg);
        }
        style
    })
    .height(Fill)
    .direction(scrollable::Direction::Vertical(
        scrollable::Scrollbar::new()
            .width(SIDEBAR_RAIL)
            .scroller_width(12),
    ));
    let scroller = scroller.id("sidebar");
    let scroller = if settings && !app.desktop.dictionary {
        scroller.on_scroll(|v| Msg::SettingsScroll(v.absolute_offset().y))
    } else {
        scroller
    };
    container(column![
        container(heading).padding([10, 14]),
        line(p),
        // Inset the whole hit target so the resize overlay cannot intercept a drag.
        container(scroller)
            .width(Fill)
            .height(Fill)
            .padding(Padding::default().right(RESIZE_EDGE + 4.))
    ])
    .width(306)
    .height(Fill)
    .style(move |_| surface(p.bg, 0.))
    .into()
}

pub const LANGS: &[(&str, &str)] = &[
    ("txt", "Plain text"),
    ("md", "Markdown"),
    ("rs", "Rust"),
    ("py", "Python"),
    ("js", "JavaScript"),
    ("ts", "TypeScript"),
    ("jsx", "JSX"),
    ("tsx", "TSX"),
    ("html", "HTML"),
    ("css", "CSS"),
    ("json", "JSON"),
    ("toml", "TOML"),
    ("yaml", "YAML"),
    ("xml", "XML"),
    ("ini", "INI"),
    ("c", "C"),
    ("cpp", "C++"),
    ("cs", "C#"),
    ("go", "Go"),
    ("java", "Java"),
    ("lua", "Lua"),
    ("php", "PHP"),
    ("rb", "Ruby"),
    ("sql", "SQL"),
    ("ps1", "PowerShell"),
    ("sh", "Shell"),
    ("bat", "Batch"),
];
pub fn lang_name(key: &str) -> &'static str {
    LANGS
        .iter()
        .find(|(ext, _)| *ext == key)
        .map_or("Plain text", |(_, name)| *name)
}

#[test]
fn interface_contrast_in_both_themes() {
    for dark in [false, true] {
        for base in 0..BASES.len() {
            for accent in 0..ACCENTS.len() {
                let p = app_palette(dark, base as u8, accent as u8);
                for surface in [p.title, p.paper, p.bg, p.tint, p.hover] {
                    for foreground in [p.ink, p.dim, p.accent, p.good, p.danger] {
                        assert!(
                            surface.relative_contrast(foreground) >= 4.5,
                            "{foreground:?} on {surface:?}"
                        );
                    }
                }
                for destructive in [false, true] {
                    for status in [
                        button::Status::Active,
                        button::Status::Hovered,
                        button::Status::Pressed,
                    ] {
                        let fill = action_color(p, destructive, status);
                        assert!(fill.relative_contrast(Color::WHITE) >= 4.5, "{fill:?}");
                    }
                }
                for surface in [p.bg, p.paper] {
                    assert!(
                        p.solid.relative_contrast(surface) >= 3.,
                        "{base} {accent} {dark}"
                    );
                }
            }
        }
    }
}
