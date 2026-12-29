use super::*;
use crate::rich::{Action, Ink};
use nsx_application::rich::{Alignment, Face};

fn rich(app: &mut App, a: Action) {
    send(app, Msg::Rich(a));
}
#[test]
fn rich_editing_moves_styled_runs_and_roundtrips_drafts() {
    let mut app = boot(None, false);
    rich(&mut app, Action::New);
    paste(&mut app, "one\nλ字 two");
    app.tab_mut().locate("one\nλ字 two", 9, 4);
    send(&mut app, Msg::Format(Format::Bold));
    rich(&mut app, Action::Style(Ink::Color(Some(0x0055cc))));
    rich(&mut app, Action::Style(Ink::Family(Face::Serif)));
    rich(&mut app, Action::Align(Alignment::Center));
    let initial = app.tab().snapshot();
    let styles = initial.rich.clone().unwrap();
    assert_eq!(styles.spans.len(), 1);
    assert_eq!(styles.at(4).face, Face::Serif);
    assert!(styles.at(4).bold);
    assert_eq!(styles.at(4).color, Some(0x0055cc));
    paste(&mut app, "🦀");
    assert_eq!(app.tab().source(), "one\n🦀 two");
    let after = app.tab().rich.clone().unwrap();
    assert_eq!(after.spans[0].end, 8);
    assert!(after.at(4).bold);
    send(&mut app, Msg::Undo(false));
    assert_eq!(app.tab().snapshot().rich, initial.rich);
    send(&mut app, Msg::Undo(true));
    assert_eq!(app.tab().rich.as_ref(), Some(&after));
    send(&mut app, Msg::Storage(crate::storage::Action::Checkpoint));
    let id = app.storage.archive.copies()[0].id;
    let session = Session {
        version: 3,
        tabs: app.tabs.iter().map(Tab::snapshot).collect(),
        active: app.active,
        prefs: app.prefs.clone(),
        archive: app.storage.archive.clone(),
    };
    assert_eq!(session.required_version(), 3);
    let mut archive_only = session.clone();
    for tab in &mut archive_only.tabs {
        tab.rich = None;
    }
    assert_eq!(archive_only.required_version(), 3);
    archive_only.version = 1;
    assert!(archive_only.validate().is_err());
    let mut restored = boot(Some(serde_json::to_string(&session).unwrap()), false);
    assert_eq!(restored.tab().rich.as_ref(), Some(&after));
    send(
        &mut restored,
        Msg::Storage(crate::storage::Action::Restore(id)),
    );
    assert_eq!(restored.tab().rich.as_ref(), Some(&after));
    rich(&mut restored, Action::Plain);
    assert!(restored.tab().rich.is_none());
    assert_eq!(restored.tab().source(), "one\n🦀 two");
}
#[test]
fn rich_highlighter_renders_color_and_alignment_and_resets_for_plain_note() {
    let mut app = boot(None, false);
    send(&mut app, Msg::New(true));
    let source = "**Bold** with *emphasis*\nHello";
    paste(&mut app, source);
    let id = app.tab().id;
    rich(&mut app, Action::Copy);
    let text = "Bold with emphasis\nHello";
    assert_eq!(app.tab().source(), text);
    let rich_text = app.tab().rich.as_ref().unwrap();
    assert!(rich_text.at(0).bold && rich_text.at(11).italic);
    app.tab_mut().locate(text, text.len(), 0);
    rich(&mut app, Action::Style(Ink::Color(Some(0x0066cc))));
    let mut w = Window::new(&app);
    let _ = w.paint(&app);
    let glyph_x = |app: &App| {
        let editor = app
            .tab()
            .rendered
            .borrow()
            .as_ref()
            .unwrap()
            .upgrade()
            .unwrap();
        let mut runs = editor.buffer().layout_runs();
        let run = runs.next().unwrap();
        assert_eq!(
            run.glyphs[0].color_opt.unwrap().as_rgba(),
            [0, 102, 204, 255]
        );
        assert!(runs.next().unwrap().glyphs[0].color_opt.is_some());
        run.glyphs[0].x
    };
    let left = glyph_x(&app);
    rich(&mut app, Action::Align(Alignment::Center));
    let _ = w.paint(&app);
    let center = glyph_x(&app);
    assert!(center > left + 100.);
    rich(&mut app, Action::Align(Alignment::Right));
    let _ = w.paint(&app);
    assert!(glyph_x(&app) > center + 100.);
    send(&mut app, Msg::Select(id));
    let _ = w.paint(&app);
    assert_eq!(app.tab().source(), source);
    let formatted = &app.visual.as_ref().unwrap().tab;
    assert_eq!(formatted.source(), text);
    let rendered = formatted
        .rendered
        .borrow()
        .as_ref()
        .unwrap()
        .upgrade()
        .unwrap();
    assert!(rendered.buffer().layout_runs().next().unwrap().glyphs[0].x < 10.);
    send(&mut app, Msg::Mode(Mode::Source));
    let _ = w.paint(&app);
    let editor = app
        .tab()
        .rendered
        .borrow()
        .as_ref()
        .unwrap()
        .upgrade()
        .unwrap();
    assert!(editor.buffer().layout_runs().next().unwrap().glyphs[0].x < 10.);
}

