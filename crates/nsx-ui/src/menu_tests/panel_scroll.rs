//! Incremental software scrolling, including damage grouping as in the desktop compositor.
use super::*;
use iced::advanced::graphics::damage;
use iced_tiny_skia::Layer;

fn fixture(panel: Panel) -> App {
    let mut app = boot(None, false);
    app.prefs.dark = false;
    if panel == Panel::Spelling {
        paste(&mut app, &"speling error in a sentence\n".repeat(500));
        app.tab_mut().spelling = (0..30)
            .map(|i| Spelling {
                word: "speling".into(),
                range: i * 28..i * 28 + 7,
                suggestions: vec!["spelling".into(), "spieling".into(), "spewing".into()],
            })
            .collect();
        app.checking = None;
    }
    if panel == Panel::Files {
        for i in 0..12 {
            app.storage
                .archive
                .remember(std::path::Path::new(&format!("fixture/note-{i}.txt")));
        }
        send(&mut app, Msg::Storage(crate::storage::Action::MoreRecent));
    }
    app.panel = Some(panel);
    app
}

#[test]
fn settings_thumb_is_slim_but_both_outer_edges_grab_without_jumping() {
    for dark in [false, true] {
        let mut app = fixture(Panel::Settings);
        app.prefs.dark = dark;
        let mut w = Window::new(&app);
        let pixels = w.paint(&app);
        let rail = pixels.pixel(1064, 650);
        let painted = (1056..1072)
            .filter(|&x| pixels.pixel(x, 180) != rail)
            .count();
        assert_eq!(painted, 8);
        for offset in [11., 21.] {
            let mut w = Window::new(&app);
            let x = SIZE.width - offset;
            let start = Point::new(x, 180.);
            w.pointer(&mut app, start, Mouse::ButtonPressed(Button::Left));
            w.hover(&mut app, x, 185.);
            assert!(
                (1.0..30.0).contains(&app.settings_scroll),
                "drag offset {}",
                app.settings_scroll
            );
            w.pointer(
                &mut app,
                Point::new(x, 185.),
                Mouse::ButtonReleased(Button::Left),
            );
        }
    }
}

#[test]
fn sidebar_drag_stays_clear_of_the_window_resize_edge() {
    for panel in [Panel::Settings, Panel::Spelling, Panel::Files] {
        let mut app = fixture(panel);
        let mut w = Window::new(&app);
        let down = Event::Mouse(Mouse::ButtonPressed(Button::Left));
        let edge = Point::new(SIZE.width - 2., 150.);
        let messages = w.route(&app, edge, down.clone(), SIZE);
        assert!(matches!(
            messages.as_slice(),
            [Msg::Win(Win::Resize(window::Direction::East))]
        ));
        w.pointer(&mut app, edge, Mouse::ButtonReleased(Button::Left));

        // Both sides of the 12 px thumb should drag, even if the cursor drifts over the frame.
        for offset in [11., 21.] {
            let mut w = Window::new(&app);
            let top = w.paint(&app);
            let start = Point::new(SIZE.width - offset, 150.);
            w.pointer(&mut app, start, Mouse::ButtonPressed(Button::Left));
            w.hover(&mut app, edge.x, 320.);
            w.pointer(
                &mut app,
                Point::new(edge.x, 320.),
                Mouse::ButtonReleased(Button::Left),
            );
            let moved = w.paint(&app);
            // Compare panel content away from the thumb and hover highlights.
            assert!(
                (160..620).any(|y| (800..1000).any(|x| top.pixel(x, y) != moved.pixel(x, y))),
                "{panel:?} did not scroll at {offset} px from the edge"
            );
        }
    }
}

