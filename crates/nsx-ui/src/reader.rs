//! A reader owns one immutable document and no editor, session or recovery store.
use crate::effects::work;
mod layout;
mod view;

use crate::{design, show_error};
use iced::{
    Element, Size, Subscription, Task, event,
    keyboard::{self, Key, key::Named},
    widget::{image, operation},
    window,
};
use layout::{BASE, Layout, Zoom};
use nsx_application::{PdfDocument, Services};
use std::{collections::BTreeMap, path::PathBuf, sync::Arc};

const BAR: f32 = 54.;
const TRACK: &str = "pdf-track";
const WINDOW: Size = Size::new(980., 760.);
type Document = Arc<dyn PdfDocument>;

pub fn run_reader(services: Arc<dyn Services>, path: PathBuf) {
    crate::prepare_fonts();
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    if let Err(e) = iced::application(
        move || Reader::boot(services.clone(), path.clone()),
        Reader::update,
        Reader::view,
    )
    .title(move |reader: &Reader| match &reader.book {
        Some(book) => format!(
            "{} ({}/{}) — NoteStackX",
            name,
            book.layout.current() + 1,
            book.layout.count()
        ),
        None => format!("{name} — NoteStackX"),
    })
    .subscription(Reader::subscriptions)
    .default_font(design::ui_font())
    .window(window::Settings {
        size: WINDOW,
        min_size: Some(Size::new(680., 380.)),
        position: window::Position::Centered,
        icon: design::app_icon(),
        exit_on_close_request: false,
        ..Default::default()
    })
    .run()
    {
        show_error(&e.to_string())
    }
}

#[derive(Clone, Debug)]
enum Message {
    Opened(Result<Document, String>),
    Rendered(usize, Result<Page, String>),
    Scrolled(f32, f32),
    Resize(Size),
    Input(String),
    Jump,
    Step(i32),
    Move(f32),
    Edge(bool),
    Ctrl(bool),
    Scale(i32),
    Fit(Zoom),
    Close,
    Print,
    Printed(Result<bool, String>),
}

#[derive(Debug, Clone)]
struct Page {
    handle: image::Handle,
    ratio: f32,
}
impl Page {
    fn render(doc: &dyn PdfDocument, index: usize) -> Result<Self, String> {
        let png = doc.render(index as u32)?;
        let rgba = ::image::load_from_memory_with_format(&png, ::image::ImageFormat::Png)
            .map_err(|_| "Cannot decode this page.")?
            .into_rgba8();
        let (w, h) = rgba.dimensions();
        Ok(Self {
            handle: image::Handle::from_rgba(w, h, rgba.into_raw()),
            ratio: h as f32 / w as f32,
        })
    }
}

struct Reader {
    size: Size,
    book: Option<Book>,
    ctrl: bool,
    error: Option<String>,
}
struct Book {
    doc: Document,
    layout: Layout,
    pages: BTreeMap<usize, Result<Page, String>>,
    rendering: Option<usize>,
    input: String,
    printing: bool,
    print_error: Option<String>,
}

impl Reader {
    fn boot(services: Arc<dyn Services>, path: PathBuf) -> (Self, Task<Message>) {
        (
            Self {
                size: WINDOW,
                book: None,
                ctrl: false,
                error: None,
            },
            work(move || services.open_pdf(&path), Message::Opened),
        )
    }

