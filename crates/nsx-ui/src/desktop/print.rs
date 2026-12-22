use super::*;
use Action::{ExitPreview, Page, Prepared, Print, Printed};
use iced::{
    Color,
    keyboard::{Key, key::Named},
    widget::{column, mouse_area, scrollable, text},
};

mod layout;
mod markdown;
mod raster;
#[cfg(test)]
mod tests;
use iced::widget::image;
use layout::{HEIGHT, Styled, WIDTH};

const PRINT_SCALE: u32 = 3;
pub(crate) struct Pages(Content);
enum Content {
    Plain(Vec<String>),
    Formatted(Styled),
}
impl std::fmt::Debug for Pages {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Pages").field("count", &self.len()).finish()
    }
}
impl Pages {
    fn len(&self) -> usize {
        match &self.0 {
            Content::Plain(rows) => rows.len(),
            Content::Formatted(d) => d.pages.len(),
        }
    }
    fn image(&self, index: usize) -> Option<image::Handle> {
        match &self.0 {
            Content::Plain(_) => None,
            Content::Formatted(doc) => Some(doc.preview(index)),
        }
    }
    fn print(&self, service: &dyn Services) -> Result<bool, String> {
        match &self.0 {
            Content::Plain(rows) => service.print(rows),
            Content::Formatted(doc) => service.print_styled(
                self.len(),
                (WIDTH * PRINT_SCALE, HEIGHT * PRINT_SCALE),
                &|index| doc.pages[index].render(PRINT_SCALE),
            ),
        }
    }
    fn note(&self) -> &'static str {
        match &self.0 {
            Content::Plain(_) => "Plain text  ·  80 columns per line",
            Content::Formatted(doc) if doc.missing => {
                "Some pictures are unavailable. Load them in Markdown preview and reopen Print preview."
            }
            Content::Formatted(_) => "Formatted pages  ·  Scaled to fit the printable area",
        }
    }
}
pub(crate) struct Preview {
    pages: Arc<Pages>,
    image: Option<image::Handle>,
    index: usize,
    name: String,
}

