use super::*;
use rfd::FileDialog;
use std::path::Path;
pub fn work<T: Send + 'static, M: Send + 'static>(
    job: impl FnOnce() -> Result<T, String> + Send + 'static,
    done: impl Fn(Result<T, String>) -> M + Send + 'static,
) -> Task<M> {
    Task::perform(
        async move {
            tokio::task::spawn_blocking(job)
                .await
                .map_err(|e| e.to_string())
                .and_then(|x| x)
        },
        done,
    )
}

fn picker(open: bool) -> FileDialog {
    use nsx_application::file_types::{EDITABLE, OPEN_ONLY};
    let mut dialog = FileDialog::new().add_filter("All files", &["*"]);
    for filter in EDITABLE.iter().chain(OPEN_ONLY.iter().filter(|_| open)) {
        let extensions = filter
            .formats
            .iter()
            .map(|&(ext, _)| ext)
            .collect::<Vec<_>>();
        dialog = dialog.add_filter(filter.label, &extensions);
    }
    dialog
}
pub fn open() -> Task<Msg> {
    work(
        || Ok(picker(true).pick_files().unwrap_or_default()),
        |res| Msg::Paths(res.unwrap_or_default()),
    )
}
fn suggest(tab: &Tab, native: bool) -> String {
    let name = if tab.file.is_some() {
        tab.title()
    } else {
        format!("{}.{}", tab.title(), tab.language)
    };
    if native
        || Path::new(&name)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("nsxd"))
    {
        Path::new(&name)
            .with_extension("nsx")
            .to_string_lossy()
            .into_owned()
    } else {
        name
    }
}
#[cfg(test)]
#[test]
fn native_save_suggests_nsx_without_renaming_open_files() {
    let mut tab = Tab::from(1, Snapshot::default());
    assert!(suggest(&tab, true).ends_with(".nsx"));
    for (name, expected) in [
        ("notes.2025.NSXD", "notes.2025.nsx"),
        ("notes.2025.md", "notes.2025.md"),
        ("notes.2025.nsx", "notes.2025.nsx"),
    ] {
        tab.file = Some(FileInfo {
            path: name.into(),
            encoding: "UTF-8".into(),
            crlf: false,
            stamp: String::new(),
        });
        assert_eq!(suggest(&tab, false), expected);
        assert_eq!(suggest(&tab, true), "notes.2025.nsx");
        assert_eq!(tab.title(), name);
    }
}
fn same(a: &Path, b: &Path) -> bool {
    a == b || matches!((a.canonicalize(),b.canonicalize()),(Ok(x),Ok(y)) if x==y)
}
impl App {
    pub fn read(&mut self, path: PathBuf, reload: Option<Id>) -> Task<Msg> {
        if reload.is_none()
            && let Some(t) = self
                .tabs
                .iter()
                .find(|t| t.file.as_ref().is_some_and(|f| same(&f.path, &path)))
        {
            return self.update(Msg::Select(t.id));
        }
        let path = std::path::absolute(&path).unwrap_or(path);
        if nsx_application::FileKind::detect(&path) == nsx_application::FileKind::Pdf {
            let service = self.services.clone();
            return work(move || service.launch_reader(&path), Msg::ReaderLaunched);
        }
        let service = self.services.clone();
        let file = path.clone();
        let reload =
            reload.and_then(|id| self.index(id).map(|i| (id, self.tabs[i].history.revision)));
        work(
            move || service.load(&file),
            move |r| Msg::Loaded(path.clone(), r, reload),
        )
    }
    pub fn loaded(
        &mut self,
        path: PathBuf,
        r: Result<Loaded, String>,
        reload: Option<(Id, u64)>,
    ) -> Task<Msg> {
        match r {
            Err(e) => self.issue(format!("Could not open {}. {e}", path.display())),
            Ok(loaded) => {
                let import = nsx_application::ImportKind::detect(&path);
                let sheet = import == Some(nsx_application::ImportKind::Xlsx);
                let s = Snapshot {
                    language: if sheet {
                        "tsv".into()
                    } else {
                        self.services.language(&path)
                    },
                    text: loaded.text,
                    rich: loaded.rich,
                    file: import.is_none().then_some(loaded.file),
                    dirty: import.is_some(),
                    ..Snapshot::default()
                };
                if let Some((id, rev)) = reload {
                    if let Some(i) = self.index(id) {
                        if self.tabs[i].history.revision != rev
                            || self.saving == Some(id)
                            || self.tabs[i].file.as_ref().is_none_or(|f| f.path != path)
                        {
                            self.tell("Document changed during reload. Kept your edits.");
                            return Task::none();
                        }
                        self.serial += 1;
                        self.tabs[i] = Tab::from(
                            self.serial,
                            Snapshot {
                                pinned: self.tabs[i].pinned,
                                manual_language: self.tabs[i].manual_language,
                                language: if self.tabs[i].manual_language {
                                    self.tabs[i].language.clone()
                                } else {
                                    s.language
                                },
                                ..s
                            },
                        );
                    }
                } else if let Some(i) = self
                    .tabs
                    .iter()
                    .position(|t| t.file.as_ref().is_some_and(|f| same(&f.path, &path)))
                {
                    self.active = i;
                } else {
                    let blank = self.tabs.len() == 1
                        && self.tab().file.is_none()
                        && !self.tab().history.dirty()
                        && !self.tab().pinned
                        && self.tab().buffer.is_empty();
                    if blank {
                        self.tabs.clear();
                    }
                    self.add(s);
                }
                if import.is_some() {
                    self.tab_mut().import_name = path
                        .file_stem()
                        .map(|s| format!("{} (copy)", s.to_string_lossy()));
                }
                if sheet {
                    self.show_table(true);
                    self.tell(
                        "Imported the first visible sheet as TSV. Only stored values are shown.",
                    );
                } else if import.is_some() {
                    self.tell(
                        "Imported an editable copy. Some formatting and objects may be missing.",
                    );
                }
                self.record_path(&path);
                self.pending = true;
            }
        }
        focus_editor()
    }
    pub fn save(&mut self, as_copy: bool, native: bool) -> Task<Msg> {
        self.save_tab(self.active, as_copy, native, None)
    }
    pub(super) fn save_tab(
        &mut self,
        index: usize,
        as_copy: bool,
        native: bool,
        conversion: Option<file_options::Conversion>,
    ) -> Task<Msg> {
        if self.saving.is_some() {
            self.tell("A save is already in progress");
            return Task::none();
        }
        let tab = &self.tabs[index];
        let id = tab.id;
        let rev = tab.history.revision;
        let rich = tab.rich.clone();
        let native = native || (rich.is_some() && (as_copy || tab.file.is_none()));
        let name = suggest(tab, native);
        let source = tab.source();
        let prior = tab.file.clone();
        let all: Vec<_> = self
            .tabs
            .iter()
            .filter(|t| t.id != id)
            .filter_map(|t| t.file.as_ref().map(|f| f.path.clone()))
            .collect();
        let service = self.services.clone();
        self.file_options.cancel_queued(id);
        self.prepare_save(index, &source);
        self.saving = Some(id);
        self.tabs[index].history.break_group();
        work(
            move || {
                let path = match &prior {
                    Some(f) if !as_copy => f.path.clone(),
                    _ => match (if native {
                        FileDialog::new().add_filter("NoteStackX document", &["nsx"])
                    } else {
                        picker(false)
                    })
                    .set_file_name(name)
                    .save_file()
                    {
                        Some(path) => path,
                        None => return Ok(None),
                    },
                };
                if native
                    && !path
                        .extension()
                        .is_some_and(|e| e.eq_ignore_ascii_case("nsx"))
                {
                    return Err("Choose a .nsx filename.".into());
                }
                if all.iter().any(|p| same(p, &path)) {
                    return Err("That file is already open in another tab.".into());
                }
                let previous = prior.as_ref().filter(|p| same(&p.path, &path));
                if let Some(styles) = rich {
                    return service
                        .save_rich(&path, &source, &styles, previous)
                        .map(Some);
                }
                if let Some(c) = conversion {
                    return service
                        .save_as_text(&path, &source, previous, c.encoding, c.crlf)
                        .map(Some);
                }
                service.save(&path, &source, previous).map(Some)
            },
            move |result| Msg::Saved(id, rev, result),
        )
    }
    pub fn saved(&mut self, id: Id, rev: u64, r: Result<Option<FileInfo>, String>) -> Task<Msg> {
        self.saving = None;
        let automatic = self
            .file_options
            .finish_save(id, r.is_err(), matches!(&r, Ok(Some(_))));
        let after = self.close_after.take() == Some(id);
        match r {
            Ok(Some(info)) => {
                if let Some(i) = self.index(id) {
                    self.record_save(&info.path);
                    let t = &mut self.tabs[i];
                    t.import_name = None;
                    if t.file.as_ref().is_none_or(|f| f.path != info.path) {
                        t.extra_view = crate::formats::View::Source;
                    }
                    t.history.mark_saved(rev);
                    if !t.manual_language {
                        t.set_language(self.services.language(&info.path), false);
                    }
                    if t.language != "md" {
                        t.mode = Mode::Source;
                    }
                    t.file = Some(info);
                    let dirty = t.history.dirty();
                    if after && !dirty {
                        self.remove(id);
                    }
                    self.pending = true;
                    if !automatic {
                        self.tell(if dirty {
                            "Saved. Newer changes are still open"
                        } else {
                            "Saved"
                        });
                    }
                }
            }
            Err(e) => self.issue(e),
            _ => {}
        }
        self.storage.cancel_save();
        if self.file_options.take_deferred_close() && self.prompt.is_none() {
            return self.quit();
        }
        if automatic {
            Task::none()
        } else {
            focus_editor()
        }
    }
    pub fn export(&self, word: bool) -> Task<Msg> {
        let rich = self.tab().rich.clone();
        let source = self.tab().source();
        let name = Path::new(&self.tab().title())
            .with_extension(if word { "docx" } else { "html" })
            .to_string_lossy()
            .into_owned();
        let service = self.services.clone();
        let all: Vec<_> = self
            .tabs
            .iter()
            .filter_map(|t| t.file.as_ref().map(|f| f.path.clone()))
            .collect();
        work(
            move || {
                let dialog = if word {
                    FileDialog::new()
                        .set_title("Export a new Word copy • Basic formatting only")
                        .add_filter("Word document", &["docx"])
                } else {
                    FileDialog::new().add_filter("Web page", &["html"])
                };
                let Some(path) = dialog.set_file_name(name).save_file() else {
                    return Ok(false);
                };
                if all.iter().any(|p| same(p, &path)) {
                    return Err(
                        "Export to a different file from the documents currently open.".into(),
                    );
                }
                if word {
                    service.export_docx(&path, &source, rich.as_deref())?;
                } else if let Some(styles) = rich {
                    service.export_rich(&path, &source, &styles)?;
                } else {
                    service.export(&path, &source)?;
                }
                Ok(true)
            },
            Msg::Exported,
        )
    }
    pub fn persist(&mut self) -> Task<Msg> {
        if self.private || self.persisting {
            return Task::none();
        }
        let mut s = Session {
            version: 1,
            tabs: self.tabs.iter().map(Tab::snapshot).collect(),
            active: self.active,
            prefs: self.prefs.clone(),
            archive: self.storage.archive.clone(),
        };
        s.version = s.required_version();
        self.persisting = true;
        self.pending = false;
        self.last_flush = Instant::now();
        self.last_scroll = None;
        let service = self.services.clone();
        work(
            move || {
                service.persist_session(
                    &serde_json::to_string(&s).map_err(|e| e.to_string())?,
                    s.prefs.protect_recovery,
                )
            },
            Msg::Persisted,
        )
    }
    pub fn quit(&mut self) -> Task<Msg> {
        if self.updates.applying() {
            self.tell("Finishing the app update…");
            return Task::none();
        }
        if self.saving.is_some() {
            if self.file_options.wait_on_autosave() {
                self.tell("Finishing autosave before closing…");
            } else {
                self.tell("Finish saving before closing");
            }
            return Task::none();
        }
        if self.private {
            if self.tabs.iter().any(|t| t.history.dirty()) {
                self.prompt = Some(Prompt::LeavePrivate);
                return Task::none();
            }
            return iced::exit();
        }
        self.quitting = true;
        self.pending = true;
        self.persist()
    }
    fn needs_prose_check(&self) -> bool {
        let t = self.tab();
        self.checking.is_none()
            && matches!(t.language.as_str(), "txt" | "md")
            && t.inspected != Some(t.history.revision)
            && t.chars < 300_000
    }
    pub fn check_context(&mut self) -> Task<Msg> {
        if self.menu == Some(Menu::Context) && self.needs_prose_check() {
            self.spell_request(true)
        } else {
            Task::none()
        }
    }
    pub fn check(&mut self) -> Task<Msg> {
        self.spell_request(false)
    }
    fn spell_request(&mut self, context: bool) -> Task<Msg> {
        if self.checking.is_some() {
            return Task::none();
        }
        let t = self.tab();
        let id = t.id;
        let rev = t.history.revision;
        let text = t.source();
        let lang = self.prefs.spell_language.clone();
        let requested = lang.clone();
        self.checking = Some(id);
        let service = self.services.clone();
        work(
            move || service.check(&text, &lang),
            move |r| {
                if context {
                    Msg::ContextChecked(id, rev, requested.clone(), r)
                } else {
                    Msg::Checked(id, rev, requested.clone(), r)
                }
            },
        )
    }
    pub fn needs_tick(&self) -> bool {
        let t = self.tab();
        self.updates.downloading()
            || t.media.check_viewport
            || self.notice.is_some()
            || self.autosave_pending()
            || t.stats_dirty
            || t.restore_scroll && t.mode != Mode::Preview
            || t.restore_preview && t.mode != Mode::Source
            || ((self.pending || self.last_scroll.is_some()) && !self.persisting && !self.private)
            || ((self.prefs.auto_spell || self.panel == Some(Panel::Spelling))
                && self.needs_prose_check())
    }
    pub fn tick(&mut self) -> Task<Msg> {
        let t = self.tab_mut();
        if t.restore_scroll && t.mode != Mode::Preview {
            t.restore_scroll = false;
            t.buffer.perform(ed::Action::Scroll {
                lines: t.scroll.min(t.buffer.line_count() as i32),
            });
        }
        let preview_position = self.restore_reading_position();
        if self
            .notice
            .as_ref()
            .is_some_and(|(at, _)| at.elapsed().as_secs() >= 4)
        {
            self.notice = None;
        }
        let preview = self.refresh_after_edit();
        Task::batch([
            preview_position,
            preview,
            self.tick_services(),
            self.run_autosave(),
        ])
    }