#[test]
fn rich_embedded_image_decodes_offthread_and_ignores_stale_result() {
    use ::image::{ExtendedColorType, ImageEncoder, codecs::png::PngEncoder};
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    let rt = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let mut data = Vec::new();
    PngEncoder::new(&mut data)
        .write_image(
            &[255, 0, 0, 255].repeat(1024),
            32,
            32,
            ExtendedColorType::Rgba8,
        )
        .unwrap();
    let mut styles = nsx_application::rich::Rich::default();
    styles.images.push(STANDARD.encode(data).into());
    let mut app = boot(None, false);
    app.add(Snapshot {
        rich: Some(styles.into()),
        text: "text\n".repeat(200),
        ..Snapshot::default()
    });
    let stale = workloads::completion(&rt, app.update(Msg::Rich(Action::View)));
    edit(&mut app, ed::Edit::Insert('a'));
    send(&mut app, stale);
    assert!(app.tab().pictures.is_empty());
    let fresh = workloads::completion(&rt, app.update(Msg::Rich(Action::View)));
    send(&mut app, fresh);
    assert_eq!(app.tab().pictures.len(), 1);
    let mut w = Window::new(&app);
    let source = app.tab().source();
    app.tab_mut().locate(&source, source.len(), 0);
    rich(&mut app, Action::Align(Alignment::Right));
    app.tab_mut().locate(&source, 0, 0);
    let _ = w.paint(&app);
    send(&mut app, Msg::Edit(ed::Action::Scroll { lines: 100 }));
    let pixels = w.paint_scaled(&app, Size::new(720., 460.), 1.25);
    assert!(
        pixels
            .pixels()
            .iter()
            .filter(|px| px.red() > 230 && px.blue() < 20 && px.green() < 20)
            .count()
            > 500
    );
    let e = app
        .tab()
        .rendered
        .borrow()
        .as_ref()
        .unwrap()
        .upgrade()
        .unwrap();
    let line = e.buffer().layout_runs().next().unwrap();
    assert!(line.line_i > 80 && line.glyphs[0].x > 250.);
    drop(e);
    rich(&mut app, Action::Remove(0));
    assert!(app.tab().rich.as_ref().unwrap().images.is_empty());
    send(&mut app, Msg::Undo(false));
    assert_eq!(app.tab().rich.as_ref().unwrap().images.len(), 1);
}

