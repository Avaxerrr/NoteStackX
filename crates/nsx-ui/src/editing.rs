use super::*;
use nsx_application::normalized;
impl App {
    pub(super) fn handle_edit(&mut self, msg: Msg) -> Task<Msg> {
        use Msg::*;
        match msg {
            PrettyJson => {
                self.ensure_source();
                let original = self.tab().source();
                match nsx_application::pretty_json(&original) {
                    Ok(new) => {
                        self.tab_mut().replace(&new, 0..0);
                        self.changed();
                        self.tell("JSON formatted");
                    }
                    Err(e) => self.issue(format!("Invalid JSON. {e}")),
                }
            }
            DuplicateLine => {
                self.ensure_source();
                let mut text = self.tab().source();
                let sel = self.tab().selection(&text);
                let (at, copy) = if sel.is_empty() {
                    let start = text[..sel.start].rfind('\n').map_or(0, |i| i + 1);
                    let end = text[sel.start..]
                        .find('\n')
                        .map_or(text.len(), |i| i + sel.start);
                    (end, format!("\n{}", &text[start..end]))
                } else {
                    (sel.end, text[sel].to_string())
                };
                text.insert_str(at, &copy);
                let end = at + copy.len();
                self.tab_mut().replace(&text, end..end);
                self.changed();
                return focus_editor();
            }
            Undo(redo) => {
                self.ensure_source();
                self.tab_mut().step(redo);
                self.changed();
                return focus_editor();
            }
            Edit(ed::Action::Edit(ed::Edit::Delete | ed::Edit::Backspace))
                if self.selected_picture().is_some() =>
            {
                return self.rich_action(rich::Action::RemoveSelected);
            }
            Edit(a) if self.visual.is_some() => return self.edit_visual(a),
            Edit(a) => {
                self.last_hit = None;
                if self.tab().mode == nsx_application::Mode::Preview {
                    return Task::none();
                }
                let tab = &mut self.tabs[self.active];
                let before = tab.history.revision;
                let scroll = matches!(a, ed::Action::Scroll { .. });
                if !tab.extra.is_empty()
                    && let ed::Action::Edit(ed::Edit::Paste(text)) = &a
                    && text.len().saturating_mul(tab.extra.len() + 1) > 16 * 1024 * 1024
                {
                    self.tell(
                        "Multi-cursor paste exceeds 16 MiB. Use fewer cursors or a smaller paste.",
                    );
                    return Task::none();
                }
                tab.configured_edit(a, &self.prefs);
                if before != tab.history.revision {
                    self.changed()
                } else if scroll {
                    self.last_scroll = Some(Instant::now());
                } else {
                    self.pending = true;
                }
            }
            Copy | Cut if self.visual.is_some() => {
                if let Some(text) = self
                    .visual
                    .as_ref()
                    .and_then(|v| v.tab.buffer.selection())
                    .filter(|s| !s.is_empty())
                {
                    if matches!(msg, Cut) {
                        let _ = self.edit_visual(ed::Action::Edit(ed::Edit::Delete));
                    }
                    return iced::clipboard::write(text);
                }
            }
            Copy | Cut => {
                if let Some(s) = self.tab().buffer.selection().filter(|s| !s.is_empty()) {
                    if matches!(msg, Cut) {
                        self.ensure_source();
                        self.tab_mut().edit(ed::Action::Edit(ed::Edit::Delete));
                        self.changed();
                    }
                    return iced::clipboard::write(s);
                }
            }
            Paste => {
                self.ensure_source();
                let id = self.tab().id;
                let revision = self.tab().history.revision;
                return iced::clipboard::read().map(move |v| Pasted(id, revision, v));
            }
            Pasted(id, rev, Some(v))
                if self.tab().id == id && self.tab().history.revision == rev && !v.is_empty() =>
            {
                return self.update(Edit(ed::Action::Edit(ed::Edit::Paste(Arc::new(
                    normalized(&v),
                )))));
            }
            Pasted(id, rev, _)
                if id == self.tab().id
                    && self.tab().history.revision == rev
                    && (self.tab().language == "md" || self.tab().rich.is_some()) =>
            {
                return self.picture_action(insert_picture::Action::Clipboard);
            }
            Pasted(..) => {}
            Format(action) => {
                use nsx_application::Format as F;
                let markup = !matches!(
                    action,
                    F::Sort | F::Trim | F::Upper | F::Lower | F::Unique | F::Comment
                );
                if markup && self.tab().rich.is_some() {
                    return self.rich_markup(action);
                }
                if markup {
                    if self
                        .tab()
                        .file
                        .as_ref()
                        .is_some_and(|f| self.services.language(&f.path) != "md")
                    {
                        self.prompt = Some(Prompt::Convert(action));
                        return Task::none();
                    }
                    let entering = self.tab().language != "md";
                    self.tab_mut().set_language("md".into(), true);
                    if entering {
                        self.sync_visual();
                    }
                }
                if let Some(task) = self.visual_format(action) {
                    return task;
                }
                let text = self.tab().source();
                let selection = self.tab().selection(&text);
                let (new, range) = nsx_application::format(&text, selection, action);
                self.ensure_source();
                self.tab_mut().replace(&new, range);
                self.changed();
                return focus_editor();
            }

            _ => unreachable!("unrouted message"),
        }
        Task::none()
    }
}
