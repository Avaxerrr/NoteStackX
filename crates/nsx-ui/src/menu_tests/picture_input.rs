use super::*;
use crate::insert_picture::Action;

fn run(app: &mut App, input: Msg) -> Msg {
    let rt = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    workloads::completion(&rt, app.update(input))
}
fn drop_picture() -> Msg {
    Msg::Picture(Action::Dropped("synthetic-drop.png".into()))
}

#[test]
fn drop_and_undo_in_markdown_and_rich_notes() {
    for rich in [false, true] {
        let mut app = boot(None, false);
        if rich {
            send(&mut app, Msg::Rich(crate::rich::Action::New));
        } else {
            send(&mut app, Msg::New(true));
            app.tab_mut().file = Some(file("sample.md"));
        }
        paste(&mut app, "Hello\nWorld");
        let before = app.tab().source();
        let bytes = run(&mut app, drop_picture());
        let finished = run(&mut app, bytes);
        send(&mut app, finished);
        if rich {
            let style = app.tab().rich.as_ref().unwrap();
            assert_eq!(style.images.len(), 1);
            assert_eq!(style.positions.get(&0), Some(&1));
            assert_eq!(app.tab().source(), before);
        } else {
            assert_eq!(app.tab().source(), "Hello\nWorld![Picture](picture-1.png)");
        }
        send(&mut app, Msg::Undo(false));
        assert_eq!(app.tab().source(), before);
        assert!(app.tab().rich.as_ref().is_none_or(|r| r.images.is_empty()));
    }
}

#[test]
fn dropped_image_waits_for_a_new_notes_destination_and_honors_cancel() {
    for save in [false, true] {
        let mut app = boot(None, false);
        send(&mut app, Msg::New(true));
        let bytes = run(&mut app, drop_picture());
        send(&mut app, bytes);
        assert!(app.pending_picture.is_some());
        let (id, rev) = (app.tab().id, app.tab().history.revision);
        let result = Msg::Saved(id, rev, Ok(save.then(|| file("synthetic.md"))));
        if save {
            let ready = run(&mut app, result);
            send(&mut app, ready);
            assert_eq!(app.tab().source(), "![Picture](picture-1.png)");
            assert!(app.tab().history.dirty());
        } else {
            send(&mut app, result);
            assert!(app.tab().source().is_empty());
        }
        assert!(app.pending_picture.is_none());
    }
}

#[test]
fn late_picture_and_paste_completions_do_not_edit_newer_text() {
    let mut app = boot(None, false);
    send(&mut app, Msg::New(true));
    app.tab_mut().file = Some(file("sample.md"));
    let (id, rev) = (app.tab().id, app.tab().history.revision);
    let bytes = run(&mut app, drop_picture());
    let ready = run(&mut app, bytes);
    paste(&mut app, "newer");
    send(&mut app, ready);
    send(&mut app, Msg::Pasted(id, rev, Some("old".into())));
    assert_eq!(app.tab().source(), "newer");
}
