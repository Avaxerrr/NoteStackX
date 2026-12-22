//! Drive the real update loop without starting a window, polling I/O tasks or
//! accessing the user's files. Each delayed result is delivered explicitly.
use super::*;
use std::path::Path;
#[path = "file_options/tests.rs"]
mod file_settings;

#[derive(Default)]
struct Memory {
    recovery: Option<String>,
}

impl Services for Memory {
    fn attach_picture(
        &self,
        _note: &Path,
        _source: Option<&Path>,
        data: &[u8],
        extension: &str,
    ) -> Result<String, String> {
        crate::rich::pictures::thumbnail(data)?;
        Ok(format!("picture-1.{extension}"))
    }
    fn read_picture(&self, path: &Path) -> Result<Vec<u8>, String> {
        if path != Path::new("synthetic-drop.png") {
            return Err("No fixture available.".into());
        }
        use image::ImageEncoder;
        let mut bytes = Vec::new();
        image::codecs::png::PngEncoder::new(&mut bytes)
            .write_image(&[255, 0, 0, 255], 1, 1, image::ExtendedColorType::Rgba8)
            .unwrap();
        Ok(bytes)
    }
    fn restore(&self) -> Result<Option<String>, String> {
        Ok(self.recovery.clone())
    }

    fn language(&self, path: &Path) -> String {
        path.extension().unwrap().to_string_lossy().into_owned()
    }

    fn load(&self, _: &Path) -> Result<Loaded, String> {
        panic!("A dirty tab must restore its draft without reading the original")
    }

    fn save(&self, _: &Path, _: &str, _: Option<&FileInfo>) -> Result<FileInfo, String> {
        unreachable!()
    }

    fn check(&self, _: &str, _: &str) -> Result<Vec<Spelling>, String> {
        unreachable!()
    }

    fn persist(&self, _: &str) -> Result<(), String> {
        unreachable!()
    }

    fn clear(&self) -> Result<(), String> {
        Ok(())
    }

    fn export(&self, _: &Path, _: &str) -> Result<(), String> {
        unreachable!()
    }
}

fn boot(recovery: Option<String>, private: bool) -> App {
    App::boot(Arc::new(Memory { recovery }), vec![], private).0
}

fn send(app: &mut App, message: Msg) {
    drop(app.update(message));
}

fn paste(app: &mut App, text: &str) {
    let id = app.tab().id;
    send(
        app,
        Msg::Pasted(id, app.tab().history.revision, Some(text.into())),
    );
}

fn edit(app: &mut App, action: ed::Edit) {
    send(app, Msg::Edit(ed::Action::Edit(action)));
}

fn file(name: &str) -> FileInfo {
    FileInfo {
        path: name.into(),
        encoding: "UTF-8".into(),
        crlf: false,
        stamp: "test".into(),
    }
}

#[test]
fn launch_reuses_the_dirty_buffer_and_preserves_undo_through_a_prompt() {
    let mut app = boot(None, false);
    let path = PathBuf::from("launch-fixture.txt");
    app.tab_mut().file = Some(file("launch-fixture.txt"));
    let first = app.tab().id;
    paste(&mut app, "unsaved");
    send(&mut app, Msg::New(false));
    let second = app.tab().id;
    let launch = |paths| Msg::Desktop(desktop::Action::Launch(paths));
    send(&mut app, launch(vec![]));
    assert_eq!(app.tab().id, second);
    app.prompt = Some(Prompt::Problem("test".into()));
    send(&mut app, launch(vec![path.clone(), path]));
    assert_eq!(app.tab().id, second);
    assert!(app.prompt.is_some());
    send(&mut app, Msg::Dismiss);
    assert_eq!(app.tabs.len(), 2);
    assert_eq!(app.tab().id, first);
    assert_eq!(app.tab().source(), "unsaved");
    send(&mut app, Msg::Undo(false));
    assert!(app.tab().buffer.is_empty());
}

#[test]
fn private_and_closing_windows_do_not_accept_launches() {
    for private in [true, false] {
        let mut app = boot(None, private);
        app.tab_mut().file = Some(file("first.txt"));
        send(&mut app, Msg::New(false));
        let second = app.tab().id;
        app.quitting = !private;
        send(
            &mut app,
            Msg::Desktop(desktop::Action::Launch(vec!["first.txt".into()])),
        );
        assert_eq!(app.tab().id, second);
    }
}

