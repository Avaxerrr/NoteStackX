//! Generated notes only. Time the UI thread, excluding presentation and disk writes.
use super::*;

#[cfg(windows)]
#[test]
fn parallel_font_discovery_matches_system_order_and_face_ids() {
    use iced::advanced::graphics::text::cosmic_text::{FontSystem, fontdb};
    let mut reference = fontdb::Database::new();
    reference.load_system_fonts();
    let fonts = FontSystem::new();
    assert_eq!(fonts.db().len(), reference.len());
    for (actual, expected) in fonts.db().faces().zip(reference.faces()) {
        assert_eq!(actual.id, expected.id);
        assert_eq!(actual.index, expected.index);
        assert_eq!(actual.post_script_name, expected.post_script_name);
        assert_eq!(actual.families, expected.families);
        assert_eq!(actual.weight, expected.weight);
        assert_eq!(actual.style, expected.style);
        assert_eq!(actual.stretch, expected.stretch);
        assert_eq!(actual.monospaced, expected.monospaced);
    }
}

#[cfg(windows)]
#[test]
fn software_icons_and_svg_text_render_in_the_same_window() {
    use iced_tiny_skia::core::{Svg, renderer::Headless as _, svg};
    use svg::Renderer as _;

    let mut renderer = iced_tiny_skia::Renderer::new(design::ui_font(), iced::Pixels(16.));
    let bounds = Rectangle::with_size(Size::new(64., 32.));
    let size = Size::new(64, 32);
    let mut render = |body: &str| {
        let xml = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="32">{body}</svg>"#
        );
        let handle = svg::Handle::from_memory(xml.into_bytes());
        assert_eq!(renderer.measure_svg(&handle), size);
        renderer.reset(bounds);
        renderer.draw_svg(Svg::new(handle), bounds, bounds);
        let image = renderer.screenshot(size, 1., Color::WHITE);
        assert!(image.as_chunks::<4>().0.iter().any(|pixel| pixel[0] < 128));
        image
    };

    let path = r#"<path d="M2 2H20V20H2Z"/>"#;
    let icon = render(path);
    let first = render(r#"<text y="24" font-family="Segoe UI" font-size="20">ABC</text>"#);
    let second = render(r#"<text y="24" font-family="Segoe UI" font-size="20">123</text>"#);
    assert!(first != second);
    assert!(icon == render(path));
}

fn measure(label: &str, mut run: impl FnMut()) {
    let mut times = Vec::new();
    for n in 0..23 {
        let start = Instant::now();
        run();
        if n >= 2 {
            times.push(start.elapsed().as_micros());
        }
    }
    times.sort_unstable();
    println!("{label} median={} us p95={} us", times[10], times[19]);
}

pub(super) fn completion(rt: &tokio::runtime::Runtime, task: Task<Msg>) -> Msg {
    use iced::futures::StreamExt;
    let mut stream = iced_runtime::task::into_stream(task).expect("expected a task");
    rt.block_on(async {
        while let Some(action) = stream.next().await {
            if let iced_runtime::Action::Output(msg) = action {
                return msg;
            }
        }
        panic!("missing task result")
    })
}
pub(super) fn notes(text: &str, count: usize, mode: Mode) -> App {
    let mut app = boot(None, false);
    app.prefs.auto_spell = false;
    app.tabs = (1..=count)
        .map(|id| {
            Tab::from(
                id as Id,
                Snapshot {
                    text: text.to_owned(),
                    language: if mode == Mode::Split { "md" } else { "txt" }.into(),
                    manual_language: true,
                    mode,
                    dirty: true,
                    ..Default::default()
                },
            )
        })
        .collect();
    app.serial = count as Id;
    app
}
pub(super) fn sample() -> String {
    ("alpha beta gamma 0123456789 xyz ".repeat(2) + "\n").repeat(10_000)
}

#[test]
fn recovery_after_rendering_uses_live_text_and_directed_offsets() {
    let text = "λ文\n🦀\n".repeat(500);
    let mut app = notes(&text, 2, Mode::Source);
    app.tab_mut().locate(&text, 2, 10);
    let mut w = Window::new(&app);
    let original = app.tab().snapshot();
    w.prepare(&app, SIZE);
    let visible = app.tab().snapshot();
    assert_eq!(
        (visible.text, visible.cursor, visible.anchor),
        (original.text, original.cursor, original.anchor)
    );
    edit(&mut app, ed::Edit::Insert('Z'));
    let changed = app.tab().snapshot();
    assert_eq!(changed.text, format!("λZ{}", &text[10..]));
    w.prepare(&app, SIZE);
    send(&mut app, Msg::Select(2));
    w.prepare(&app, SIZE);
    assert_eq!(app.tabs[0].snapshot().text, changed.text);
    send(&mut app, Msg::Select(1));
    send(&mut app, Msg::Undo(false));
    assert_eq!(app.tab().snapshot().text, text);
}

#[test]
fn scrolling_coalesces_without_postponing_text_or_close() {
    let mut app = notes(&sample(), 1, Mode::Source);
    app.pending = false;
    app.last_flush = Instant::now() - Duration::from_secs(2);
    send(&mut app, Msg::Edit(ed::Action::Scroll { lines: 5 }));
    send(&mut app, Msg::Tick);
    assert!(!app.persisting && app.needs_tick());
    app.last_scroll = Some(Instant::now() - Duration::from_secs(2));
    send(&mut app, Msg::Tick);
    assert!(app.persisting && app.last_scroll.is_none());
    send(&mut app, Msg::Persisted(Ok(())));
    app.last_flush = Instant::now() - Duration::from_secs(2);
    edit(&mut app, ed::Edit::Insert('a'));
    send(&mut app, Msg::Edit(ed::Action::Scroll { lines: 1 }));
    send(&mut app, Msg::Tick);
    assert!(app.persisting);
    send(&mut app, Msg::Persisted(Ok(())));
    send(&mut app, Msg::Edit(ed::Action::Scroll { lines: 1 }));
    send(&mut app, Msg::Quit);
    assert!(app.persisting && app.quitting && app.last_scroll.is_none());
}

#[test]
fn delayed_preview_never_overwrites_an_edit_or_switch_to_source() {
    let mut app = notes(&"## Heading\n\n".repeat(3000), 1, Mode::Split);
    let rt = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    app.prefs.sync_scroll = false;
    app.private = true;
    edit(&mut app, ed::Edit::Insert('x'));
    let delayed = completion(&rt, app.update(Msg::Tick));
    edit(&mut app, ed::Edit::Insert('y'));
    app.tab_mut().preview.clear();
    send(&mut app, delayed);
    assert!(app.previewing.is_none() && app.tab().stats_dirty && app.tab().preview.is_empty());
    let fresh = completion(&rt, app.update(Msg::Tick));
    send(&mut app, fresh);
    assert_eq!(app.tab().preview.len(), 3000);
    edit(&mut app, ed::Edit::Insert('z'));
    let stale = completion(&rt, app.update(Msg::Tick));
    send(&mut app, Msg::Mode(Mode::Source));
    send(&mut app, stale);
    assert!(app.previewing.is_none() && app.tab().preview.is_empty());
}

#[test]
fn repeated_search_crosses_pages_and_tracks_edits_and_tab_order() {
    let mut app = notes(&"a ".repeat(150), 2, Mode::Source);
    app.all_tabs = true;
    app.search.query = "a".into();
    for n in 1..=300 {
        app.find(false, None);
        assert_eq!(
            app.find_status,
            format!("{n} of 300 · Tab {}", if n <= 150 { 1 } else { 2 })
        );
    }
    app.find(false, None);
    assert_eq!(app.find_status, "1 of 300 · Tab 1");
    for n in (1..=300).rev() {
        app.find(true, None);
        assert_eq!(
            app.find_status,
            format!("{n} of 300 · Tab {}", if n <= 150 { 1 } else { 2 })
        );
    }
    app.tabs[1].replace("xyz", 0..0);
    app.find(false, None);
    assert_eq!(app.find_status, "2 of 150 · Tab 1");
    app.tabs.swap(0, 1);
    app.find(false, None);
    assert_eq!(app.find_status, "1 of 150 · Tab 2");
    app.search.query = "missing".into();
    app.find(false, None);
    assert_eq!(app.find_status, "No results");
    app.tabs[0].replace("missing", 0..0);
    app.find(false, None);
    assert_eq!(app.find_status, "1 of 1 · Tab 1");
}

#[test]
fn long_word_reuse_matches_uncached_glyphs_and_offsets() {
    use iced::advanced::graphics::text::cosmic_text::{
        Attrs, AttrsList, FontSystem, ShapeLine, Shaping,
    };
    let mut fonts = FontSystem::new();
    let text = "office  file x-99 :: 00 ffi item 1234 ".repeat(180);
    let mut attrs = AttrsList::new(&Attrs::new());
    let reused = ShapeLine::new(&mut fonts, &text, &attrs, Shaping::Advanced, 8);
    // An explicit span forces the ordinary styling path with identical attributes.
    attrs.add_span(0..text.len(), &Attrs::new());
    let ordinary = ShapeLine::new(&mut fonts, &text, &attrs, Shaping::Advanced, 8);
    let glyphs = |line: &ShapeLine| {
        line.spans
            .iter()
            .flat_map(|s| &s.words)
            .flat_map(|w| &w.glyphs)
            .map(|g| {
                (
                    g.start,
                    g.end,
                    g.glyph_id,
                    g.font_id,
                    g.x_advance,
                    g.x_offset,
                )
            })
            .collect::<Vec<_>>()
    };
    assert!(glyphs(&reused) == glyphs(&ordinary));
    let mut app = notes(&text, 1, Mode::Source);
    app.tab_mut().locate(&text, 4097, 4097);
    edit(&mut app, ed::Edit::Insert('界'));
    send(&mut app, Msg::Undo(false));
    assert_eq!(app.tab().snapshot().cursor, 4097);
    assert_eq!(app.tab().source(), text);
}

#[test]
#[ignore = "release latency profile using synthetic tabs"]
fn editor_latency() {
    let source = sample();
    let mut app = notes(&source, 8, Mode::Source);
    let mut window = Window::new(&app);
    for i in 0..app.tabs.len() {
        app.active = i;
        window.prepare(&app, SIZE);
    }
    app.active = 0;
    measure("eight-tab recovery after edit", || {
        edit(&mut app, ed::Edit::Insert('x'));
        drop(app.persist());
        app.persisting = false;
    });
    app.all_tabs = true;
    for query in ["missing", "alpha"] {
        app.search.query = query.into();
        let start = Instant::now();
        app.find(false, None);
        println!("first {query} {} us", start.elapsed().as_micros());
        measure(&format!("repeat {query}"), || app.find(false, None));
    }
    let md="## Section heading\n\nA **bold** paragraph with a [link](https://example.org/) and more words.\n\n".repeat(1000);
    let mut app = notes(&md, 1, Mode::Split);
    let mut w = Window::new(&app);
    w.prepare(&app, SIZE);
    app.prefs.sync_scroll = false;
    let rt = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let mut foreground = Vec::new();
    let mut delivery = Vec::new();
    measure("Markdown serial edit + worker + both prepares", || {
        let start = Instant::now();
        edit(&mut app, ed::Edit::Insert('x'));
        app.pending = false;
        let task = app.update(Msg::Tick);
        w.prepare(&app, SIZE);
        foreground.push(start.elapsed().as_micros());
        let msg = completion(&rt, task);
        let start = Instant::now();
        send(&mut app, msg);
        w.prepare(&app, SIZE);
        delivery.push(start.elapsed().as_micros());
    });
    for (phase, mut times) in [("foreground", foreground), ("delivery", delivery)] {
        times.drain(..2);
        times.sort_unstable();
        println!(
            "Markdown {phase} median={} us p95={} us",
            times[10], times[19]
        );
    }
    for (kind, line) in [
        ("words", "abcd ef ".repeat(16384)),
        ("token", "a".repeat(131072)),
        ("mixed", (0..16000).map(|i| format!("value{i} ")).collect()),
    ] {
        measure(&format!("{kind} open + prepare"), || {
            let a = notes(&line, 1, Mode::Source);
            Window::new(&a).prepare(&a, SIZE);
        });
        for wrap in [true, false] {
            let mut a = notes(&line, 1, Mode::Source);
            a.prefs.wrap = wrap;
            let mut w = Window::new(&a);
            w.prepare(&a, SIZE);
            measure(&format!("{kind} wrap={wrap} edit + prepare"), || {
                edit(&mut a, ed::Edit::Insert('x'));
                w.prepare(&a, SIZE);
            });
        }
    }
}

#[test]
#[ignore = "sustained scrolling and edits in an isolated release process"]
fn editor_soak() {
    let text = sample();
    let mut a = notes(&text, 1, Mode::Source);
    let mut w = Window::new(&a);
    w.prepare(&a, SIZE);
    for round in 1..=300 {
        for step in [10, -10] {
            for _ in 0..1000 {
                send(&mut a, Msg::Edit(ed::Action::Scroll { lines: step }));
                w.prepare(&a, SIZE);
            }
        }
        for _ in 0..20 {
            a.tab_mut().history.break_group();
            edit(&mut a, ed::Edit::Insert('λ'));
        }
        for _ in 0..20 {
            send(&mut a, Msg::Undo(false));
        }
        assert_eq!(a.tab().source(), text);
        if round % 30 == 0 || round == 1 {
            super::memory::mark(&format!("{round} round trips"));
        }
    }
}
