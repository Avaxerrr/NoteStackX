use super::*;
use crate::editor_tools::Action::*;
use std::sync::Arc;
use workloads::notes;

#[test]
fn fold_projection_keeps_full_source_and_maps_caret_for_edit_and_undo() {
    let text = "fn first() {\n    α();\n    β();\n}\nfn next() {\n    γ();\n}\n";
    let mut app = notes(text, 1, Mode::Source);
    app.tab_mut().set_language("rs".into(), true);
    let mut w = Window::new(&app);
    w.prepare(&app, SIZE);
    send(&mut app, Msg::EditorTool(Fold(None)));
    w.prepare(&app, SIZE);
    assert_eq!(app.tab().snapshot().text, text);
    assert_eq!(app.tab().display().line_count(), 6);
    assert_eq!(app.tab().original_line(1), 3);
    send(&mut app, Msg::EditorTool(Fold(Some(4))));
    w.prepare(&app, SIZE);
    assert_eq!(app.tab().display().line_count(), 5);
    assert_eq!(app.tab().source(), text);
    assert_eq!(app.tab().buffer.cursor().position.line, 4);
    assert_eq!(app.tab().display().cursor().position.line, 2);
    edit(&mut app, ed::Edit::Insert('x'));
    assert_eq!(app.tab().source(), text.replace("fn next", "xfn next"));
    send(&mut app, Msg::Undo(false));
    assert_eq!(app.tab().source(), text);
    send(&mut app, Msg::EditorTool(Fold(Some(0))));
    send(&mut app, Msg::EditorTool(Expand));
    assert!(!app.tab().collapsed());
    assert_eq!(app.tab().source(), text);
}

#[test]
fn multi_cursor_keeps_unicode_positions_across_edits_and_undo() {
    let mut app = notes("a\nβ\nc", 1, Mode::Source);
    for _ in 0..2 {
        send(&mut app, Msg::EditorTool(Below));
    }
    assert_eq!(app.tab().extra.len(), 2);
    edit(&mut app, ed::Edit::Insert('🦀'));
    assert_eq!(app.tab().source(), "🦀a\n🦀β\n🦀c");
    edit(&mut app, ed::Edit::Paste(Arc::new("\n界".into())));
    assert_eq!(app.tab().source(), "🦀\n界a\n🦀\n界β\n🦀\n界c");
    edit(&mut app, ed::Edit::Delete);
    assert_eq!(app.tab().source(), "🦀\n界\n🦀\n界\n🦀\n界");
    edit(&mut app, ed::Edit::Backspace);
    assert_eq!(app.tab().source(), "🦀\n\n🦀\n\n🦀\n");
    send(&mut app, Msg::Undo(false));
    assert_eq!(app.tab().source(), "🦀\n界\n🦀\n界\n🦀\n界");
    assert!(app.tab().extra.is_empty());
    send(&mut app, Msg::Undo(true));
    assert_eq!(app.tab().source(), "🦀\n\n🦀\n\n🦀\n");
}

#[test]
fn alt_click_adds_visible_cursor_then_escape_returns_to_single() {
    let mut app = notes(&"abc\n".repeat(40), 1, Mode::Source);
    let mut w = Window::new(&app);
    let one = w.paint(&app);
    let pt = Point::new(32., 230.);
    w.event(
        &mut app,
        pt,
        Event::Keyboard(iced::keyboard::Event::ModifiersChanged(
            iced::keyboard::Modifiers::ALT,
        )),
    );
    w.pointer(&mut app, pt, Mouse::ButtonPressed(Button::Left));
    w.pointer(&mut app, pt, Mouse::ButtonReleased(Button::Left));
    assert_eq!(app.tab().extra.len(), 1);
    let two = w.paint(&app);
    assert!(one.data() != two.data());
    send(&mut app, Msg::Dismiss);
    assert!(app.tab().extra.is_empty());
}