#[test]
fn placed_picture_occupies_real_rows_and_preserves_cursor_and_source() {
    let mut app = boot(None, false);
    let source = "Above\nBelow\nLast";
    let styles = nsx_application::rich::Rich {
        images: vec!["iVBORw0KGgo=".into()],
        ..Default::default()
    };
    app.add(Snapshot {
        rich: Some(styles.into()),
        text: source.into(),
        ..Default::default()
    });
    app.tab_mut().locate(source, 0, 0);
    app.tab_mut().pictures.push((
        "red".into(),
        iced::widget::image::Handle::from_rgba(32, 32, [255, 0, 0, 255].repeat(1024)),
    ));
    let mut w = Window::new(&app);
    w.paint(&app);
    rich(&mut app, Action::Place(0));
    rich(&mut app, Action::Align(Alignment::Right));
    let pix = w.paint(&app);
    let red: Vec<_> = pix
        .pixels()
        .iter()
        .enumerate()
        .filter_map(|(n, px)| (px.red() > 230 && px.blue() < 20 && px.green() < 20).then_some(n))
        .collect();
    assert!(red.len() > 900);
    let (start, end) = (red[0] / 1080, red[red.len() - 1] / 1080);
    assert!(start > 150 && end < 360);
    assert!(red[0] % 1080 > 900);
    let e = app
        .tab()
        .rendered
        .borrow()
        .as_ref()
        .unwrap()
        .upgrade()
        .unwrap();
    let runs: Vec<_> = e
        .buffer()
        .layout_runs()
        .filter(|r| !r.glyphs.is_empty())
        .collect();
    assert_eq!(runs.len(), 3);
    assert!(runs[1].line_top > runs[0].line_top + 170.);
    assert!(runs[0].glyphs[0].x > 800.);
    assert!(runs[1].glyphs[0].x < 1.);
    assert_eq!(e.buffer().hit(10., runs[1].line_top + 3.).unwrap().line, 1);
    drop(e);
    send(&mut app, Msg::Edit(ed::Action::Move(ed::Motion::Down)));
    assert_eq!(app.tab().buffer.cursor().position.line, 1);
    send(&mut app, Msg::Edit(ed::Action::Move(ed::Motion::Up)));
    assert_eq!(app.tab().buffer.cursor().position.line, 0);
    assert_eq!(app.tab().source(), source);
    app.tab_mut().locate(source, 6, 6);
    rich(&mut app, Action::Place(0));
    assert_eq!(app.tab().rich.as_ref().unwrap().positions[&0], 1);
    send(&mut app, Msg::Undo(false));
    assert_eq!(app.tab().rich.as_ref().unwrap().positions[&0], 0);
}

#[test]
fn placed_pictures_wrap_and_release_layout_without_losing_text() {
    let mut app = boot(None, false);
    let source = "wrapped text ".repeat(18) + "\nSecond\nThird";
    let styles = nsx_application::rich::Rich {
        images: vec!["iVBORw0KGgo=".into(); 3],
        positions: std::collections::BTreeMap::from([(0, 0), (1, 0), (2, 1)]),
        ..Default::default()
    };
    app.add(Snapshot {
        rich: Some(styles.into()),
        text: source.clone(),
        ..Snapshot::default()
    });
    for i in 0..3 {
        app.tab_mut().pictures.push((
            format!("{i}"),
            iced::widget::image::Handle::from_rgba(128, 128, [255, 0, 0, 255].repeat(128 * 128)),
        ));
    }
    let mut w = Window::new(&app);
    let size = Size::new(720., 420.);
    send(&mut app, Msg::Resized(size));
    for lines in [0, 4, 6, 6, 5, 12, -5, -9, -20] {
        send(&mut app, Msg::Edit(ed::Action::Scroll { lines }));
        w.paint_scaled(&app, size, 1.25);
        assert_eq!(source, app.tab().source());
    }
    app.tab_mut().locate(&source, source.len(), source.len());
    w.paint_scaled(&app, size, 1.5);
    let e = app
        .tab()
        .rendered
        .borrow()
        .as_ref()
        .unwrap()
        .upgrade()
        .unwrap();
    assert!(
        e.buffer()
            .layout_runs()
            .any(|r| r.line_i == 2 && !r.glyphs.is_empty())
    );
    drop(e);
    for i in (0..3).rev() {
        rich(&mut app, Action::Remove(i));
        w.paint_scaled(&app, size, 1.5);
    }
    app.tab_mut().locate(&source, 0, 0);
    w.paint_scaled(&app, size, 1.5);
    let e = app
        .tab()
        .rendered
        .borrow()
        .as_ref()
        .unwrap()
        .upgrade()
        .unwrap();
    assert!(e.buffer().lines.iter().all(|l| l.attachment_rows() == 0));
    assert!(
        e.buffer()
            .layout_runs()
            .any(|r| r.line_i == 2 && !r.glyphs.is_empty())
    );
}