    fn subscriptions(&self) -> Subscription<Message> {
        event::listen_with(|event, status, _| match event {
            iced::Event::Window(window::Event::Resized(size)) => Some(Message::Resize(size)),
            iced::Event::Window(window::Event::Unfocused) => Some(Message::Ctrl(false)),
            iced::Event::Window(window::Event::CloseRequested) => Some(Message::Close),
            iced::Event::Keyboard(keyboard::Event::ModifiersChanged(m)) => {
                Some(Message::Ctrl(m.command()))
            }
            iced::Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) => {
                match key.as_ref() {
                    Key::Named(Named::Escape) => Some(Message::Close),
                    Key::Character("w") if modifiers.command() => Some(Message::Close),
                    Key::Character("p") if modifiers.command() => Some(Message::Print),
                    Key::Character("+" | "=") if modifiers.command() => Some(Message::Scale(1)),
                    Key::Character("-") if modifiers.command() => Some(Message::Scale(-1)),
                    Key::Character("0") if modifiers.command() => Some(Message::Fit(Zoom::Width)),
                    _ if status == event::Status::Captured => None,
                    Key::Named(Named::ArrowDown) => Some(Message::Move(64.)),
                    Key::Named(Named::ArrowUp) => Some(Message::Move(-64.)),
                    Key::Named(Named::PageDown | Named::ArrowRight) => Some(Message::Step(1)),
                    Key::Named(Named::PageUp | Named::ArrowLeft) => Some(Message::Step(-1)),
                    Key::Named(Named::Home) => Some(Message::Edge(false)),
                    Key::Named(Named::End) => Some(Message::Edge(true)),
                    _ => None,
                }
            }
            _ => None,
        })
    }
    fn update(&mut self, msg: Message) -> Task<Message> {
        match &msg {
            Message::Close if !self.book.as_ref().is_some_and(|b| b.printing) => {
                return iced::exit();
            }
            Message::Ctrl(ctrl) => self.ctrl = *ctrl,
            Message::Opened(result) => match result {
                Ok(doc) if doc.count() > 0 => {
                    self.book = Some(Book {
                        layout: Layout::new(doc.count() as usize, viewport(self.size)),
                        doc: doc.clone(),
                        pages: BTreeMap::new(),
                        rendering: None,
                        input: String::new(),
                        printing: false,
                        print_error: None,
                    });
                }
                Ok(_) => self.error = Some("This PDF has no pages.".into()),
                Err(error) => self.error = Some(error.clone()),
            },
            Message::Resize(size) => self.size = *size,
            _ => {}
        }
        let Some(book) = self.book.as_mut() else {
            return Task::none();
        };
        let l = &mut book.layout;
        let mut position = false;
        let finished_page = matches!(msg, Message::Rendered(..));
        match msg {
            Message::Rendered(index, ref result) if book.rendering == Some(index) => {
                book.rendering = None;
                if l.nearby().contains(&index) {
                    if let Ok(page) = result {
                        position = l.measure(index, page.ratio)
                    }
                    book.pages.insert(index, result.clone());
                }
            }
            Message::Resize(size) => {
                l.size = viewport(size);
                l.reflow();
                position = true;
            }
            Message::Scrolled(x, y) => {
                l.scroll(x, y);
            }
            Message::Input(s) => {
                if s.len() <= 10 && s.bytes().all(|b| b.is_ascii_digit()) {
                    book.input = s;
                }
            }
            Message::Jump => {
                if let Ok(n) = book.input.parse::<usize>() {
                    let i = n.clamp(1, l.count()) - 1;
                    l.scroll(l.x, l.top(i));
                    position = true;
                }
                book.input.clear();
            }
            Message::Step(step) => {
                let index = l
                    .current()
                    .saturating_add_signed(step as isize)
                    .min(l.count() - 1);
                l.scroll(l.x, l.top(index));
                position = true;
            }
            Message::Edge(end) => {
                l.scroll(l.x, if end { l.max_y() } else { 0. });
                position = true;
            }
            Message::Move(d) => {
                l.scroll(l.x, l.y + d);
                position = true;
            }
            Message::Scale(d) => {
                let factor = l.page_width(l.current()) / BASE * 1.2_f32.powi(d);
                l.zoom_to(Zoom::Scale(factor.clamp(0.25, 4.)));
                position = true;
            }
            Message::Fit(zoom) => {
                l.zoom_to(zoom);
                position = true;
            }
            Message::Print if !book.printing => {
                book.print_error = None;
                book.printing = true;
                if book.rendering.is_none() {
                    return book.print();
                }
            }
            Message::Printed(result) => {
                book.printing = false;
                book.print_error = result.err();
            }
            _ => {}
        }
        let scroll = if position {
            operation::scroll_to(TRACK, operation::AbsoluteOffset { x: l.x, y: l.y })
        } else {
            Task::none()
        };
        if book.printing && finished_page {
            return book.print();
        }
        Task::batch([scroll, book.schedule()])
    }
}
fn viewport(size: Size) -> Size {
    Size::new(size.width.max(1.), (size.height - BAR).max(1.))
}

impl Book {
    fn print(&self) -> Task<Message> {
        let doc = self.doc.clone();
        window::oldest()
            .and_then(|id| {
                window::run(id, |window| {
                    match window.window_handle().map(|h| h.as_raw()) {
                        Ok(window::raw_window_handle::RawWindowHandle::Win32(h)) => h.hwnd.get(),
                        _ => 0,
                    }
                })
            })
            .then(move |owner| {
                let doc = doc.clone();
                work(move || doc.print(owner), Message::Printed)
            })
    }
    fn schedule(&mut self) -> Task<Message> {
        let keep = self.layout.nearby();
        self.pages.retain(|i, _| keep.contains(i));
        if self.rendering.is_some() || self.printing {
            return Task::none();
        }
        let Some(index) = self
            .layout
            .visible()
            .chain(keep)
            .find(|i| !self.pages.contains_key(i))
        else {
            return Task::none();
        };
        let doc = self.doc.clone();
        self.rendering = Some(index);
        work(
            move || Page::render(doc.as_ref(), index),
            move |r| Message::Rendered(index, r),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[derive(Debug)]
    struct Sample;
    impl PdfDocument for Sample {
        fn count(&self) -> u32 {
            200
        }
        fn render(&self, _: u32) -> Result<Vec<u8>, String> {
            Ok(tiny_skia::Pixmap::new(10, 15)
                .unwrap()
                .encode_png()
                .unwrap())
        }
    }
    #[test]
    fn rapid_jump_discards_old_render_and_reuses_neighbor() {
        let doc: Document = Arc::new(Sample);
        let mut reader = Reader {
            size: WINDOW,
            book: None,
            ctrl: false,
            error: None,
        };
        let _ = reader.update(Message::Opened(Ok(doc.clone())));
        let page = Page::render(doc.as_ref(), 0).unwrap();
        assert_eq!(reader.book.as_ref().unwrap().rendering, Some(0));
        let _ = reader.update(Message::Edge(true));
        let _ = reader.update(Message::Rendered(0, Ok(page.clone())));
        let book = reader.book.as_ref().unwrap();
        assert!(book.pages.is_empty());
        assert_eq!(book.rendering, Some(199));
        let _ = reader.update(Message::Rendered(199, Ok(page.clone())));
        assert_eq!(reader.book.as_ref().unwrap().rendering, Some(198));
        let _ = reader.update(Message::Rendered(198, Ok(page)));
        let _ = reader.update(Message::Step(-1));
        let book = reader.book.as_ref().unwrap();
        assert_eq!(book.layout.current(), 198);
        assert_eq!(book.rendering, Some(197));
        assert!(book.pages.contains_key(&199) && book.pages.contains_key(&198));
        let _ = reader.update(Message::Edge(false));
        assert!(reader.book.as_ref().unwrap().pages.is_empty());
    }
}