#[test]
fn multiline_paste_and_selection_replacement_are_undoable() {
    let mut app = boot(None, false);
    paste(&mut app, "λ\r\n猫");
    edit(&mut app, ed::Edit::Enter);
    edit(&mut app, ed::Edit::Insert('🦀'));
    let original = "λ\n猫\n🦀";
    assert_eq!(app.tab().source(), original);
    send(&mut app, Msg::Edit(ed::Action::SelectAll));
    assert_eq!(app.tab().selection(original), 0..original.len());
    paste(&mut app, "replacement\n");
    assert_eq!(app.tab().source(), "replacement\n");
    send(&mut app, Msg::Undo(false));
    assert_eq!(app.tab().source(), original);
    assert_eq!(app.tab().selection(original), 0..original.len());
    send(&mut app, Msg::Undo(true));
    assert_eq!(app.tab().source(), "replacement\n");
    assert!(app.pending);
}

#[test]
fn markdown_conversion_keeps_saved_plain_text_tab_untouched() {
    let mut app = boot(None, false);
    let saved = file("plan.txt");
    send(
        &mut app,
        Msg::Loaded(
            saved.path.clone(),
            Ok(Loaded {
                rich: None,
                file: saved.clone(),
                text: "Résumé".into(),
            }),
            None,
        ),
    );
    send(&mut app, Msg::Edit(ed::Action::SelectAll));
    send(&mut app, Msg::Format(Format::Bold));
    assert!(matches!(app.prompt, Some(Prompt::Convert(Format::Bold))));
    send(&mut app, Msg::Confirm);
    assert_eq!(app.tabs.len(), 2);
    assert_eq!(app.tabs[0].file.as_ref(), Some(&saved));
    assert_eq!(app.tabs[0].source(), "Résumé");
    assert!(!app.tabs[0].history.dirty());
    assert_eq!(app.tab().source(), "**Résumé**");
    assert!(app.tab().file.is_none());
    assert_eq!(app.tab().language, "md");
    send(&mut app, Msg::Mode(Mode::Preview));
    assert!(!app.tab().preview.is_empty());
    edit(&mut app, ed::Edit::Delete);
    paste(&mut app, "unexpected");
    assert_eq!(app.tab().source(), "**Résumé**");
    send(&mut app, Msg::Language("rs"));
    assert_eq!(app.tab().mode, Mode::Source);
    assert!(app.tab().preview.is_empty());
}

#[test]
fn save_and_restore_respect_explicit_plain_text_and_language_choice() {
    let mut app = boot(None, false);
    paste(&mut app, "fn main() {}");
    send(&mut app, Msg::Language("txt"));
    let id = app.tab().id;
    let rev = app.tab().history.revision;
    send(&mut app, Msg::Saved(id, rev, Ok(Some(file("test.rs")))));
    assert_eq!(app.tab().language, "txt");
    let session = Session {
        version: 1,
        tabs: vec![app.tab().snapshot()],
        archive: Default::default(),
        active: 0,
        prefs: app.prefs.clone(),
    };
    let json = serde_json::to_string(&session).unwrap();
    let decoded = serde_json::from_str::<Session>(&json).unwrap();
    assert!(decoded.tabs[0].manual_language);
    let old = json.replace("\"manual_language\":true,", "");
    assert!(!serde_json::from_str::<Session>(&old).unwrap().tabs[0].manual_language);
    send(&mut app, Msg::Language("auto"));
    assert_eq!(app.tab().language, "rs");
    assert!(!app.tab().manual_language);
}