#[test]
fn rich_picture_placement_survives_breaks_undo_and_recovery() {
    let mut app = boot(None, false);
    let original = "α\nβ";
    let rich_text = nsx_application::rich::Rich {
        images: vec!["iVBORw0KGgo=".into()],
        positions: std::collections::BTreeMap::from([(0, 1)]),
        ..Default::default()
    };
    app.add(Snapshot {
        rich: Some(rich_text.into()),
        text: original.into(),
        ..Snapshot::default()
    });
    app.tab_mut().locate(original, 3, 3);
    rich(&mut app, Action::Align(Alignment::Center));
    edit(&mut app, ed::Edit::Enter);
    let after = app.tab().snapshot();
    assert_eq!(after.text, "α\n\nβ");
    let styled = after.rich.as_ref().unwrap();
    assert_eq!(styled.alignment_at(0), Alignment::Left);
    assert_eq!(styled.alignment_at(1), Alignment::Center);
    assert_eq!(styled.alignment_at(2), Alignment::Center);
    assert_eq!(styled.positions[&0], 2);
    let session = Session {
        version: 3,
        tabs: vec![after.clone()],
        active: 0,
        prefs: app.prefs.clone(),
        archive: Default::default(),
    };
    let reopened = boot(Some(serde_json::to_string(&session).unwrap()), false);
    assert_eq!(reopened.tab().snapshot().rich, after.rich);
    send(&mut app, Msg::Undo(false));
    assert_eq!(app.tab().rich.as_ref().unwrap().positions[&0], 1);
    send(&mut app, Msg::Undo(true));
    assert_eq!(app.tab().snapshot().rich, after.rich);
}

#[test]
fn local_picture_in_markdown_preview_uses_requested_thumbnail_only() {
    let mut app = boot(None, false);
    send(&mut app, Msg::New(true));
    paste(
        &mut app,
        "![Photo](./red%20square.png)\n\n![Remote](https://test.invalid/no.png)\n",
    );
    send(&mut app, Msg::Mode(Mode::Split));
    let mut w = Window::new(&app);
    let red = |pixels: tiny_skia::Pixmap| {
        pixels
            .pixels()
            .iter()
            .filter(|px| px.red() > 230 && px.green() < 20 && px.blue() < 20)
            .count()
    };
    let original = red(w.paint(&app));
    app.tab_mut().pictures.push((
        "./red%20square.png".to_string(),
        iced::widget::image::Handle::from_rgba(32, 32, [255, 0, 0, 255].repeat(1024)),
    ));
    assert!(red(w.paint(&app)) >= original + 900);
    rich(&mut app, Action::Hide);
    assert_eq!(red(w.paint(&app)), original);
}

#[test]
fn embedded_thumbnails_follow_viewport_and_gallery_reuses_them() {
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    let rt = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let image = tiny_skia::Pixmap::new(10, 10)
        .unwrap()
        .encode_png()
        .unwrap();
    let mut styles = nsx_application::rich::Rich::default();
    for line in [250, 1, 500] {
        styles.positions.insert(styles.images.len(), line);
        styles.images.push(STANDARD.encode(&image).into());
    }
    let mut app = boot(None, true);
    app.add(Snapshot {
        rich: Some(styles.into()),
        text: "line\n".repeat(600),
        ..Default::default()
    });
    let done = workloads::completion(&rt, app.refresh_media(false));
    send(&mut app, done);
    let first = app.tab().inline_image(1).unwrap().id();
    assert!(app.tab().inline_image(0).is_none());
    assert!(app.tab().inline_image(2).is_none());
    Window::new(&app).paint(&app);
    send(&mut app, Msg::Tick);
    assert!(!app.tab().media.check_viewport);
    app.tab()
        .source_offset
        .set(Some(nsx_application::SourceOffset {
            line: 240,
            vertical: 0.,
            horizontal: 0.,
        }));
    let done = workloads::completion(&rt, app.refresh_media(true));
    send(&mut app, done);
    assert!(app.tab().inline_image(0).is_some());
    assert!(app.tab().inline_image(2).is_none());
    let done = workloads::completion(&rt, app.update(Msg::Rich(Action::View)));
    send(&mut app, done);
    assert_eq!(app.tab().pictures.len(), 3);
    assert_eq!(app.tab().pictures[1].1.id(), first);
    assert!(app.tab().media.partial.is_empty());
}
