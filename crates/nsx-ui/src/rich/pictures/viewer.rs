//! The probe participates in Iced layout, so scrolling and clipping determine
//! which resources can load. Constructing the view never opens any files.
use super::{Action, *};
use iced::{
    Event, Length, Rectangle, Renderer,
    advanced::{Clipboard, Layout, Shell, Widget, layout, renderer, widget::Tree},
    mouse,
    widget::{column, rich_text},
};

struct Probe<'a> {
    tab: Id,
    rev: u64,
    key: &'a str,
}

impl Widget<Msg, Theme, Renderer> for Probe<'_> {
    fn size(&self) -> Size<Length> {
        Size::new(Fill, Length::Fixed(1.))
    }
    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(Size::new(limits.max().width, 1.))
    }
    fn update(
        &mut self,
        _: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        _: mouse::Cursor,
        _: &Renderer,
        _: &mut dyn Clipboard,
        shell: &mut Shell<'_, Msg>,
        viewport: &Rectangle,
    ) {
        if matches!(event, Event::Window(window::Event::RedrawRequested(_)))
            && layout.bounds().intersects(viewport)
        {
            shell.publish(Msg::Media(Action::Visible(
                self.tab,
                self.rev,
                self.key.to_owned(),
            )));
        }
    }
    fn draw(
        &self,
        _: &Tree,
        _: &mut Renderer,
        _: &Theme,
        _: &renderer::Style,
        _: Layout<'_>,
        _: mouse::Cursor,
        _: &Rectangle,
    ) {
    }
}

pub(crate) struct LocalPictures<'a>(pub(crate) &'a Tab);

impl<'a> markdown::Viewer<'a, Msg> for LocalPictures<'a> {
    fn on_link_click(url: markdown::Uri) -> Msg {
        Msg::Link(url)
    }
    fn image(
        &self,
        settings: markdown::Settings,
        url: &'a markdown::Uri,
        _: &'a str,
        alt: &markdown::Text,
    ) -> El<'a> {
        let t = self.0;
        if let Some((_, handle)) = t.pictures.iter().find(|(k, _)| k == url) {
            return image(handle.clone()).into();
        }
        let media = &t.media;
        let alt = rich_text(alt.spans(settings.style))
            .size(settings.text_size)
            .on_link_click(Msg::Link);
        let mut view = column![alt].spacing(6);
        let (id, rev) = (t.id, t.history.revision);
        if !media.hidden
            && let Some(src) = Source::parse(url, t.file.as_ref().map(|f| f.path.as_path()))
        {
            let explicit = || Msg::Media(Action::Load(id, rev, url.clone()));
            if !src.automatic() {
                if media.review.as_ref() == Some(url) {
                    let warning = if matches!(src, Source::Remote) {
                        "This website will receive your IP address and the full image request."
                    } else {
                        "This picture is outside the note’s folder."
                    };
                    let destination = match src {
                        Source::Parent(path) => path.display().to_string(),
                        _ => url.clone(),
                    };
                    view = view
                        .push(text(warning).size(13))
                        .push(text(destination).size(12).wrapping(text::Wrapping::Glyph))
                        .push(
                            row![
                                button(text("Load once").size(13))
                                    .on_press_maybe(media.pending.is_none().then(explicit)),
                                button(text("Cancel").size(13))
                                    .on_press(Msg::Media(Action::Review(id, rev, None)))
                            ]
                            .spacing(8),
                        );
                } else {
                    let label = if media.failures.contains(url) {
                        "Unavailable · Review again"
                    } else if matches!(src, Source::Remote) {
                        "Review remote picture"
                    } else {
                        "Review external picture"
                    };
                    view = view.push(
                        button(text(label).size(13)).on_press(Msg::Media(Action::Review(
                            id,
                            rev,
                            Some(url.clone()),
                        ))),
                    );
                }
            } else if media.failures.contains(url)
                || media.failures.len() >= 32
                || t.pictures.len() >= MAX_IMAGES
            {
                let label = if media.failures.contains(url) {
                    "Unavailable · Retry"
                } else {
                    "Load picture"
                };
                view = view.push(button(text(label).size(13)).on_press(explicit()));
            } else if media.pending.is_none() {
                view = view.push(Element::new(Probe {
                    tab: id,
                    rev,
                    key: url,
                }));
            }
        }
        container(view).padding(settings.spacing.0).into()
    }
}