    fn refresh_after_edit(&mut self) -> Task<Msg> {
        let t = self.tab();
        if !t.stats_dirty || (t.mode != Mode::Source && self.previewing.is_some()) {
            return Task::none();
        }
        if t.mode == Mode::Source {
            self.tab_mut().refresh_source_counts();
            return Task::none();
        }
        let text = t.source();
        if text.len() < 32 * 1024 {
            self.tab_mut().refresh_text(&text);
            return Task::none();
        }
        let (id, revision) = (t.id, t.history.revision);
        self.tab_mut().refresh_stats(&text);
        self.previewing = Some((id, revision));
        work(
            move || Ok(iced::widget::markdown::parse(&text).collect()),
            move |result| Msg::PreviewReady(id, revision, result),
        )
    }

    pub(super) fn finish_preview(
        &mut self,
        id: Id,
        revision: u64,
        result: Result<Vec<iced::widget::markdown::Item>, String>,
    ) -> Task<Msg> {
        if self.previewing != Some((id, revision)) {
            return Task::none();
        }
        self.previewing = None;
        if let Some(i) = self.index(id)
            && self.tabs[i].history.revision == revision
            && self.tabs[i].mode != Mode::Source
        {
            match result {
                Ok(items) => self.tabs[i].preview = items,
                Err(_) => self.tell("Preview could not refresh. Your source is unchanged."),
            }
            if self.active == i && self.linked() && self.prompt.is_none() && !self.quitting {
                return self.sync_source_later();
            }
        }
        Task::none()
    }

    fn tick_services(&mut self) -> Task<Msg> {
        // A wheel gesture can otherwise rewrite every tab once per second.
        // Text edits, explicit changes and the final close never wait for it.
        let scroll_due = self.last_scroll.is_some_and(|at| {
            at.elapsed() >= Duration::from_millis(950)
                || self.last_flush.elapsed() >= Duration::from_secs(10)
        });
        if (self.pending || scroll_due)
            && !self.persisting
            && !self.private
            && self.last_flush.elapsed().as_millis() > 950
        {
            return self.persist();
        }
        if (self.prefs.auto_spell || self.panel == Some(Panel::Spelling))
            && self.needs_prose_check()
            && self.last_edit.elapsed().as_millis() > 680
        {
            return self.check();
        }
        Task::none()
    }
}