#[test]
fn restored_drafts_keep_tab_order_selection_mode_and_preferences() {
    let mut app = boot(None, false);
    paste(&mut app, "scratch");
    send(&mut app, Msg::New(true));
    paste(&mut app, "# Notes\n\nnaïve");
    let id = app.tab().id;
    let rev = app.tab().history.revision;
    send(&mut app, Msg::Save(false));
    send(&mut app, Msg::Saved(id, rev, Ok(Some(file("notes.md")))));
    paste(&mut app, " café");
    send(&mut app, Msg::Pin);
    send(&mut app, Msg::Mode(Mode::Split));
    send(&mut app, Msg::Find("café".into()));
    send(&mut app, Msg::Locate(false));
    send(&mut app, Msg::Zoom(2));
    send(&mut app, Msg::NextTab(false));
    let session = Session {
        version: 1,
        tabs: app.tabs.iter().map(Tab::snapshot).collect(),
        archive: Default::default(),
        active: app.active,
        prefs: app.prefs.clone(),
    };
    let mut restored = boot(Some(serde_json::to_string(&session).unwrap()), false);
    assert!(!restored.private);
    assert_eq!(restored.tabs.len(), 2);
    assert_eq!(restored.active, 1);
    assert_eq!(restored.tab().source(), "scratch");
    assert!(restored.tabs[0].preview.is_empty());
    assert_eq!(restored.prefs.font_size, app.prefs.font_size);
    send(&mut restored, Msg::NextTab(true));
    let tab = restored.tab();
    assert!(tab.pinned && tab.history.dirty());
    assert_eq!(tab.file.as_ref(), Some(&file("notes.md")));
    assert_eq!(tab.mode, Mode::Split);
    assert!(!tab.preview.is_empty());
    assert_eq!(tab.source(), "# Notes\n\nnaïve café");
    assert_eq!(tab.buffer.selection().as_deref(), Some("café"));
}

#[test]
fn late_save_cannot_close_a_tab_with_newer_edits() {
    let mut app = boot(None, false);
    paste(&mut app, "saved");
    let id = app.tab().id;
    let rev = app.tab().history.revision;
    send(&mut app, Msg::Close(id));
    assert!(matches!(app.prompt, Some(Prompt::Close(_))));
    send(&mut app, Msg::Save(false));
    assert_eq!(app.saving, Some(id));
    edit(&mut app, ed::Edit::Insert('!'));
    send(&mut app, Msg::New(false));
    let other = app.tab().id;
    send(&mut app, Msg::Saved(id, rev, Ok(Some(file("draft.txt")))));
    assert_eq!(app.tab().id, other);
    assert!(app.tab().file.is_none());
    assert_eq!(app.tabs.len(), 2);
    send(&mut app, Msg::Select(id));
    assert_eq!(app.tab().source(), "saved!");
    assert!(app.tab().history.dirty());
    send(&mut app, Msg::Undo(false));
    assert_eq!(app.tab().source(), "saved");
    assert!(!app.tab().history.dirty());
    send(&mut app, Msg::Undo(true));
    assert!(app.tab().history.dirty());
}

#[test]
fn disabled_live_checker_discards_inflight_results() {
    let mut app = boot(None, false);
    app.prefs.auto_spell = true;
    paste(&mut app, "speling");
    let t = app.tab();
    let msg = Msg::Checked(
        t.id,
        t.history.revision,
        "en-US".into(),
        Ok(vec![Spelling {
            range: 0..7,
            word: "speling".into(),
            suggestions: vec![],
        }]),
    );
    send(&mut app, Msg::AutoSpell);
    send(&mut app, msg);
    assert!(app.tab().spelling.is_empty());
    assert_eq!(app.tab().inspected, None);
}

#[test]
fn stale_spelling_results_are_ignored_and_current_suggestions_are_undoable() {
    let mut app = boot(None, false);
    paste(&mut app, "π teh");
    let id = app.tab().id;
    let rev = app.tab().history.revision;
    let result = vec![Spelling {
        word: "teh".into(),
        range: 3..6,
        suggestions: vec!["the".into()],
    }];
    send(&mut app, Msg::Spell);
    edit(&mut app, ed::Edit::Insert('!'));
    send(
        &mut app,
        Msg::Checked(id, rev, "en-US".into(), Ok(result.clone())),
    );
    assert!(app.tab().spelling.is_empty());
    assert_eq!(app.tab().inspected, None);
    let rev = app.tab().history.revision;
    send(&mut app, Msg::Spell);
    send(&mut app, Msg::Checked(id, rev, "en-US".into(), Ok(result)));
    send(&mut app, Msg::Pick(0));
    assert_eq!(app.tab().buffer.selection().as_deref(), Some("teh"));
    send(&mut app, Msg::Suggestion(0, "the".into()));
    assert_eq!(app.tab().source(), "π the!");
    assert!(app.tab().spelling.is_empty());
    send(&mut app, Msg::Undo(false));
    assert_eq!(app.tab().source(), "π teh!");
}

