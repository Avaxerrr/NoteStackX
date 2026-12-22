//! The editor and the reader use the same Iced Markdown document theme.
//! App accents belong to interaction feedback, never to document content.
use iced::{
    Theme,
    advanced::graphics::text::cosmic_text::Metrics,
    widget::{markdown, text},
};

pub const PADDING: u16 = 24;

pub fn settings(size: u16, dark: bool) -> markdown::Settings {
    markdown::Settings::with_text_size(size as f32, style(dark))
}

pub fn style(dark: bool) -> markdown::Style {
    markdown::Style::from(if dark { Theme::Dark } else { Theme::Light })
}

pub fn metrics(
    settings: markdown::Settings,
    heading: Option<u8>,
    code: bool,
    blank: bool,
    before_heading: bool,
) -> Option<Metrics> {
    let s = settings;
    let size = match heading {
        Some(1) => s.h1_size,
        Some(2) => s.h2_size,
        Some(3) => s.h3_size,
        Some(4) => s.h4_size,
        Some(5) => s.h5_size,
        Some(6) => s.h6_size,
        _ if code => s.code_size,
        // Preserve editable blank lines as paragraph gaps. Iced adds
        // half an em of top padding before non-initial headings.
        _ if blank => {
            let extra = if before_heading {
                s.text_size.0 / 2.
            } else {
                0.
            };
            return Some(Metrics::new(s.text_size.0, s.spacing.0 + extra));
        }
        _ => return None,
    };
    Some(Metrics::new(
        size.0,
        text::LineHeight::default().to_absolute(size).0,
    ))
}
