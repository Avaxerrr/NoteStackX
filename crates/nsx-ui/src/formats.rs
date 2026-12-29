use super::*;
use crate::design::*;
use iced::{
    Center, Fill,
    widget::{button, column, container, image, mouse_area, row, scrollable, text, text_input},
};
use nsx_application::table::Table;
mod grid;

#[derive(Default)]
pub(crate) enum View {
    #[default]
    Source,
    LoadingHtml(u64),
    Html(u64, String),
    Grid(Box<Grid>),
}
pub(crate) struct Grid {
    rev: u64,
    table: Arc<Table>,
    filtered: Option<Arc<Vec<usize>>>,
    ticket: u64,
    left: usize,
    query: String,
    offset: usize,
    column: usize,
    widths: std::collections::BTreeMap<usize, u16>,
}
impl Grid {
    fn width(&self, column: usize) -> u32 {
        u32::from(self.widths.get(&column).copied().unwrap_or(170))
    }
}
#[derive(Clone, Debug)]
pub(crate) struct RenderedPage {
    pub document: Arc<dyn nsx_application::PdfDocument>,
    pub image: image::Handle,
}
impl RenderedPage {
    fn render(document: Arc<dyn nsx_application::PdfDocument>, index: u32) -> Result<Self, String> {
        let image = image::Handle::from_bytes(document.render(index)?);
        Ok(Self { document, image })
    }
}
pub(crate) struct Pdf {
    document: Arc<dyn nsx_application::PdfDocument>,
    previous: Option<(u32, image::Handle)>,
    pending: Option<(u64, u32)>,
    path: PathBuf,
    index: u32,
    count: u32,
    image: image::Handle,
    large: bool,
}
impl Pdf {
    pub(crate) fn title(&self) -> String {
        format!(
            "{} ({}/{})",
            self.path.file_name().unwrap_or_default().to_string_lossy(),
            self.index + 1,
            self.count
        )
    }
}
#[derive(Clone, Debug)]
pub(crate) enum Action {
    Source,
    Table,
    Html,
    HtmlReady(Id, u64, Result<String, String>),
    Cell(Id, u64, usize, usize, String),
    Filter(String),
    Page(usize),
    Columns(usize),
    GridReady(Id, u64, u64, Result<grid::Output, String>),
    Column(usize),
    Width(i16),
    Sort(bool),
    AddRow,
    AddColumn,
    PdfReady(u64, PathBuf, u32, Result<RenderedPage, String>),
    PdfStep(i32),
    Zoom,
    Close,
}
fn msg(a: Action) -> Msg {
    Msg::Formats(a)
}
fn extension(t: &Tab) -> String {
    t.file
        .as_ref()
        .and_then(|f| f.path.extension()?.to_str())
        .unwrap_or(&t.language)
        .to_ascii_lowercase()
}
fn grid(t: &Tab) -> Option<&Grid> {
    match &t.extra_view {
        View::Grid(g) if g.rev == t.history.revision => Some(g),
        _ => None,
    }
}
impl App {
    pub(crate) fn show_table(&mut self, tsv: bool) {
        let t = self.tab_mut();
        match Table::parse(&t.source(), tsv) {
            Ok(table) => {
                t.extra_view = View::Grid(Box::new(Grid {
                    rev: t.history.revision,
                    table: Arc::new(table),
                    filtered: None,
                    ticket: 0,
                    left: 0,
                    query: String::new(),
                    offset: 0,
                    column: 0,
                    widths: Default::default(),
                }))
            }
            Err(e) => self.issue(e),
        }
    }
    pub(crate) fn format_action(&mut self, a: Action) -> Task<Msg> {
        use Action::*;
        match a {
            Source => {
                self.tab_mut().extra_view = View::Source;
                return focus_editor();
            }
            Table => self.show_table(extension(self.tab()) == "tsv"),
            Html => {
                let t = self.tab();
                let (id, rev, source) = (t.id, t.history.revision, t.source());
                self.tab_mut().extra_view = View::LoadingHtml(rev);
                let services = self.services.clone();
                return effects::work(
                    move || services.html_preview(&source),
                    move |r| msg(HtmlReady(id, rev, r)),
                );
            }
            HtmlReady(id, rev, result) => {
                if self.tab().id == id
                    && self.tab().history.revision == rev
                    && matches!(self.tab().extra_view,View::LoadingHtml(r) if r==rev)
                {
                    match result {
                        Ok(body) => self.tab_mut().extra_view = View::Html(rev, body),
                        Err(e) => {
                            self.tab_mut().extra_view = View::Source;
                            self.issue(e)
                        }
                    }
                }
            }
            PdfReady(ticket, path, index, result) => {
                if ticket == self.desktop.pdf_request {
                    if let Some(p) = &mut self.desktop.pdf {
                        p.pending = None;
                    }
                    match result {
                        Ok(RenderedPage { document, image }) => {
                            let previous = self
                                .desktop
                                .pdf
                                .take()
                                .filter(|p| Arc::ptr_eq(&document, &p.document));
                            let large = previous.as_ref().is_some_and(|p| p.large);
                            self.desktop.pdf = Some(Pdf {
                                path,
                                index,
                                count: document.count(),
                                document,
                                image,
                                pending: None,
                                previous: previous.map(|p| (p.index, p.image)),
                                large,
                            });
                        }
                        Err(e) => self.issue(e),
                    }
                }
            }
            PdfStep(step) => {
                if let Some(pdf) = &mut self.desktop.pdf {
                    let index = pdf.index.saturating_add_signed(step);
                    if index < pdf.count && index != pdf.index {
                        if pdf.pending == Some((self.desktop.pdf_request, index)) {
                            return Task::none();
                        }
                        self.desktop.pdf_request += 1;
                        let ticket = self.desktop.pdf_request;
                        if let Some((last, image)) = &mut pdf.previous
                            && *last == index
                        {
                            std::mem::swap(&mut pdf.index, last);
                            std::mem::swap(&mut pdf.image, image);
                            pdf.pending = None;
                            return Task::none();
                        }
                        pdf.pending = Some((ticket, index));
                        let document = pdf.document.clone();
                        let path = pdf.path.clone();
                        return effects::work(
                            move || RenderedPage::render(document, index),
                            move |r| msg(Action::PdfReady(ticket, path.clone(), index, r)),
                        );
                    }
                }
            }
            Zoom => {
                if let Some(p) = &mut self.desktop.pdf {
                    p.large = !p.large
                }
            }
            Close => {
                self.desktop.pdf_request += 1;
                self.desktop.pdf = None;
                return focus_editor();
            }
            _ => return self.grid_action(a),
        }
        Task::none()
    }
    pub(crate) fn format_bar(&self, p: Palette) -> Option<El<'_>> {
        let t = self.tab();
        if self.workspace.companion.is_some() || t.rich.is_some() || t.language == "md" {
            return None;
        }
        let html = matches!(extension(t).as_str(), "htm" | "html");
        if !html && !matches!(extension(t).as_str(), "csv" | "tsv") {
            return None;
        }
        let active = grid(t).is_some()
            || matches!(t.extra_view,View::Html(rev,_) if rev==t.history.revision);
        let mut bar = row![
            pill(p, "Source", msg(Action::Source), !active),
            if html {
                pill(p, "Text preview", msg(Action::Html), active)
            } else {
                pill(p, "Table", msg(Action::Table), active)
            }
        ]
        .spacing(6)
        .align_y(Center);
        if let Some(g) = grid(t) {
            bar = bar
                .push(
                    text_input("Filter rows", &g.query)
                        .on_input(|s| msg(Action::Filter(s)))
                        .size(13)
                        .width(140),
                )
                .push(pill(p, "+ Row", msg(Action::AddRow), false))
                .push(pill(p, "+ Column", msg(Action::AddColumn), false))
                .push(pill(p, "Narrower", msg(Action::Width(-30)), false))
                .push(pill(p, "Wider", msg(Action::Width(30)), false));
        } else if html && active {
            bar = bar.push(label("Offline text only", 12, p.dim))
        }
        Some(
            container(bar)
                .padding([5, 10])
                .width(Fill)
                .style(move |_| surface(p.bg, 0.))
                .into(),
        )
    }
    pub(crate) fn format_view(&self, p: Palette) -> Option<El<'_>> {
        let t = self.tab();
        if t.rich.is_some() || t.language == "md" {
            return None;
        }
        if let View::Html(rev, body) = &t.extra_view
            && *rev == t.history.revision
        {
            return Some(
                scrollable(
                    container(
                        text(body)
                            .color(p.ink)
                            .size(u32::from(self.prefs.font_size)),
                    )
                    .padding(24)
                    .width(Fill),
                )
                .height(Fill)
                .into(),
            );
        }
        let g = grid(t)?;
        let count = g.filtered.as_ref().map_or(g.table.len(), |rows| rows.len());
        let start = g.offset.min((count - 1) / 20 * 20);
        let columns = g.left..(g.left + grid::PAGE_COLUMNS).min(g.table.columns);
        let mut head = row![container(label("#", 12, p.dim)).width(48)].spacing(3);
        for c in columns.clone() {
            head = head.push(
                button(label(format!("Column {}", c + 1), 13, p.ink))
                    .width(g.width(c))
                    .on_press(msg(Action::Column(c)))
                    .style(move |_, s| base(p, s, c == g.column)),
            );
        }
        let mut body = column![head].spacing(3);
        let (id, rev) = (t.id, g.rev);
        for index in start..(start + 20).min(count) {
            let r = g.filtered.as_ref().map_or(index, |rows| rows[index]);
            let record = grid::record(t, &g.table, r)?;
            let mut line = row![container(label((r + 1).to_string(), 12, p.dim)).width(48)]
                .align_y(Center)
                .spacing(3);
            for c in columns.clone() {
                let s = g.table.value(&record, r, c);
                let field: El = if s.contains(['\n', '\t']) || s.len() > 8192 {
                    container(label(
                        s.chars()
                            .take(70)
                            .collect::<String>()
                            .replace(['\n', '\t'], " ↵ "),
                        12,
                        p.dim,
                    ))
                    .clip(true)
                    .width(g.width(c))
                    .height(28)
                    .into()
                } else {
                    text_input("", &s)
                        .size(14)
                        .width(g.width(c))
                        .on_input(move |v| msg(Action::Cell(id, rev, r, c, v)))
                        .into()
                };
                line = line.push(field)
            }
            body = body.push(line)
        }
        let mut actions = row![
            pill(p, "‹", msg(Action::Page(start.saturating_sub(20))), false),
            label(
                format!("{}–{} of {count}", start + 1, (start + 20).min(count)),
                12,
                p.dim
            ),
            pill(
                p,
                "›",
                msg(Action::Page(if start + 20 < count {
                    start + 20
                } else {
                    start
                })),
                false
            ),
            label(
                format!("Sort col {} • fixed header", g.column + 1),
                12,
                p.dim
            ),
            pill(p, "A–Z", msg(Action::Sort(false)), false),
            pill(p, "Z–A", msg(Action::Sort(true)), false)
        ]
        .align_y(Center)
        .spacing(7);
        if g.table.columns > grid::PAGE_COLUMNS {
            actions = actions
                .push(pill(
                    p,
                    "‹",
                    msg(Action::Columns(g.left.saturating_sub(grid::PAGE_COLUMNS))),
                    false,
                ))
                .push(label(
                    format!("Cols {}–{}", columns.start + 1, columns.end),
                    12,
                    p.dim,
                ))
                .push(pill(p, "›", msg(Action::Columns(columns.end)), false));
        }
        let grid = scrollable(body)
            .direction(scrollable::Direction::Both {
                vertical: Default::default(),
                horizontal: Default::default(),
            })
            .width(Fill)
            .height(Fill);
        let hint = label(
            "Use Source for multiline cells and bulk paste. Sorting includes filtered rows.",
            12,
            p.dim,
        );
        Some(
            column![actions, grid, hint]
                .spacing(6)
                .padding(10)
                .height(Fill)
                .into(),
        )
    }

    pub(crate) fn open_pdf(&mut self, path: PathBuf) -> Task<Msg> {
        self.desktop.pdf_request += 1;
        let ticket = self.desktop.pdf_request;
        let service = self.services.clone();
        let file = path.clone();
        effects::work(
            move || RenderedPage::render(service.open_pdf(&file)?, 0),
            move |r| msg(Action::PdfReady(ticket, path.clone(), 0, r)),
        )
    }
    pub(crate) fn pdf_key(&mut self, key: keyboard::Key) -> Task<Msg> {
        use keyboard::{Key, key::Named};
        match key {
            Key::Named(Named::Escape) => self.format_action(Action::Close),
            Key::Named(Named::ArrowLeft | Named::PageUp) => self.format_action(Action::PdfStep(-1)),
            Key::Named(Named::ArrowRight | Named::PageDown) => {
                self.format_action(Action::PdfStep(1))
            }
            _ => Task::none(),
        }
    }
    pub(crate) fn pdf_view<'a>(&self, p: Palette, pdf: &'a Pdf) -> El<'a> {
        let name = pdf.path.file_name().unwrap_or_default().to_string_lossy();
        let title = mouse_area(
            container(label(name, 14, p.ink))
                .clip(true)
                .height(30)
                .width(Fill),
        )
        .on_press(Msg::Win(Win::Drag));
        let controls = row![
            title,
            pill(p, "Previous", msg(Action::PdfStep(-1)), false),
            label(format!("{} / {}", pdf.index + 1, pdf.count), 13, p.ink),
            pill(p, "Next", msg(Action::PdfStep(1)), false),
            pill(
                p,
                if pdf.large { "Fit page" } else { "Zoom in" },
                msg(Action::Zoom),
                false
            ),
            primary(p, "Close", msg(Action::Close))
        ]
        .spacing(8)
        .padding(10)
        .align_y(Center);
        let page = image(pdf.image.clone());
        let picture: El = if pdf.large {
            scrollable(page)
                .direction(scrollable::Direction::Both {
                    vertical: Default::default(),
                    horizontal: Default::default(),
                })
                .height(Fill)
                .width(Fill)
                .into()
        } else {
            page.width(Fill).height(Fill).into()
        };
        container(column![controls, picture].height(Fill))
            .style(move |_| surface(p.bg, 0.))
            .into()
    }
}
