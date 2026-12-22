use super::*;
use crate::storage::{Action, Ticket};

fn act(app: &mut App, action: Action) {
    send(app, Msg::Storage(action));
}

fn loaded(app: &mut App) {
    let file = file("working.md");
    send(
        app,
        Msg::Loaded(
            file.path.clone(),
            Ok(Loaded {
                rich: None,
                text: "disk contents".into(),
                file,
            }),
            None,
        ),
    );
}

#[test]
fn explicit_checkpoints_restore_as_detached_drafts_after_restart() {
    let mut app = boot(None, false);
    paste(&mut app, "ต้นฉบับ\n🦀");
    act(&mut app, Action::Checkpoint);
    act(&mut app, Action::Checkpoint);
    assert_eq!(app.storage.archive.copies().len(), 1);
    let id = app.storage.archive.copies()[0].id;
    paste(&mut app, "!");
    let session = Session {
        version: 1,
        tabs: app.tabs.iter().map(Tab::snapshot).collect(),
        archive: app.storage.archive.clone(),
        active: app.active,
        prefs: app.prefs.clone(),
    };
    let mut restored = boot(Some(serde_json::to_string(&session).unwrap()), false);
    act(&mut restored, Action::Restore(id));
    assert_eq!(restored.tabs.len(), 2);
    assert_eq!(restored.tabs[0].source(), "ต้นฉบับ\n🦀!");
    assert_eq!(restored.tab().source(), "ต้นฉบับ\n🦀");
    assert!(restored.tab().file.is_none() && restored.tab().history.dirty());
    act(&mut restored, Action::ClearHistory);
    act(&mut restored, Action::Cancel);
    act(&mut restored, Action::ConfirmClear);
    assert_eq!(restored.storage.archive.copies().len(), 1);
    act(&mut restored, Action::ClearHistory);
    act(&mut restored, Action::ConfirmClear);
    assert!(restored.storage.archive.copies().is_empty());
    act(&mut restored, Action::Restore(id));
    assert_eq!(restored.tabs.len(), 2);
    let mut old = serde_json::to_value(session).unwrap();
    old.as_object_mut().unwrap().remove("archive");
    let restored = boot(Some(old.to_string()), false);
    assert!(!restored.private);
    assert!(restored.storage.archive.copies().is_empty());
}

#[test]
fn versions_capture_only_successful_saves_and_not_newer_edits() {
    let mut app = boot(None, false);
    loaded(&mut app);
    assert_eq!(app.storage.archive.recent(), &[PathBuf::from("working.md")]);
    assert!(app.storage.archive.copies().is_empty());
    act(&mut app, Action::Automatic);
    assert_eq!(
        app.storage.archive.copies()[0].text.as_ref(),
        "disk contents"
    );
    send(&mut app, Msg::New(false));
    paste(&mut app, "fn main() {}");
    let id = app.tab().id;
    let rev = app.tab().history.revision;
    send(&mut app, Msg::Save(false));
    send(&mut app, Msg::Saved(id, rev, Ok(None)));
    assert_eq!(app.storage.archive.copies().len(), 1);
    send(&mut app, Msg::Save(false));
    paste(&mut app, " more");
    send(&mut app, Msg::Saved(id, rev, Ok(Some(file("saved.rs")))));
    let archive = &app.storage.archive;
    assert_eq!(archive.copies().len(), 2);
    assert_eq!(archive.copies()[0].text.as_ref(), "fn main() {}");
    assert_eq!(archive.copies()[0].language, "rs");
    assert_eq!(archive.recent()[0], Path::new("saved.rs"));
    assert_eq!(app.tab().source(), "fn main() {} more");
    assert!(app.tab().history.dirty());
    act(&mut app, Action::ClearRecent);
    assert!(app.storage.archive.recent().is_empty());
    assert_eq!(app.storage.archive.copies().len(), 2);
}