#[test]
#[ignore = "release timing for incremental panel scrolling"]
fn panel_scroll_profile() {
    for (width, height, scale) in [
        (1080, 720, 1.),
        (1920, 1080, 1.),
        (2560, 1440, 1.),
        (2560, 1440, 1.5),
    ] {
        for panel in [Panel::Settings, Panel::Spelling, Panel::Files] {
            let mut app = fixture(panel);
            let size = Size::new(width as f32 / scale, height as f32 / scale);
            send(&mut app, Msg::Resized(size));
            let mut w = Window::new(&app);
            let view = Viewport::with_physical_size(Size::new(width, height), scale);
            let mut pixels = tiny_skia::Pixmap::new(width, height).unwrap();
            let mut mask = tiny_skia::Mask::new(width, height).unwrap();
            let mut last = Vec::<Layer>::new();
            let mut times = vec![];
            let mut paints = vec![];
            let mut regions = vec![];
            for i in 0..70 {
                let start = Instant::now();
                let dy = if i % 20 < 10 { -10. } else { 10. };
                w.event_sized(
                    &mut app,
                    Point::new(size.width - 180., 260.),
                    Event::Mouse(Mouse::WheelScrolled {
                        delta: iced::mouse::ScrollDelta::Pixels { x: 0., y: dy },
                    }),
                    size,
                );
                w.prepare(&app, size);
                let r = software(&mut w.renderer);
                let damage = damage::diff(&last, r.layers(), |l| vec![l.bounds], Layer::damage);
                last = r.layers().to_vec();
                let group = damage::group(damage, Rectangle::with_size(size));
                if group.is_empty() {
                    continue;
                }
                let paint = Instant::now();
                r.draw(&mut pixels.as_mut(), &mut mask, &view, &group, Color::WHITE);
                if i >= 10 {
                    paints.push(paint.elapsed().as_micros());
                    times.push(start.elapsed().as_micros());
                    regions.push(group.len());
                }
            }
            times.sort();
            paints.sort();
            regions.sort();
            let n = times.len();
            if n == 0 {
                println!("{width}x{height} {scale} {panel:?} fits without scrolling");
                continue;
            }
            println!(
                "{width}x{height} {scale} {panel:?} frames={n} median/p95={}/{} us paint={} us regions={} layers={}",
                times[n / 2],
                times[n * 95 / 100],
                paints[n / 2],
                regions[n / 2],
                last.len()
            );
        }
    }
}

// Reproduce the compositor's partial repaint, then compare it with a clean
// draw of the same frame. Never use machine-specific timing as a test gate.
#[test]
fn panel_scroll_is_local_and_matches_a_full_redraw() {
    let size = Size::new(1080., 720.);
    for (dark, scale) in [(false, 1.), (true, 1.25), (false, 1.5), (true, 2.)] {
        let width = (size.width * scale) as u32;
        let height = (size.height * scale) as u32;
        let viewport = Viewport::with_physical_size(Size::new(width, height), scale);
        let full = Rectangle::with_size(size);
        let mut pixels = tiny_skia::Pixmap::new(width, height).unwrap();
        let mut mask = tiny_skia::Mask::new(width, height).unwrap();
        for panel in [Panel::Settings, Panel::Spelling, Panel::Files] {
            let mut app = fixture(panel);
            app.prefs.dark = dark;
            let mut w = Window::new(&app);
            w.prepare(&app, size);
            let r = software(&mut w.renderer);
            r.draw(
                &mut pixels.as_mut(),
                &mut mask,
                &viewport,
                &[full],
                Color::WHITE,
            );
            let mut last = r.layers().to_vec();
            for y in [-1., -2., 1.] {
                w.pointer(
                    &mut app,
                    Point::new(900., 320.),
                    Mouse::WheelScrolled {
                        delta: iced::mouse::ScrollDelta::Lines { x: 0., y },
                    },
                );
                w.prepare(&app, size);
                let r = software(&mut w.renderer);
                let damage = damage::diff(&last, r.layers(), |l| vec![l.bounds], Layer::damage);
                let group = damage::group(damage, full);
                assert!(
                    (1..=3).contains(&group.len()),
                    "{panel:?}: {} regions",
                    group.len()
                );
                assert!(
                    group.iter().all(|b| b.x >= size.width - 310.),
                    "unrelated editor repaint {group:?}"
                );
                last = r.layers().to_vec();
                r.draw(
                    &mut pixels.as_mut(),
                    &mut mask,
                    &viewport,
                    &group,
                    Color::WHITE,
                );
                let mut expected = tiny_skia::Pixmap::new(width, height).unwrap();
                r.draw(
                    &mut expected.as_mut(),
                    &mut mask,
                    &viewport,
                    &[full],
                    Color::WHITE,
                );
                if let Some(i) = pixels
                    .pixels()
                    .iter()
                    .zip(expected.pixels())
                    .position(|(a, b)| a != b)
                {
                    panic!(
                        "{panel:?} scale {scale} wheel {y} pixel {},{} {group:?}",
                        i % width as usize,
                        i / width as usize
                    );
                }
            }
        }
    }
}

#[test]
fn layout_reuse_follows_edits_scroll_zoom_and_language_changes() {
    let mut app = boot(None, false);
    let source = "fn example() { let answer = 42; }\n".repeat(120);
    paste(&mut app, &source);
    app.tab_mut().locate(&source, 0, 0);
    let mut w = Window::new(&app);
    let mut previous = w.paint(&app);
    for msg in [
        Msg::Zoom(2),
        Msg::Language("rs"),
        Msg::Edit(ed::Action::Scroll { lines: 6 }),
        Msg::Edit(ed::Action::Edit(ed::Edit::Insert('x'))),
        Msg::Dark,
    ] {
        send(&mut app, msg);
        let current = w.paint(&app);
        assert!(current.data() != previous.data());
        assert!(w.paint(&app).data() == current.data());
        previous = current;
    }
    assert!(app.tab().source().starts_with('x'));
}
