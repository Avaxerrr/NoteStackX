use super::*;
use crate::rich::pictures::Action as Picture;
use base64::{Engine, engine::general_purpose::STANDARD};

fn redraw(w: &mut Window, app: &App) -> Vec<Msg> {
    w.route(
        app,
        Point::new(10., 10.),
        Event::Window(window::Event::RedrawRequested(Instant::now())),
        SIZE,
    )
    .into_iter()
    .filter(|m| matches!(m, Msg::Media(_)))
    .collect()
}

#[test]
fn preview_requests_only_visible_local_images() {
    let source = format!(
        "![Here](assets/a%20b.png)\n\n![No](https://example.org/private.jpg)\n\n![No](../external.jpg)\n\n{}![Later](later.png)",
        "spacer\n\n".repeat(100)
    );
    let mut app = workloads::notes(&source, 1, Mode::Split);
    app.tab_mut().file = Some(file("test/note.md"));
    send(&mut app, Msg::Tick);
    let mut w = Window::new(&app);
    w.paint(&app);
    let messages = redraw(&mut w, &app);
    assert!(
        matches!(messages.as_slice(),[Msg::Media(Picture::Visible(_,_,k))] if k=="assets/a%20b.png")
    );
    send(&mut app, Msg::Rich(crate::rich::Action::Hide));
    assert!(redraw(&mut w, &app).is_empty());
}

#[test]
fn inline_decode_keeps_handles_across_edits_and_drops_stale_completions() {
    let rt = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let data=STANDARD.encode(br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"><rect width="16" height="16" fill="red"/></svg>"#);
    let uri = format!("data:image/svg+xml;base64,{data}");
    let source = format!("![Red]({uri})\n\nhello");
    let mut app = workloads::notes(&source, 1, Mode::Split);
    let mut w = Window::new(&app);
    let first = redraw(&mut w, &app).pop().unwrap();
    let stale = workloads::completion(&rt, app.update(first));
    edit(&mut app, ed::Edit::Insert('x'));
    send(&mut app, stale);
    assert!(app.tab().pictures.is_empty());
    send(&mut app, Msg::Tick);
    let second = redraw(&mut w, &app).pop().unwrap();
    let fresh = workloads::completion(&rt, app.update(second));
    send(&mut app, fresh);
    let original = app.tab().pictures[0].1.id();
    edit(&mut app, ed::Edit::Insert('y'));
    assert_eq!(app.tab().pictures[0].1.id(), original);
    send(&mut app, Msg::New(false));
    assert!(app.tabs[0].pictures.is_empty());
}

#[test]
fn external_approvals_are_scoped_to_the_reviewed_image() {
    let source = "![one](https://example.org/a.png)\n\n![two](https://example.org/b.png)";
    let mut app = workloads::notes(source, 1, Mode::Split);
    let (id, rev) = (app.tab().id, app.tab().history.revision);
    let first = "https://example.org/a.png".to_owned();
    let second = "https://example.org/b.png".to_owned();
    assert_eq!(
        app.media_action(Picture::Visible(id, rev, first.clone()))
            .units(),
        0
    );
    assert_eq!(
        app.media_action(Picture::Load(id, rev, first.clone()))
            .units(),
        0
    );
    send(
        &mut app,
        Msg::Media(Picture::Review(id, rev, Some(first.clone()))),
    );
    assert_eq!(app.media_action(Picture::Load(id, rev, second)).units(), 0);
    let action = Picture::Load(id, rev, first);
    // Inspect the scheduled task without polling a network service.
    assert!(app.media_action(action).units() > 0);
}

#[test]
fn outside_folder_requires_new_approval_after_switching_tabs() {
    let rt = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let mut app = workloads::notes("![Case](../synthetic-drop.png)", 2, Mode::Split);
    let id = app.tab().id;
    app.tab_mut().file = Some(file("docs/test.md"));
    send(&mut app, Msg::Tick);
    let key = "../synthetic-drop.png".to_owned();
    let rev = app.tab().history.revision;
    assert_eq!(
        app.media_action(Picture::Load(id, rev, key.clone()))
            .units(),
        0
    );
    send(
        &mut app,
        Msg::Media(Picture::Review(id, rev, Some(key.clone()))),
    );
    let done = workloads::completion(
        &rt,
        app.update(Msg::Media(Picture::Load(id, rev, key.clone()))),
    );
    send(&mut app, done);
    assert_eq!(app.tab().pictures.len(), 1);
    send(&mut app, Msg::Select(2));
    send(&mut app, Msg::Select(id));
    assert!(app.tab().pictures.is_empty());
    assert_eq!(app.media_action(Picture::Load(id, rev, key)).units(), 0);
    let gallery = workloads::completion(&rt, app.update(Msg::Visual));
    send(&mut app, gallery);
    assert!(app.tab().pictures.is_empty());
}

#[test]
fn visual_mode_retains_only_available_automatic_references() {
    let rt = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let mut app = workloads::notes(
        "![Broken](missing.png)\n\n![Here](./synthetic-drop.png)\n\n![External](https://example.org/external.png)",
        1,
        Mode::Split,
    );
    app.tab_mut().file = Some(file("test.md"));
    send(&mut app, Msg::Tick);
    let gallery = workloads::completion(&rt, app.update(Msg::Visual));
    send(&mut app, gallery);
    assert_eq!(app.tab().pictures.len(), 1);
    assert_eq!(app.tab().pictures[0].0, "./synthetic-drop.png");
    assert_eq!(app.visual.as_ref().unwrap().tab.pictures.len(), 1);
}
