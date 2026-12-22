use super::{App, Id, Panel, Search};
use std::borrow::Cow;

/// A zero-width hit looks identical to a caret. Remember which one was
/// actually located so the first Find includes it and the next moves on.
pub(super) struct LastHit {
    tab: Id,
    revision: u64,
    offset: usize,
    search: Search,
}

/// Match offsets only. Tab order, replacement, reload and undo all affect validity.
pub(super) struct Cache {
    search: Search,
    versions: Vec<(usize, Id, u64)>,
    page: nsx_application::SearchPage,
}

impl App {
    pub(super) fn find(&mut self, back: bool, replace: Option<bool>) {
        if self.search.query.is_empty() {
            self.last_hit = None;
            self.find_status.clear();
            self.panel = Some(Panel::Find);
            return;
        }
        self.find_status = self.run_search(back, replace).unwrap_or_else(|error| {
            self.last_hit = None;
            error
        });
        // F3 also works after closing the find panel.
        if self.panel != Some(Panel::Find) {
            self.tell(
                self.find_status
                    .lines()
                    .last()
                    .unwrap_or_default()
                    .to_owned(),
            );
        }
    }

    fn run_search(&mut self, back: bool, replace: Option<bool>) -> Result<String, String> {
        let mut source = self.tab().source();
        // Bulk edits are always confined to this tab, even during a global search.
        if replace == Some(true) {
            self.last_hit = None;
            let (new, count) = self.search.replace_all(&source, &self.replacement)?;
            if count == 0 {
                return Ok("No results in this tab".into());
            }
            self.ensure_source();
            self.tab_mut().replace(&new, 0..0);
            self.changed();
            return Ok(format!("Replaced {count} in this tab"));
        }

        let mut selection = self.tab().selection(&source);
        let mut skip_empty = selection.is_empty()
            && self.last_hit.take().is_some_and(|hit| {
                hit.tab == self.tab().id
                    && hit.revision == self.tab().history.revision
                    && hit.offset == selection.start
                    && hit.search == self.search
            });
        let mut replaced = false;
        if replace == Some(false)
            && (!selection.is_empty() || skip_empty)
            && let Some(value) =
                self.search
                    .replacement_for(&source, selection.clone(), &self.replacement)?
        {
            let end = selection.start + value.len();
            skip_empty = selection.is_empty();
            source.replace_range(selection, &value);
            selection = end..end;
            self.ensure_source();
            self.tab_mut().replace(&source, selection.clone());
            self.changed();
            replaced = true;
        }

        let versions = self
            .tabs
            .iter()
            .enumerate()
            .filter(|(i, _)| self.all_tabs || *i == self.active)
            .map(|(i, t)| (i, t.id, t.history.revision));
        let cached = self
            .search_cache
            .as_ref()
            .filter(|cache| {
                cache.search == self.search && versions.clone().eq(cache.versions.iter().copied())
            })
            .and_then(|cache| {
                cache
                    .page
                    .adjacent(self.active, &selection, back, skip_empty)
            });
        let hit = if let Some(answer) = cached {
            answer
        } else {
            let documents = self.tabs.iter().enumerate().filter_map(|(index, tab)| {
                if index == self.active {
                    Some((index, Cow::Borrowed(source.as_str())))
                } else if self.all_tabs {
                    Some((index, Cow::Owned(tab.source())))
                } else {
                    None
                }
            });
            let page = self
                .search
                .page(documents, self.active, selection, back, skip_empty)?;
            let hit = page.first(back);
            self.search_cache = Some(Cache {
                search: self.search.clone(),
                versions: versions.collect(),
                page,
            });
            hit
        };
        let Some(hit) = hit else {
            self.last_hit = None;
            return Ok(if replaced { "Replaced 1" } else { "No results" }.into());
        };

        if self.active != hit.document {
            self.active = hit.document;
            source = self.tab().source();
        }
        self.ensure_source();
        self.tab_mut().history.break_group();
        self.tab_mut()
            .locate(&source, hit.range.end, hit.range.start);
        self.last_hit = hit.range.is_empty().then(|| LastHit {
            tab: self.tab().id,
            revision: self.tab().history.revision,
            offset: hit.range.start,
            search: self.search.clone(),
        });
        self.pending = true;
        let mut status = format!("{} of {}", hit.ordinal, hit.total);
        if self.all_tabs {
            status.push_str(&format!(" · Tab {}", hit.document + 1));
        }
        Ok(status)
    }
}
