//! Only the current page needs editor lines. Filters and sorts work on one
//! immutable snapshot and cannot commit after an edit or a newer request.
use super::*;
use std::sync::atomic::{AtomicU64, Ordering};
pub(super) const PAGE_COLUMNS: usize = 8;

pub(super) fn record(t: &Tab, table: &Table, r: usize) -> Option<String> {
    let mut row = String::new();
    let lines = table.lines(r);
    for i in lines.clone() {
        if i != lines.start {
            row.push('\n')
        }
        t.with_line(i, |s| row.push_str(s))?;
    }
    Some(row)
}
#[derive(Clone, Debug)]
pub(crate) struct Output {
    sorted: Option<(Arc<String>, Arc<Table>)>,
    filtered: Option<Arc<Vec<usize>>>,
}
impl Grid {
    pub(crate) fn cancel_pending(&mut self) {
        if self.ticket != 0 {
            self.ticket = 0;
            self.query.clear();
            self.filtered = None;
            self.offset = 0;
        }
    }
    fn request(&mut self) -> u64 {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        self.ticket = NEXT.fetch_add(1, Ordering::Relaxed);
        self.ticket
    }
    fn after_edit(&mut self, revision: u64) {
        self.rev = revision;
        self.ticket = 0;
    }
}
impl App {
    fn grid_work(&mut self, sort: Option<bool>) -> Task<Msg> {
        let t = self.tab_mut();
        let source = t.source();
        let View::Grid(g) = &mut t.extra_view else {
            return Task::none();
        };
        let (id, rev, token) = (t.id, g.rev, g.request());
        let table = g.table.clone();
        let col = g.column;
        let query = g.query.clone();
        effects::work(
            move || {
                let sorted = if let Some(desc) = sort {
                    let next = table.sorted(&source, col, desc);
                    let index = Table::parse(&next, table.sep == '\t')?;
                    Some((Arc::new(next), Arc::new(index)))
                } else {
                    None
                };
                let (index, text) = match &sorted {
                    Some((text, index)) => (index, text.as_str()),
                    None => (&table, source.as_str()),
                };
                let filtered = (!query.is_empty()).then(|| Arc::new(index.matching(text, &query)));
                Ok(Output { sorted, filtered })
            },
            move |result| msg(Action::GridReady(id, rev, token, result)),
        )
    }
    fn change_cell(&mut self, r: usize, c: usize, value: &str) -> Result<Task<Msg>, String> {
        let t = self.tab_mut();
        let Some(g) = grid(t) else {
            return Ok(Task::none());
        };
        if r >= g.table.len() || c >= g.table.columns {
            return Ok(Task::none());
        }
        let record = record(t, &g.table, r).ok_or("Cannot read this record.")?;
        let View::Grid(g) = &mut t.extra_view else {
            unreachable!()
        };
        let Some(edit) = Arc::make_mut(&mut g.table).edit_cell(&record, r, c, value)? else {
            return Ok(Task::none());
        };
        let position = |column| ed::Position {
            line: edit.line,
            column,
        };
        t.move_caret(position(edit.columns.end), position(edit.columns.start));
        t.edit(ed::Action::Edit(ed::Edit::Paste(Arc::new(
            edit.replacement,
        ))));
        let View::Grid(g) = &mut t.extra_view else {
            unreachable!()
        };
        let refilter = g.ticket != 0 && !g.query.is_empty();
        g.after_edit(t.history.revision);
        // Keep focus on the edited record until the filter changes. Moving
        // rows while typing would redirect the next character to another cell.
        self.changed();
        Ok(if refilter {
            self.grid_work(None)
        } else {
            Task::none()
        })
    }
    pub(super) fn grid_action(&mut self, a: Action) -> Task<Msg> {
        use Action::*;
        let t = self.tab_mut();
        let View::Grid(g) = &mut t.extra_view else {
            return Task::none();
        };
        if g.rev != t.history.revision {
            return Task::none();
        }
        match a {
            Cell(id, rev, r, c, value) if t.id == id && rev == g.rev => {
                match self.change_cell(r, c, &value) {
                    Ok(task) => return task,
                    Err(e) => self.issue(e),
                }
            }
            Filter(q) => {
                g.query = q;
                g.offset = 0;
                g.ticket = 0;
                if g.query.is_empty() {
                    g.filtered = None
                } else {
                    return self.grid_work(None);
                }
            }
            Sort(desc) => return self.grid_work(Some(desc)),
            GridReady(id, rev, token, result)
                if t.id == id && rev == g.rev && token == g.ticket && token != 0 =>
            {
                g.ticket = 0;
                let result = match result {
                    Ok(r) => r,
                    Err(e) => {
                        self.issue(e);
                        return Task::none();
                    }
                };
                g.filtered = result.filtered;
                g.offset = 0;
                if let Some((next, index)) = result.sorted {
                    g.table = index;
                    t.replace(&next, 0..0);
                    let View::Grid(g) = &mut t.extra_view else {
                        unreachable!()
                    };
                    g.after_edit(t.history.revision);
                    self.changed()
                }
            }
            Page(i) => g.offset = i,
            Columns(i) if i < g.table.columns => {
                g.left = i;
                g.column = i
            }
            Column(c) if c < g.table.columns => g.column = c,
            Width(delta) => {
                let width = g.widths.entry(g.column).or_insert(170);
                *width = width.saturating_add_signed(delta).clamp(90, 450)
            }
            AddRow | AddColumn => {
                let mut next = t.source();
                let g = grid(t).unwrap();
                if matches!(a, AddRow) {
                    let trailing = next.ends_with('\n');
                    if !trailing {
                        next.push('\n')
                    }
                    next.push_str("\"\"");
                    next.extend(std::iter::repeat_n(g.table.sep, g.table.columns - 1));
                    if trailing {
                        next.push('\n')
                    }
                } else {
                    next = match g.table.append_column(&next) {
                        Ok(s) => s,
                        Err(e) => {
                            self.issue(e);
                            return Task::none();
                        }
                    };
                }
                let table = match super::Table::parse(&next, g.table.sep == '\t') {
                    Ok(t) => t,
                    Err(e) => {
                        self.issue(e);
                        return Task::none();
                    }
                };
                t.replace(&next, 0..0);
                let View::Grid(g) = &mut t.extra_view else {
                    unreachable!()
                };
                g.after_edit(t.history.revision);
                if matches!(a, AddRow) {
                    g.offset = (table.len() - 1) / 20 * 20;
                    g.query.clear();
                    g.filtered = None;
                } else {
                    g.column = table.columns - 1;
                    g.left = g.column / PAGE_COLUMNS * PAGE_COLUMNS;
                }
                let refilter = !g.query.is_empty();
                g.table = Arc::new(table);
                self.changed();
                if refilter {
                    return self.grid_work(None);
                }
            }
            _ => {}
        }
        Task::none()
    }
}
