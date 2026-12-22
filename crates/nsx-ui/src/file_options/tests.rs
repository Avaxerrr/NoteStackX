use super::*;
use crate::file_options::Action;

fn advance_time(app: &mut App) {
    app.last_edit = Instant::now() - Duration::from_secs(4);
    app.queue_autosave();
}

#[test]
fn private_and_untitled_documents_never_write_automatically() {
    for private in [false, true] {
        let mut app = boot(None, private);
        send(&mut app, Msg::Files(Action::Autosave));
        assert_eq!(app.prefs.autosave, !private);
        paste(&mut app, "generated");
        advance_time(&mut app);
        assert!(!app.autosave_pending());
        send(&mut app, Msg::Tick);
        assert_eq!(app.saving, None);
    }
}

#[test]
fn background_save_preserves_focus_and_keeps_newer_edits_dirty() {
    let mut app = boot(None, false);
    app.tab_mut().file = Some(file("fixture.txt"));
    paste(&mut app, "old draft");
    assert!(!app.autosave_pending());
    send(&mut app, Msg::Files(Action::Autosave));
    assert!(!app.autosave_pending());
    edit(&mut app, ed::Edit::Insert('x'));
    assert!(app.autosave_pending());
    send(&mut app, Msg::Tick);
    assert_eq!(app.saving, None);
    let id = app.tab().id;
    let revision = app.tab().history.revision;
    advance_time(&mut app);
    send(&mut app, Msg::New(false));
    let other = app.tab().id;
    send(&mut app, Msg::Tick);
    assert_eq!(app.saving, Some(id));
    assert_eq!(app.tab().id, other);
    send(&mut app, Msg::Select(id));
    edit(&mut app, ed::Edit::Insert('y'));
    send(
        &mut app,
        Msg::Saved(id, revision, Ok(Some(file("fixture.txt")))),
    );
    assert!(app.tab().history.dirty());
    assert!(app.autosave_pending());
    let revision = app.tab().history.revision;
    advance_time(&mut app);
    send(&mut app, Msg::Tick);
    assert_eq!(app.saving, Some(id));
    send(
        &mut app,
        Msg::Saved(id, revision, Err("external change".into())),
    );
    assert!(app.tab().history.dirty());
    assert!(!app.autosave_pending());
    assert!(app.prompt.is_some());
}

#[test]
fn disabled_or_discarded_edits_are_removed_from_the_write_queue() {
    let mut app = boot(None, false);
    app.tab_mut().file = Some(file("fixture.txt"));
    for i in 0..2 {
        send(&mut app, Msg::Files(Action::Autosave));
        edit(&mut app, ed::Edit::Insert('x'));
        advance_time(&mut app);
        assert!(app.autosave_pending());
        let id = app.tab().id;
        let action = if i == 0 {
            Msg::Files(Action::Autosave)
        } else {
            Msg::Discard(id)
        };
        send(&mut app, action);
        assert!(!app.autosave_pending());
    }
}

#[test]
fn conversion_choices_require_explicit_save_and_exclude_native_containers() {
    let mut app = boot(None, false);
    let original = file("plain.txt");
    app.tab_mut().file = Some(original.clone());
    send(&mut app, Msg::Files(Action::Encoding("UTF-16 LE")));
    send(&mut app, Msg::Files(Action::Ending(true)));
    assert_eq!(app.tab().file.as_ref(), Some(&original));
    assert_eq!(app.saving, None);
    send(&mut app, Msg::Files(Action::Convert));
    assert_eq!(app.saving, Some(app.tab().id));
    let id = app.tab().id;
    let rev = app.tab().history.revision;
    send(&mut app, Msg::Saved(id, rev, Ok(None)));
    assert_eq!(app.tab().file.as_ref(), Some(&original));
    app.tab_mut().file = Some(file("native.NSX"));
    send(&mut app, Msg::Files(Action::Convert));
    assert_eq!(app.saving, None);
}

#[cfg(windows)]
#[test]
fn protection_waits_for_checkpoint_and_cannot_be_changed_in_private_mode() {
    let mut app = boot(None, false);
    send(&mut app, Msg::Files(Action::Protection));
    assert!(app.persisting && app.prefs.protect_recovery);
    send(&mut app, Msg::Files(Action::Protection));
    assert!(app.prefs.protect_recovery);
    send(&mut app, Msg::Persisted(Err("write error".into())));
    assert!(app.recovery_error && app.prefs.protect_recovery);
    let mut private = boot(None, true);
    send(&mut private, Msg::Files(Action::Protection));
    assert!(!private.persisting && !private.prefs.protect_recovery);
}

#[test]
fn undo_while_writing_rechecks_the_new_save_point_and_quit_waits() {
    let mut app = boot(None, false);
    app.tab_mut().file = Some(file("fixture.txt"));
    send(&mut app, Msg::Files(Action::Autosave));
    edit(&mut app, ed::Edit::Insert('x'));
    advance_time(&mut app);
    let id = app.tab().id;
    let rev = app.tab().history.revision;
    send(&mut app, Msg::Tick);
    assert_eq!(app.saving, Some(id));
    send(&mut app, Msg::Undo(false));
    assert!(!app.tab().history.dirty());
    send(&mut app, Msg::Saved(id, rev, Ok(Some(file("fixture.txt")))));
    assert!(app.autosave_pending());
    assert!(app.tab().history.dirty());
    advance_time(&mut app);
    send(&mut app, Msg::Tick);
    send(&mut app, Msg::Quit);
    assert!(!app.quitting);
    let restored = app.tab().history.revision;
    send(
        &mut app,
        Msg::Saved(id, restored, Ok(Some(file("fixture.txt")))),
    );
    assert!(app.quitting && app.persisting);
    assert!(!app.tab().history.dirty());
}