#[test]
fn wrapped_top_row_restores_exactly_with_cursor_elsewhere() {
    let source = ("alpha beta ".repeat(80) + "\n").repeat(90);
    let mut app = notes(&source, 1, Mode::Source);
    app.prefs.wrap = true;
    app.tab_mut()
        .locate(&source, source.len(), source.len() - 1);
    let mut w = Window::new(&app);
    w.prepare(&app, SIZE);
    for lines in [-170, -1, -1] {
        send(&mut app, Msg::Edit(ed::Action::Scroll { lines }));
        w.prepare(&app, SIZE);
        if app.tab().source_offset.get().unwrap().vertical > 0. {
            break;
        }
    }
    let snapshot = app.tab().snapshot();
    let expected = snapshot.source_offset.unwrap();
    assert!(expected.line > 0 && expected.vertical > 0.);
    assert_eq!(snapshot.anchor, source.len() - 1);
    let payload = serde_json::to_string(&snapshot).unwrap();
    app.tabs[0] = Tab::from(2, serde_json::from_str(&payload).unwrap());
    let mut fresh = Window::new(&app);
    fresh.prepare(&app, SIZE);
    let after = app.tab().snapshot();
    let offset = after.source_offset.unwrap();
    assert_eq!(offset.line, expected.line);
    assert_eq!(offset.vertical, expected.vertical);
    assert_eq!(
        (after.cursor, after.anchor),
        (snapshot.cursor, snapshot.anchor)
    );
    assert_eq!(after.text, source);
}

#[test]
fn preview_and_legacy_scroll_offsets_are_compatible() {
    let mut app = notes(&"# title\n\nparagraph\n\n".repeat(200), 1, Mode::Split);
    app.prefs.sync_scroll = false;
    send(&mut app, Msg::PreviewOffset(1, 0.5, 345.5));
    let mut s = app.tab().snapshot();
    assert_eq!(s.preview_offset, 345.5);
    s.source_offset = None;
    s.scroll = 18;
    app.tabs[0] = Tab::from(3, s);
    assert!(app.tab().restore_scroll && app.tab().restore_preview);
    send(&mut app, Msg::PreviewOffset(3, 0., 0.));
    assert_eq!(app.tab().preview_offset, 345.5);
    send(&mut app, Msg::Tick);
    assert!(!app.tab().restore_scroll && !app.tab().restore_preview);
    assert_eq!(app.tab().snapshot().preview_offset, 345.5);
}
fn reopen(app: &App) -> App {
    let session = Session {
        version: 1,
        tabs: app.tabs.iter().map(Tab::snapshot).collect(),
        active: app.active,
        prefs: app.prefs.clone(),
        archive: app.storage.archive.clone(),
    };
    boot(Some(serde_json::to_string(&session).unwrap()), false)
}

#[test]
fn recovered_hidden_text_safe_joins_and_rich_commands() {
    let source = "head {\n    hidden\n}\nnext";
    let mut app = notes(source, 1, Mode::Source);
    app.tab_mut().set_language("rs".into(), true);
    send(&mut app, Msg::EditorTool(Fold(None)));
    edit(&mut app, ed::Edit::Insert('!'));
    assert!(app.tab().collapsed());
    let mut w = Window::new(&app);
    w.prepare(&app, SIZE);
    assert_eq!(app.tab().display().line(0).unwrap().text, "!head {");
    let restored = reopen(&app);
    assert!(!restored.tab().collapsed());
    assert_eq!(restored.tab().source(), format!("!{source}"));
    send(&mut app, Msg::Edit(ed::Action::Move(ed::Motion::End)));
    edit(&mut app, ed::Edit::Delete);
    assert!(!app.tab().collapsed());
    assert_eq!(app.tab().source(), format!("!{source}"));
    send(&mut app, Msg::Undo(false));
    assert_eq!(app.tab().source(), source);
    send(&mut app, Msg::EditorTool(Below));
    edit(&mut app, ed::Edit::Insert('ξ'));
    let restored = reopen(&app);
    assert_eq!(restored.tab().source(), "ξhead {\nξ    hidden\n}\nnext");
    assert!(restored.tab().extra.is_empty());

    send(&mut app, Msg::Rich(crate::rich::Action::New));
    paste(&mut app, source);
    let original = app.tab().snapshot();
    for action in [
        Below,
        Above,
        Fold(Some(0)),
        Toggle(ed::Position { line: 1, column: 1 }),
    ] {
        send(&mut app, Msg::EditorTool(action));
    }
    assert_eq!(app.tab().rich, original.rich);
    assert!(app.tab().extra.is_empty() && !app.tab().collapsed());
    assert_eq!(app.tab().source(), source);
}