impl App {
    pub(in crate::desktop) fn print_action(&mut self, action: Action) -> Task<Msg> {
        match action {
            Action::Preview | Action::TextPreview => {
                if self.prompt.is_some() || self.desktop.preparing || self.desktop.printing {
                    return Task::none();
                }
                self.close_menu();
                let t = self.tab();
                let (id, rev, source, tab) = (
                    t.id,
                    t.history.revision,
                    t.source(),
                    self.prefs.tab_width as usize,
                );
                let formatted = matches!(action, Action::Preview);
                let rich = if formatted { t.rich.clone() } else { None };
                let markdown = formatted && t.language == "md";
                let pictures = t.pictures.clone();
                self.desktop.preparing = true;
                return effects::work(
                    move || {
                        let content = if let Some(rich) = rich {
                            Content::Formatted(Styled::new(&source, tab)?.rich(&source, &rich)?)
                        } else if markdown {
                            Content::Formatted(
                                Styled::new(&source, tab)?.markdown(&source, &pictures)?,
                            )
                        } else {
                            Content::Plain(nsx_application::printing::paginate(&source, tab)?)
                        };
                        Ok(Arc::new(Pages(content)))
                    },
                    move |r| Msg::Desktop(Prepared(id, rev, r)),
                );
            }
            Prepared(id, rev, result) => {
                self.desktop.preparing = false;
                if self.tab().id != id
                    || self.tab().history.revision != rev
                    || self.prompt.is_some()
                    || self.palette.is_some()
                {
                    return Task::none();
                }
                match result {
                    Ok(pages) => {
                        self.desktop.print_error = None;
                        self.desktop.preview = Some(Preview {
                            image: pages.image(0),
                            pages,
                            index: 0,
                            name: self.tab().title(),
                        });
                    }
                    Err(e) => self.issue(e),
                }
            }
            Page(delta) => {
                if let Some(doc) = &mut self.desktop.preview {
                    let index = doc
                        .index
                        .saturating_add_signed(delta)
                        .min(doc.pages.len() - 1);
                    if doc.index != index {
                        doc.image = doc.pages.image(index);
                        doc.index = index;
                    }
                    return operation::snap_to("page-preview", operation::RelativeOffset::START);
                }
            }
            Print => {
                if !self.desktop.printing
                    && let Some(doc) = &self.desktop.preview
                {
                    self.desktop.printing = true;
                    self.desktop.print_error = None;
                    let pages = doc.pages.clone();
                    let service = self.services.clone();
                    return effects::work(
                        move || pages.print(service.as_ref()),
                        |r| Msg::Desktop(Printed(r)),
                    );
                }
            }
            Printed(result) => {
                self.desktop.printing = false;
                match result {
                    Ok(true) => {
                        self.tell("Print job submitted.");
                        return self.print_action(ExitPreview);
                    }
                    Ok(false) => {}
                    Err(e) => self.desktop.print_error = Some(e),
                }
            }
            ExitPreview => {
                if !self.desktop.printing {
                    self.desktop.preview = None;
                    self.desktop.print_error = None;
                    return focus_editor();
                }
            }
            _ => unreachable!(),
        }
        Task::none()
    }
    pub(crate) fn preview_key(&mut self, key: Key, m: keyboard::Modifiers) -> Task<Msg> {
        match key.as_ref() {
            Key::Named(Named::Escape) => self.print_action(ExitPreview),
            Key::Named(Named::ArrowLeft | Named::PageUp) => self.print_action(Page(-1)),
            Key::Named(Named::ArrowRight | Named::PageDown) => self.print_action(Page(1)),
            key if matches!(
                self.shortcut(key.clone(), m),
                Some(Msg::Desktop(Action::Preview))
            ) =>
            {
                self.print_action(Print)
            }
            _ => Task::none(),
        }
    }
    pub(crate) fn print_view<'a>(&'a self, p: Palette, doc: &'a Preview) -> El<'a> {
        let heading = mouse_area(
            container(
                row![
                    logo(22.),
                    text("Print preview").size(16).font(strong()).color(p.ink),
                    text(doc.name.as_str())
                        .size(13)
                        .color(p.dim)
                        .wrapping(text::Wrapping::None)
                ]
                .align_y(Center)
                .spacing(10),
            )
            .width(Fill)
            .clip(true),
        )
        .on_press(Msg::Win(Win::Drag))
        .on_double_click(Msg::Win(Win::Max));
        let header = row![
            heading,
            tool(p, "left", "Previous page", Msg::Desktop(Page(-1)), false),
            label(
                format!("{} / {}", doc.index + 1, doc.pages.len()),
                14,
                p.ink
            ),
            tool(p, "right", "Next page", Msg::Desktop(Page(1)), false),
            primary(
                p,
                if self.desktop.printing {
                    "Printing…"
                } else {
                    "Print…"
                },
                Msg::Desktop(Print)
            ),
            pill(p, "Close", Msg::Desktop(ExitPreview), false)
        ]
        .spacing(9)
        .padding(12)
        .align_y(Center);
        let page: El = match (&doc.pages.0, &doc.image) {
            (Content::Formatted(_), Some(handle)) => image(handle.clone())
                .width(WIDTH as f32)
                .height(HEIGHT as f32)
                .into(),
            (Content::Plain(rows), _) => container(
                text(rows[doc.index].as_str())
                    .font(mono())
                    .size(13)
                    .line_height(text::LineHeight::Absolute(iced::Pixels(16.)))
                    .wrapping(text::Wrapping::None)
                    .color(Color::BLACK),
            )
            .width(684)
            .height(1024)
            .padding(32)
            .style(|_| surface(Color::WHITE, 1.))
            .into(),
            _ => unreachable!("Formatted pages have a preview image"),
        };
        let body = scrollable(container(page).padding([16, 0]).center_x(Fill))
            .height(Fill)
            .id("page-preview");
        let note = if self.desktop.printing {
            "Finish or cancel the job in the Windows print dialog before closing."
        } else {
            self.desktop
                .print_error
                .as_deref()
                .unwrap_or(doc.pages.note())
        };
        container(column![
            header,
            line(p),
            body,
            container(label(
                note,
                13,
                if self.desktop.print_error.is_some() {
                    p.danger
                } else {
                    p.dim
                }
            ))
            .padding(10)
            .center_x(Fill)
        ])
        .style(move |_| surface(p.bg, 0.))
        .into()
    }
}
