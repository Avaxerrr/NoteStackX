use super::*;

impl App {
    pub(super) fn handle_spelling(&mut self, msg: Msg) -> Task<Msg> {
        use Msg::*;
        let from_context = matches!(msg, ContextChecked(..));
        match msg {
            Spell => {
                self.tab_mut().typing = None;
                self.panel = Some(crate::Panel::Spelling);
                return self.check();
            }
            AutoSpell => {
                self.prefs.auto_spell = !self.prefs.auto_spell;
                for tab in &mut self.tabs {
                    tab.inspected = None;
                    tab.spelling.clear();
                    tab.spelling_lines.clear();
                }
                self.pending = true;
            }
            Lang(l) => {
                self.prefs.spell_language = l;
                self.checking = None;
                self.last_edit = Instant::now();
                self.pending = true;
                for t in &mut self.tabs {
                    t.inspected = None;
                    t.spelling.clear();
                    t.spelling_lines.clear();
                }
            }
            Checked(id, rev, lang, r) | ContextChecked(id, rev, lang, r) => {
                if lang != self.prefs.spell_language {
                    return Task::none();
                }
                self.checking = None;
                // The mode or preference can change without editing the text.
                let panel = self.panel == Some(crate::Panel::Spelling);
                if !panel && !from_context && !self.prefs.auto_spell {
                    return Task::none();
                }
                if let Some(i) = self.index(id)
                    && (panel || matches!(self.tabs[i].language.as_str(), "txt" | "md"))
                    && self.tabs[i].history.revision == rev
                {
                    let t = &mut self.tabs[i];
                    t.inspected = Some(rev);
                    match r {
                        Ok(mut items) => {
                            if !self.prefs.ignored.is_empty() {
                                let known: std::collections::HashSet<_> = self
                                    .prefs
                                    .ignored
                                    .iter()
                                    .map(|s| s.to_lowercase())
                                    .collect();
                                items.retain(|v| !known.contains(&v.word.to_lowercase()));
                            }
                            if items.is_empty() {
                                t.spelling.clear();
                                t.spelling_lines.clear();
                                return self.check_context();
                            }
                            let source = t.source();
                            items.retain(|v| {
                                !v.range.is_empty()
                                    && source.get(v.range.clone()) == Some(v.word.as_str())
                            });
                            items.sort_by_key(|v| v.range.end);
                            t.spelling_lines = std::iter::once(0)
                                .chain(source.match_indices('\n').map(|(i, _)| i + 1))
                                .collect();
                            t.spelling = items;
                        }
                        // Background and context checks must never interrupt typing.
                        Err(e) if self.panel != Some(crate::Panel::Spelling) => {
                            if self.prefs.auto_spell {
                                self.prefs.auto_spell = false;
                                self.tell(format!("Live spelling paused. {e}"));
                            } else if from_context {
                                t.inspected = None;
                            }
                            return Task::none();
                        }
                        Err(e) => {
                            self.prefs.auto_spell = false;
                            self.panel = None;
                            self.issue(e);
                        }
                    }
                }
                // A different tab or revision may have been in flight at right-click.
                return self.check_context();
            }
            Pick(i) | Skip(i) | Suggestion(i, _) => {
                if let Some(s) = self.tab().spelling.get(i).cloned() {
                    let mut text = self.tab().source();
                    if text.get(s.range.clone()) != Some(&s.word) {
                        return self.check();
                    }
                    match msg {
                        Skip(_) => {
                            self.remember_word(&s.word);
                        }
                        Suggestion(_, value) => {
                            let pos = s.range.start + value.len();
                            text.replace_range(s.range, &value);
                            self.tab_mut().replace(&text, pos..pos);
                            self.changed();
                        }
                        _ => {
                            self.ensure_source();
                            self.tab_mut().locate(&text, s.range.end, s.range.start);
                        }
                    }
                }
            }

            _ => unreachable!("unrouted message"),
        }
        Task::none()
    }
}
