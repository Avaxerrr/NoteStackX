use super::*;
impl App {
    pub(super) fn can_go_back_to_settings(&self) -> bool {
        match self.panel {
            Some(Panel::Settings) => self.desktop.dictionary || self.updates.visible,
            Some(Panel::Files) => self.files_from_settings,
            _ => false,
        }
    }

    pub fn update(&mut self, msg: Msg) -> Task<Msg> {
        let before = self.tab().id;
        let sync = (matches!(msg, Msg::Tick)
            && (self.tab().stats_dirty || self.tab().restore_scroll))
            || matches!(
                msg,
                Msg::Edit(_)
                    | Msg::Go
                    | Msg::Locate(_)
                    | Msg::Replace(_)
                    | Msg::Undo(_)
                    | Msg::Resized(_)
                    | Msg::Zoom(_)
                    | Msg::Wrap
                    | Msg::Select(_)
                    | Msg::Panel(_)
                    | Msg::Focus
                    | Msg::Dismiss
            );
        let spelling = matches!(
            msg,
            Msg::Checked(..)
                | Msg::ContextChecked(..)
                | Msg::Skip(_)
                | Msg::Lang(_)
                | Msg::AutoSpell
                | Msg::Desktop(_)
        );
        let after_layout = matches!(msg, Msg::Tick);
        let task = self.dispatch(msg);
        let task = self.resume_launches(task);
        // A pending sort must never change a hidden tab or the document
        // underneath a save or discard prompt.
        if (before != self.tab().id || self.prompt.is_some() || self.palette.is_some())
            && let Some(i) = self.index(before)
            && let formats::View::Grid(grid) = &mut self.tabs[i].extra_view
        {
            grid.cancel_pending();
        }
        self.reconcile_panes(before);
        self.sync_visual();
        if spelling && let Some(v) = &mut self.visual {
            v.spelling(&self.tabs[self.active]);
        }
        let task = Task::batch([task, self.refresh_media(after_layout)]);
        self.first_tab = self.tab_window().start;
        if self.dragging.is_some_and(|d| d.id != self.tab().id)
            || self.prompt.is_some()
            || self.palette.is_some()
        {
            self.dragging = None;
        }
        if self.prompt.is_some() {
            self.palette = None;
            self.workspace.pending = None;
        }
        if (sync || before != self.tab().id) && self.prompt.is_none() && self.linked() {
            return Task::batch([task, self.sync_source_later()]);
        }
        task
    }
    pub(super) fn dispatch(&mut self, msg: Msg) -> Task<Msg> {
        use Msg::*;
        // Worker completions must clear the in-flight slot even with a modal
        // open or while waiting for a final recovery write.
        if let Rich(action @ rich::Action::Pictures(..)) = msg {
            return self.rich_action(action);
        }
        if let Media(action) = msg {
            return self.media_action(action);
        }
        if let PreviewReady(id, revision, result) = msg {
            return self.finish_preview(id, revision, result);
        }
        if self.quitting && !matches!(msg, Persisted(_) | Storage(storage::Action::Checked(..))) {
            return Task::none();
        }
        if let Updates(action) = msg {
            return self.update_release(action);
        }
        if let Formats(action @ formats::Action::PdfReady(..)) = msg {
            return self.format_action(action);
        }
        if let Desktop(action) = msg {
            return self.desktop_action(action);
        }
        if let Key(key, m) = msg {
            if self.desktop.pdf.is_some() && self.prompt.is_none() {
                return self.pdf_key(key);
            }
            if self.desktop.preview.is_some() && self.prompt.is_none() {
                return self.preview_key(key, m);
            }
            return self.handle_key(key, m);
        }
        if self.palette.is_some() && self.prompt.is_none() {
            match msg {
                Dismiss => {
                    self.palette = None;
                    return focus_editor();
                }
                Palette(_) | Quit | Tick | Saved(..) | Loaded(..) | Persisted(..) | Storage(_)
                | Checked(..) | ContextChecked(..) | Exported(_) | Resized(_) | MenuBlur
                | Win(_) | ReleaseTab | SyncSource(_) => {}
                _ => return Task::none(),
            }
        }
        if self.prompt.is_some()
            && !matches!(
                msg,
                Confirm
                    | EditLink(_)
                    | Dismiss
                    | Discard(_)
                    | Save(_)
                    | Win(_)
                    | Tick
                    | Saved(..)
                    | Loaded(..)
                    | Persisted(_)
                    | Checked(..)
                    | ContextChecked(..)
                    | Exported(_)
                    | Storage(storage::Action::Poll | storage::Action::Checked(..))
                    | Resized(_)
            )
        {
            return Task::none();
        }
        if !matches!(
            msg,
            Menu(_)
                | Files(file_options::Action::Encoding(_) | file_options::Action::Ending(_))
                | MenuEnter(_)
                | MenuLeave(_)
                | MenuReady(..)
                | MenuInside(_)
                | MenuExpire(_)
                | Dismiss
                | Tick
                | Persisted(_)
                | Saved(..)
                | Checked(..)
                | ContextChecked(..)
                | Resized(_)
                | ReleaseTab
                | Storage(storage::Action::Poll | storage::Action::Checked(..))
                | SettingsScroll(_)
                | PreviewScrolled(..)
                | PreviewOffset(..)
                | SyncSource(_)
                | DragAt(_)
                | OverTab(_)
                | Win(_)
        ) {
            self.close_menu();
        }
        if (self.tab().mode == nsx_application::Mode::Preview
            || matches!(self.tab().extra_view,formats::View::Html(rev,_) if rev==self.tab().history.revision))
            && matches!(
                msg,
                Edit(_)
                    | Undo(_)
                    | Cut
                    | Paste
                    | Pasted(..)
                    | Format(_)
                    | PrettyJson
                    | DuplicateLine
                    | Replace(_)
                    | Suggestion(..)
            )
        {
            self.tell("Return to the editor to make changes.");
            return Task::none();
        }
        match msg {
            Formats(action) => return self.format_action(action),
            Rich(a) => return self.rich_action(a),
            Desktop(_) | Updates(_) => unreachable!(),
            Tick => return self.tick(),
            Files(action) => return self.file_action(action),
            EditorTool(action) => return self.editor_tool(action),
            PreviewOffset(id, relative, y) => {
                if self.tab().id == id && y.is_finite() {
                    // Iced also reports the initial viewport on a redraw. Do
                    // not overwrite a restored offset with that first zero.
                    if self.tab().restore_preview {
                        return self.restore_reading_position();
                    }
                    if (self.tab().preview_offset - y).abs() < f32::EPSILON {
                        return Task::none();
                    }
                    self.tab_mut().preview_offset = y.max(0.);
                    self.last_scroll = Some(Instant::now());
                    return self.pane_action(Msg::PreviewScrolled(id, relative));
                }
            }
            Visual => return self.open_visual(),
            EditLink(input) => return self.link_input(input),
            CheckTask(id, revision, at) => return self.check_task(id, revision, at),
            Picture(a) => return self.picture_action(a),
            Key(..) | Media(_) | PreviewReady(..) => unreachable!(),
            Commands | Shortcuts | Outline => return self.open_palette(msg),
            Palette(a) => return self.palette_action(a),
            Storage(a) => return self.storage_action(a),
            Recent => return self.update(Panel(crate::Panel::Files)),
            Compare | SwitchPane | Pane(..) | ActivatePane(_) | PreviewScrolled(..)
            | SyncSource(_) | Jump(..) => return self.pane_action(msg),
            AutoPairs | LineNumbers | IndentGuides | InsertSpaces | TabWidth(_)
            | ShowWhitespace | SyncScroll => {
                let p = &mut self.prefs;
                match msg {
                    LineNumbers => p.line_numbers = !p.line_numbers,
                    IndentGuides => p.indent_guides = !p.indent_guides,
                    InsertSpaces => p.insert_spaces = !p.insert_spaces,
                    AutoPairs => p.auto_pairs = !p.auto_pairs,
                    ShowWhitespace => p.show_whitespace = !p.show_whitespace,
                    SyncScroll => p.sync_scroll = !p.sync_scroll,
                    TabWidth(size) => p.tab_width = size.clamp(1, 8),
                    _ => unreachable!(),
                }
                self.pending = true;
                if matches!(msg, SyncScroll) {
                    return self.sync_source_later();
                }
            }
            Win(crate::Win::Top) => {
                self.top = !self.top;
                let level = if self.top {
                    window::Level::AlwaysOnTop
                } else {
                    window::Level::Normal
                };
                return window::oldest().and_then(move |id| window::set_level(id, level));
            }
            Win(action) => return Self::window(action),
            Quit if self.desktop.printing => {
                // Keep the driver worker and its native dialog alive until
                // the user finishes the job or cancels from that dialog.
                return Task::none();
            }
            Quit => return self.quit(),
            Persisted(result) => {
                self.persisting = false;
                self.recovery_error = result.is_err();
                if let Err(e) = result {
                    self.quitting = false;
                    self.pending = false;
                    self.issue(format!("Draft recovery could not be saved. Keep this window open or save your notes manually. {e}"));
                } else if self.quitting {
                    return if self.pending {
                        self.persist()
                    } else {
                        iced::exit()
                    };
                }
                return Task::none();
            }
            Open => return effects::open(),
            Paths(paths) => {
                return Task::batch(
                    paths
                        .into_iter()
                        .map(|p| self.read(p, None))
                        .collect::<Vec<_>>(),
                );
            }
            Loaded(p, r, id) => return self.loaded(p, r, id),
            Reload(id) => {
                if self.saving == Some(id) {
                    self.tell("Wait for the save to finish");
                    return Task::none();
                }
                if self.tab().file.is_some() {
                    self.prompt = Some(Prompt::Reload(id));
                } else {
                    self.tell("Save this document first");
                }
            }
            SaveNsxd => return self.save(true, true),
            Save(copy) => {
                if let Some(Prompt::Close(id)) = self.prompt.as_ref() {
                    if self.saving.is_some() {
                        self.tell("Wait for the other save to finish");
                        return Task::none();
                    }
                    let Some(index) = self.index(*id) else {
                        self.prompt = None;
                        return Task::none();
                    };
                    self.active = index;
                    self.close_after = Some(*id);
                    self.prompt = None;
                } else if self.prompt.is_some() {
                    return Task::none();
                }
                return self.save(copy, false);
            }
            Saved(id, rev, r) => {
                let ok = matches!(r, Ok(Some(_)));
                let task = self.saved(id, rev, r);
                return Task::batch([task, self.picture_after_save(id, rev, ok)]);
            }
            Export => return self.export(false),
            ExportWord => return self.export(true),
            Exported(r) => match r {
                Ok(true) => self.tell("Exported a copy"),
                Ok(false) => {}
                Err(e) => self.issue(e),
            },
            StartDrag(_) | OverTab(_) | DragAt(_) | ReleaseTab | New(_) | Select(_)
            | NextTab(_) | Close(_) | Discard(_) | Pin | Shift(_) | Duplicate | Reopen
            | ReopenAt(_) => {
                return self.handle_tabs(msg);
            }
            Menu(_)
            | MenuEnter(_)
            | MenuLeave(_)
            | MenuReady(..)
            | MenuInside(_)
            | MenuExpire(_)
            | MenuBlur
            | RightClick { .. } => return self.handle_menu(msg),
            SettingsScroll(_) if self.desktop.dictionary || self.updates.visible => {}
            SettingsScroll(y) => {
                if self.panel == Some(crate::Panel::Settings) && y.is_finite() {
                    self.settings_scroll = y.max(0.);
                }
            }
            BackToSettings => {
                if self.can_go_back_to_settings() {
                    self.desktop.dictionary = false;
                    self.updates.visible = false;
                    self.files_from_settings = false;
                    self.panel = Some(crate::Panel::Settings);
                    return operation::scroll_to(
                        "sidebar",
                        operation::AbsoluteOffset {
                            x: 0.,
                            y: self.settings_scroll,
                        },
                    );
                }
            }
            Panel(p) => {
                self.desktop.dictionary = false;
                self.updates.visible = false;
                let previous = self.panel;
                if previous == Some(p)
                    && matches!(
                        p,
                        crate::Panel::Files | crate::Panel::Settings | crate::Panel::Spelling
                    )
                {
                    self.panel = None;
                    self.files_from_settings = false;
                    return focus_editor();
                }
                if p == crate::Panel::Spelling {
                    return self.handle_spelling(Spell);
                }
                self.panel = Some(p);
                if matches!(p, crate::Panel::Files | crate::Panel::Settings) {
                    self.files_from_settings =
                        p == crate::Panel::Files && previous == Some(crate::Panel::Settings);
                    if p == crate::Panel::Settings {
                        self.settings_scroll = 0.;
                    }
                    return operation::snap_to("sidebar", operation::RelativeOffset::START);
                }
                if p == crate::Panel::Find {
                    self.last_hit = None;
                    if let Some(sel) = self
                        .tab()
                        .buffer
                        .selection()
                        .filter(|s| !s.is_empty() && !s.contains('\n'))
                    {
                        self.search.query = sel;
                    }
                    self.find_status.clear();
                    return operation::focus("search");
                }
                if p == crate::Panel::Go {
                    self.goto.clear();
                    return operation::focus("goto");
                }
            }
            Dismiss => {
                self.menus.cancel_hover();
                if self.prompt.take().is_none() {
                    if self.menu.is_some() {
                        self.close_menu();
                    } else if self.can_go_back_to_settings() {
                        self.desktop.dictionary = false;
                        self.updates.visible = false;
                        self.files_from_settings = false;
                        self.panel = None;
                    } else if !self.tab().extra.is_empty() {
                        self.tab_mut().extra.clear();
                    } else if self.panel.take().is_none() {
                        self.focus = false;
                    }
                }
                return focus_editor();
            }
            Confirm => match self.prompt.take() {
                Some(Prompt::Link(form)) => return self.apply_link(form, false),
                Some(Prompt::Convert(f)) => {
                    let mut s = self.tab().snapshot();
                    s.file = None;
                    s.language = "md".into();
                    s.manual_language = true;
                    s.pinned = false;
                    s.dirty = true;
                    self.add(s);
                    return self.update(Format(f));
                }
                Some(Prompt::Reload(id)) => {
                    if let Some(i) = self.index(id)
                        && let Some(file) = &self.tabs[i].file
                    {
                        let path = file.path.clone();
                        return self.read(path, Some(id));
                    }
                }
                Some(Prompt::Clear) => {
                    if self.persisting || self.saving.is_some() {
                        self.tell("Save in progress. Try again in a moment.");
                    } else {
                        match self.services.clear() {
                            Ok(()) => {
                                self.storage.clear();
                                self.private = true;
                                self.file_options = Default::default();
                                self.prefs.autosave = false;
                                self.prefs.protect_recovery = false;
                                self.closed.clear();
                                self.tell("Session cleared. Private until restart");
                            }
                            Err(e) => self.issue(e),
                        }
                    }
                }
                Some(Prompt::LeavePrivate) => return iced::exit(),
                _ => return focus_editor(),
            },
            Clear => self.prompt = Some(Prompt::Clear),
            PrettyJson | DuplicateLine | Undo(_) | Edit(_) | Copy | Cut | Paste | Pasted(..)
            | Format(_) => return self.handle_edit(msg),
            Mode(_) | Language(_) if self.tab().rich.is_some() => {
                self.tell("Use Format → Plain text copy to change modes.")
            }
            Mode(m) => {
                // The three optional views are toggles. Selecting the active
                // one returns to the normal, directly editable document.
                if self.tab().language == "md"
                    && self.visual.is_none()
                    && self.tab().mode == m
                    && self.workspace.companion.is_none()
                {
                    return self.open_visual();
                }
                self.visual = None;
                self.workspace.companion = None;
                if m != nsx_application::Mode::Source && self.tab().language != "md" {
                    self.tab_mut().set_language("md".into(), true);
                }
                self.tab_mut().show_source = m == nsx_application::Mode::Source;
                self.tab_mut().mode = m;
                self.tab_mut().restore_preview =
                    m != nsx_application::Mode::Source && !self.linked();
                self.tab_mut().refresh();
                self.pending = true;
                return Task::batch([focus_editor(), self.sync_source_later()]);
            }
            Language(lang) => {
                self.tab_mut().show_source = false;
                self.visual = None;
                let language = if lang == "auto" {
                    self.tab()
                        .file
                        .as_ref()
                        .map(|f| self.services.language(&f.path))
                        .unwrap_or_else(|| "txt".to_owned())
                } else {
                    lang.into()
                };
                let t = self.tab_mut();
                t.set_language(language, lang != "auto");
                t.refresh();
                self.pending = true;
            }
            Dark => {
                self.prefs.follow_system = false;
                self.prefs.dark = !self.prefs.dark;
                self.pending = true;
            }
            Wrap => {
                self.prefs.wrap = !self.prefs.wrap;
                self.pending = true;
            }
            Mono => {
                self.prefs.mono = !self.prefs.mono;
                self.pending = true;
            }
            Zoom(delta) => {
                self.prefs.font_size = if delta == 0 {
                    16
                } else {
                    (self.prefs.font_size as i16 + delta).clamp(10, 40) as u16
                };
                self.pending = true;
            }
            Focus => {
                self.focus = !self.focus;
                self.panel = None;
            }
            Find(s) => {
                self.last_hit = None;
                self.search.query = s;
                self.find_status.clear();
            }
            Replacement(s) => self.replacement = s,
            MatchCase | Whole | Regex => {
                let option = match msg {
                    MatchCase => &mut self.search.case_sensitive,
                    Whole => &mut self.search.whole_word,
                    _ => &mut self.search.regex,
                };
                *option = !*option;
                self.find_status.clear();
                self.last_hit = None;
            }
            Locate(back) => self.find(back, None),
            Replace(all) => self.find(false, Some(all)),
            Goto(v) => self.goto = v,
            Go => {
                if let Ok(n) = self.goto.parse::<usize>()
                    && n > 0
                    && n <= self.tab().buffer.line_count()
                {
                    self.ensure_source();
                    let p = ed::Position {
                        line: n - 1,
                        column: 0,
                    };
                    self.tab_mut().move_caret(p, p);
                    self.pending = true;
                    return self.update(Dismiss);
                } else {
                    self.tell("Enter a line number in this document");
                }
            }
            Spell | AutoSpell | Lang(_) | Checked(..) | ContextChecked(..) | Pick(_) | Skip(_)
            | Suggestion(..) => {
                return self.handle_spelling(msg);
            }
            Link(url) => {
                self.tell("Link copied");
                return iced::clipboard::write(url);
            }
            Resized(size) => {
                self.width = size.width;
                self.height = size.height
            }
            AllTabs => {
                self.all_tabs = !self.all_tabs;
                self.find_status.clear();
                self.last_hit = None;
            }
            SetDark(dark) => {
                self.prefs.follow_system = false;
                self.prefs.dark = dark;
                self.pending = true;
            }
        }
        Task::none()
    }
    pub(super) fn ensure_source(&mut self) {
        if self.tab().mode == Mode::Preview {
            self.tab_mut().mode = Mode::Split;
        }
    }
    pub(super) fn changed(&mut self) {
        self.pending = true;
        self.last_edit = Instant::now();
        self.queue_autosave();
        self.find_status.clear();
    }
}
