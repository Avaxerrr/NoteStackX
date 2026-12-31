use super::*;
use crate::design::*;
use iced::{
    Center, Fill,
    widget::{button, column, container, row, scrollable, text, text_input},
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
}
fn msg(a: Action) -> Msg {
    Msg::Formats(a)
}
fn kind(t: &Tab) -> nsx_application::FileKind {
    t.file
        .as_ref()
        .map(|f| nsx_application::FileKind::detect(&f.path))
        .unwrap_or_else(|| nsx_application::FileKind::extension(&t.language))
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
            Table => self.show_table(kind(self.tab()) == nsx_application::FileKind::Tsv),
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
                if let Some(i) = self.index(id)
                    && self.tabs[i].history.revision == rev
                    && matches!(self.tabs[i].extra_view,View::LoadingHtml(r) if r==rev)
                {
                    match result {
                        Ok(body) => self.tabs[i].extra_view = View::Html(rev, body),
                        Err(e) => {
                            self.tabs[i].extra_view = View::Source;
                            if self.active == i {
                                self.tell(e)
                            }
                        }
                    }
                }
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
        use nsx_application::FileKind;
        let html = match kind(t) {
            FileKind::Html => true,
            FileKind::Csv | FileKind::Tsv => false,
            _ => return None,
        };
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
}
