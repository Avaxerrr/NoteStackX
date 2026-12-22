//! Generated data only. Separate update latency from offscreen software frame time.
use super::*;
use iced::advanced::graphics::damage;
use iced_tiny_skia::Layer;
use workloads::{notes, sample};

fn burst(app: &mut App) {
    for c in "abc λ ".chars() {
        edit(app, ed::Edit::Insert(c));
    }
}
fn verify_totals(app: &App) {
    let t = app.tab();
    let s = t.source();
    assert_eq!(t.chars, s.chars().count());
    assert_eq!(t.words, s.split_whitespace().count());
}

#[test]
fn source_ticks_track_unicode_edits_and_return_to_idle() {
    let mut app = notes("βeta word\n東京\na\u{301} b\n", 1, Mode::Source);
    app.private = true;
    let mut w = Window::new(&app);
    w.prepare(&app, SIZE);
    assert!(!app.needs_tick());
    burst(&mut app);
    edit(&mut app, ed::Edit::Insert('\u{2003}'));
    edit(&mut app, ed::Edit::Backspace);
    assert!(app.needs_tick());
    w.prepare(&app, SIZE);
    send(&mut app, Msg::Tick);
    verify_totals(&app);
    assert!(!app.needs_tick());

    // Two edits on different lines before a tick invalidate a local count.
    burst(&mut app);
    let text = app.tab().source();
    let start = text.find('東').unwrap();
    app.tab_mut().locate(&text, start + '東'.len_utf8(), start);
    burst(&mut app);
    send(&mut app, Msg::Tick);
    verify_totals(&app);
    for action in [ed::Edit::Enter, ed::Edit::Backspace, ed::Edit::Delete] {
        edit(&mut app, action);
        send(&mut app, Msg::Tick);
        verify_totals(&app);
    }
    for redo in [false, true] {
        send(&mut app, Msg::Undo(redo));
        send(&mut app, Msg::Tick);
        verify_totals(&app);
        assert!(!app.needs_tick());
    }
}

#[test]
fn detection_after_typing_matches_the_full_source_at_utf8_boundary() {
    for n in [0, 8174, 8189, 8192] {
        let mut app = notes(
            &format!("{}\nfn main() {{}}\n界", " ".repeat(n)),
            1,
            Mode::Source,
        );
        app.tab_mut().manual_language = false;
        edit(&mut app, ed::Edit::Insert(' '));
        send(&mut app, Msg::Tick);
        verify_totals(&app);
        assert_eq!(
            app.tab().language,
            syntax::detect(&app.tab().source()).unwrap_or("txt")
        );
    }
}

#[test]
fn disjoint_clips_leave_no_pixels_from_an_earlier_mask() {
    let mut app = notes(&"βeta word abc 中文 example\n".repeat(70), 1, Mode::Source);
    let mut w = Window::new(&app);
    for (dark, scale) in [(false, 1.), (true, 1.25), (false, 1.5)] {
        app.prefs.dark = dark;
        let mut expected = w.paint_scaled(&app, SIZE, scale);
        // Restore paint_scaled's RGBA readback to the software surface format.
        for pixel in expected.data_mut().as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
        }
        let (width, height) = (expected.width(), expected.height());
        let mut pixels = tiny_skia::Pixmap::new(width, height).unwrap();
        let mut mask = tiny_skia::Mask::new(width, height).unwrap();
        mask.data_mut().fill(255);
        let view = Viewport::with_physical_size(Size::new(width, height), scale);
        let regions = [0., 360., 180., 540.]
            .map(|y| Rectangle::new(Point::new(0., y), Size::new(SIZE.width, 180.)));
        software(&mut w.renderer).draw(
            &mut pixels.as_mut(),
            &mut mask,
            &view,
            &regions,
            Color::WHITE,
        );
        if let Some(i) = pixels
            .pixels()
            .iter()
            .zip(expected.pixels())
            .position(|(a, b)| a != b)
        {
            panic!(
                "scale {scale}, mismatch at ({}, {})",
                i % width as usize,
                i / width as usize
            );
        }
    }
}

#[test]
#[ignore = "release UI thread benchmark"]
fn routine_profile() {
    let mut app = notes(&sample().repeat(2), 1, Mode::Source);
    app.private = true;
    let mut ticks = vec![];
    let start = Instant::now();
    for _ in 0..1000 {
        burst(&mut app);
        let tick = Instant::now();
        send(&mut app, Msg::Tick);
        ticks.push(tick.elapsed().as_nanos());
    }
    let elapsed = start.elapsed();
    ticks.sort_unstable();
    println!(
        "6000 inserts, 1000 ticks: {elapsed:?}, tick median/p95 {}/{} ns",
        ticks[500], ticks[950]
    );
    verify_totals(&app);
    for (width, height) in [(1920, 1080), (2560, 1440), (3840, 2160)] {
        let mut app = notes(&"plain text here\n".repeat(500), 1, Mode::Source);
        let size = Size::new(width as f32, height as f32);
        send(&mut app, Msg::Resized(size));
        let mut w = Window::new(&app);
        let view = Viewport::with_physical_size(Size::new(width, height), 1.);
        let mut pixels = tiny_skia::Pixmap::new(width, height).unwrap();
        let mut mask = tiny_skia::Mask::new(width, height).unwrap();
        let mut last = Vec::<Layer>::new();
        for op in ["typing", "idle", "scroll"] {
            let mut times = vec![];
            let mut area = vec![];
            for i in 0..40 {
                let start = Instant::now();
                match op {
                    "typing" => edit(&mut app, ed::Edit::Insert('a')),
                    "scroll" => app.tab_mut().edit(ed::Action::Scroll { lines: 3 }),
                    _ => {}
                }
                w.prepare(&app, size);
                let r = software(&mut w.renderer);
                let diff = damage::diff(&last, r.layers(), |l| vec![l.bounds], Layer::damage);
                last = r.layers().to_vec();
                let group = damage::group(diff, Rectangle::with_size(size));
                if !group.is_empty() {
                    r.draw(&mut pixels.as_mut(), &mut mask, &view, &group, Color::WHITE);
                }
                if i >= 8 {
                    times.push(start.elapsed().as_micros());
                    area.push(group.iter().map(|r| r.width * r.height).sum::<f32>() as u64);
                }
            }
            times.sort_unstable();
            area.sort_unstable();
            println!(
                "{width}x{height} {op} median/p95={}/{} us pixels={}",
                times[16], times[30], area[16]
            );
        }
    }
}
#[test]
#[ignore = "use scripts/profile-memory.ps1 -Operations"]
fn operation_memory() {
    let mut app = notes(&sample().repeat(2), 1, Mode::Source);
    app.private = true;
    memory::mark("loaded");
    for _ in 0..1000 {
        burst(&mut app);
        send(&mut app, Msg::Tick);
    }
    memory::mark("typed");
    verify_totals(&app);
    app.tab_mut().edit(ed::Action::SelectAll);
    edit(&mut app, ed::Edit::Delete);
    send(&mut app, Msg::Undo(false));
    verify_totals(&app);
    memory::mark("undo");
    let recovery = app.tab().snapshot();
    memory::mark("snapshot");
    std::hint::black_box(recovery);
}