#[test]
fn private_window_skips_restore_persistence_and_reopen_history() {
    let mut app = boot(Some("invalid JSON".into()), true);
    assert!(app.private && app.prompt.is_none());
    let first = app.tab().id;
    send(&mut app, Msg::New(false));
    send(&mut app, Msg::Close(first));
    assert!(app.closed.is_empty());
    send(&mut app, Msg::Pasted(first, 0, Some("wrong tab".into())));
    assert_eq!(app.tab().source(), "");
    paste(&mut app, "private draft");
    drop(app.persist());
    assert!(!app.persisting);
    send(&mut app, Msg::Quit);
    assert!(matches!(app.prompt, Some(Prompt::LeavePrivate)));
    send(&mut app, Msg::Dismiss);
    assert!(!app.quitting);
    assert_eq!(app.tab().source(), "private draft");
}

#[test]
fn damaged_session_does_not_get_overwritten() {
    let mut app = boot(Some("invalid JSON".into()), false);
    assert!(app.private);
    assert!(matches!(app.prompt, Some(Prompt::Problem(_))));
    send(&mut app, Msg::Dismiss);
    paste(&mut app, "new draft");
    drop(app.persist());
    assert!(!app.persisting);
}

#[test]
fn quit_waits_for_the_latest_checkpoint_and_keeps_drafts_on_failure() {
    let mut app = boot(None, false);
    paste(&mut app, "first");
    drop(app.persist());
    assert!(app.persisting && !app.pending);
    paste(&mut app, " second");
    send(&mut app, Msg::Quit);
    assert!(app.quitting && app.pending);
    send(&mut app, Msg::Persisted(Ok(())));
    assert!(app.persisting && app.quitting && !app.pending);
    send(&mut app, Msg::Persisted(Err("storage full".into())));
    assert!(!app.persisting && !app.quitting);
    assert!(matches!(app.prompt, Some(Prompt::Problem(_))));
    assert_eq!(app.tab().source(), "first second");
}

#[test]
fn tab_drag_respects_pin_boundary_and_updates_order() {
    let mut a = boot(None, false);
    send(&mut a, Msg::Pin);
    send(&mut a, Msg::New(false));
    send(&mut a, Msg::New(true));
    send(&mut a, Msg::StartDrag(3));
    send(&mut a, Msg::OverTab(1));
    assert_eq!(a.active, 2);
    send(&mut a, Msg::OverTab(2));
    send(&mut a, Msg::ReleaseTab);
    assert_eq!(a.active, 1);
    assert_eq!(a.tab().id, 3);
    assert!(a.tabs[0].pinned);
}

#[test]
fn typing_after_reopening_uses_correct_caret_and_code_indent() {
    let mut a = boot(None, false);
    send(&mut a, Msg::Language("rs"));
    paste(&mut a, "fn main() {");
    edit(&mut a, ed::Edit::Enter);
    edit(&mut a, ed::Edit::Insert('x'));
    let original = a.tab().snapshot();
    let mut t = Tab::from(1, original);
    assert_eq!(t.source(), "fn main() {\n    x");
    t.edit(ed::Action::Edit(ed::Edit::Backspace));
    assert_eq!(t.source(), "fn main() {\n    ");
}

#[test]
fn reload_does_not_erase_edits_made_while_reading() {
    let mut a = boot(None, false);
    let f = file("foo.txt");
    a.tab_mut().file = Some(f.clone());
    paste(&mut a, "local");
    send(
        &mut a,
        Msg::Loaded(
            f.path.clone(),
            Ok(Loaded {
                rich: None,
                file: f,
                text: "disk".into(),
            }),
            Some((1, 0)),
        ),
    );
    assert_eq!(a.tab().source(), "local");
}

#[test]
fn global_search_bulk_edit_and_undo_are_scoped() {
    let mut a = boot(None, false);
    paste(&mut a, "alpha");
    send(&mut a, Msg::New(false));
    paste(&mut a, "alpha");
    send(&mut a, Msg::Find("alpha".into()));
    send(&mut a, Msg::AllTabs);
    send(&mut a, Msg::Locate(false));
    assert_eq!(a.active, 0);
    send(&mut a, Msg::Replacement("beta".into()));
    send(&mut a, Msg::Replace(true));
    assert_eq!(a.tabs[0].source(), "beta");
    assert_eq!(a.tabs[1].source(), "alpha");
    send(&mut a, Msg::Undo(false));
    assert_eq!(a.tab().source(), "alpha");
}

#[path = "menu_tests.rs"]
mod menus;
#[path = "profile.rs"]
mod profile;

#[path = "storage/tests.rs"]
mod storage;