#[test]
fn horizontal_position_and_gutter_toggle_roundtrip() {
    let mut app = notes(
        &("fn f() {\n    inner();\n}\n".to_string() + &"text ".repeat(500)),
        1,
        Mode::Source,
    );
    app.tab_mut().set_language("rs".into(), true);
    app.prefs.wrap = false;
    app.prefs.line_numbers = true;
    let mut w = Window::new(&app);
    w.prepare(&app, SIZE);
    let mut found = false;
    for y in (90..165).step_by(5) {
        let messages = w.route(
            &app,
            Point::new(20., y as f32),
            Event::Mouse(Mouse::ButtonPressed(Button::Left)),
            SIZE,
        );
        if messages
            .iter()
            .any(|m| matches!(m, Msg::EditorTool(Fold(Some(0)))))
        {
            for msg in messages {
                send(&mut app, msg);
            }
            found = true;
            break;
        }
    }
    assert!(found && app.tab().collapsed());
    send(&mut app, Msg::EditorTool(Expand));
    w.prepare(&app, SIZE);
    w.pointer(
        &mut app,
        Point::new(220., 170.),
        Mouse::WheelScrolled {
            delta: iced::mouse::ScrollDelta::Pixels { x: -182., y: 0. },
        },
    );
    w.prepare(&app, SIZE);
    let saved = app.tab().snapshot().source_offset.unwrap().horizontal;
    assert!(saved > 0.);
    let restored = reopen(&app);
    let mut window = Window::new(&restored);
    window.prepare(&restored, SIZE);
    assert_eq!(
        restored.tab().snapshot().source_offset.unwrap().horizontal,
        saved
    );
}

#[test]
fn keyboard_adjacent_uses_graphemes_and_motion_fans_out() {
    use iced::keyboard::{Key, Modifiers};
    let text = "界ab\nxa\u{301}b\nq";
    let mut app = notes(text, 1, Mode::Source);
    app.tab_mut().locate(text, 3, 3);
    send(
        &mut app,
        Msg::Key(
            Key::Character("j".into()),
            Modifiers::CTRL | Modifiers::SHIFT,
        ),
    );
    assert_eq!(app.tab().extra, vec![ed::Position { line: 1, column: 1 }]);
    send(&mut app, Msg::Edit(ed::Action::Move(ed::Motion::Right)));
    edit(&mut app, ed::Edit::Insert('!'));
    assert_eq!(app.tab().source(), "界a!b\nxa\u{301}!b\nq");
    send(&mut app, Msg::Undo(false));
    assert_eq!(app.tab().source(), text);
}

#[test]
fn preceding_session_schema_and_shortened_file_bounds() {
    let old = r#"{"text":"a","file":null,"dirty":true,"language":"txt","mode":"Source","pinned":false,"cursor":0,"anchor":0,"scroll":0}"#;
    let mut s: Snapshot = serde_json::from_str(old).unwrap();
    assert!(s.source_offset.is_none());
    assert_eq!(s.preview_offset, 0.);
    s.source_offset = Some(nsx_application::SourceOffset {
        line: usize::MAX,
        vertical: f32::MAX,
        horizontal: f32::MAX,
    });
    let mut app = notes("", 1, Mode::Source);
    app.tabs[0] = Tab::from(1, s);
    let mut w = Window::new(&app);
    w.prepare(&app, SIZE);
    let restored = app.tab().source_offset.get().unwrap();
    assert_eq!(restored.line, 0);
    assert_eq!(restored.vertical, 0.);
    assert_eq!(restored.horizontal, 0.);
}

#[test]
fn restores_fractional_first_row_before_the_caret() {
    let mut app = notes(&"a\n".repeat(250), 1, Mode::Source);
    let mut snapshot = app.tab().snapshot();
    snapshot.cursor = 400;
    snapshot.anchor = 400;
    snapshot.source_offset = Some(nsx_application::SourceOffset {
        line: 110,
        vertical: 7.25,
        horizontal: 0.,
    });
    app.tabs[0] = Tab::from(1, snapshot);
    let mut w = Window::new(&app);
    w.prepare(&app, SIZE);
    let offset = app.tab().source_offset.get().unwrap();
    assert_eq!((offset.line, offset.vertical), (110, 7.25));
    assert_eq!(app.tab().snapshot().cursor, 400);
}