#[test]
fn private_window_cannot_record_history_or_recent_paths() {
    let mut app = boot(None, true);
    loaded(&mut app);
    act(&mut app, Action::Automatic);
    paste(&mut app, "different");
    act(&mut app, Action::Checkpoint);
    let id = app.tab().id;
    let rev = app.tab().history.revision;
    send(&mut app, Msg::Save(false));
    send(&mut app, Msg::Saved(id, rev, Ok(Some(file("saved.rs")))));
    assert!(app.storage.archive.copies().is_empty());
    assert!(!app.storage.archive.automatic);
    assert!(app.storage.archive.recent().is_empty());
    drop(app.persist());
    assert!(!app.persisting);
}

#[test]
fn comparing_external_changes_opens_a_separate_draft_without_replacing_edits() {
    let mut app = boot(None, false);
    loaded(&mut app);
    send(&mut app, Msg::Recent);
    let stale = Ticket::for_tab(app.tab()).unwrap();
    paste(&mut app, "local edit");
    let text = app.tab().source();
    act(
        &mut app,
        Action::Compared(stale, Ok(("do not use".into(), None))),
    );
    assert_eq!(app.tabs.len(), 1);
    let ticket = Ticket::for_tab(app.tab()).unwrap();
    act(
        &mut app,
        Action::Compared(ticket, Ok(("new disk copy".into(), None))),
    );
    assert_eq!(app.tabs.len(), 2);
    assert_eq!(app.tab().source(), text);
    assert!(app.tab().history.dirty());
    assert_eq!(app.tab().file, Some(file("working.md")));
    assert_eq!(app.workspace.companion, Some(app.tabs[1].id));
    assert!(app.workspace.other_left);
    assert_eq!(app.workspace.disk_copy, Some(app.tabs[1].id));
    assert_eq!(app.tabs[1].source(), "new disk copy");
    assert!(app.tabs[1].file.is_none() && app.tabs[1].history.dirty());
}

#[test]
fn poll_results_are_advisory_scoped_and_do_not_replace_text() {
    let mut app = boot(None, false);
    loaded(&mut app);
    let stale = Ticket::for_tab(app.tab()).unwrap();
    paste(&mut app, "changed locally");
    let source = app.tab().source();
    act(&mut app, Action::Checked(stale, Ok(true)));
    assert!(app.disk_warning().is_none());
    let ticket = Ticket::for_tab(app.tab()).unwrap();
    act(&mut app, Action::Checked(ticket.clone(), Ok(true)));
    assert_eq!(app.disk_warning(), Some("Changed on disk"));
    send(&mut app, Msg::New(false));
    act(&mut app, Action::Checked(ticket.clone(), Ok(true)));
    assert!(app.disk_warning().is_none());
    send(&mut app, Msg::NextTab(true));
    act(
        &mut app,
        Action::Checked(ticket.clone(), Err("missing".into())),
    );
    assert_eq!(app.disk_warning(), Some("File unavailable"));
    act(&mut app, Action::Checked(ticket.clone(), Ok(false)));
    assert!(app.disk_warning().is_none());
    app.tab_mut().file.as_mut().unwrap().stamp = "replaced".into();
    act(&mut app, Action::Checked(ticket, Ok(true)));
    assert!(app.disk_warning().is_none());
    assert!(app.tab().history.dirty());
    assert_eq!(app.tab().source(), source);
}

#[test]
fn closing_files_retains_paths_and_reopens_selected_tab_by_id() {
    let mut app = boot(None, false);
    loaded(&mut app);
    let file_id = app.tab().id;
    send(&mut app, Msg::Close(file_id));
    assert_eq!(app.closed.len(), 1);
    assert!(app.closed[0].1.file.is_some());
    assert!(app.closed[0].1.text.is_empty());
    send(&mut app, Msg::New(true));
    let md_id = app.tab().id;
    send(&mut app, Msg::Close(md_id));
    send(&mut app, Msg::ReopenAt(md_id));
    assert_eq!(app.tab().language, "md");
    assert_eq!(app.closed[0].0, file_id);
    act(&mut app, Action::ClearRecent);
    assert!(app.closed.is_empty());
}
