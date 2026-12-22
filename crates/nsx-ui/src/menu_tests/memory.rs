//! Offscreen editor memory checks using only synthetic notes.
use super::*;
use std::hint::black_box;

fn note(id: Id, text: &str) -> Tab {
    Tab::from(
        id,
        Snapshot {
            text: text.to_owned(),
            language: "txt".into(),
            manual_language: true,
            mode: Mode::Source,
            dirty: true,
            ..Default::default()
        },
    )
}
fn make(text: &str) -> App {
    let mut app = boot(None, false);
    app.prefs.auto_spell = false;
    app.tabs = vec![note(1, text)];
    app.serial = 1;
    app
}
fn sample() -> String {
    "alpha beta gamma 0123456789 xyz ".repeat(2) + "\n"
}
fn editor(w: &mut Window) -> iced::advanced::graphics::text::Editor {
    use iced::advanced::graphics::text::Text;
    software(&mut w.renderer)
        .layers()
        .iter()
        .flat_map(|layer| &layer.text)
        .flat_map(|run| run.as_slice())
        .find_map(|t| {
            if let Text::Editor { editor, .. } = t {
                editor.upgrade()
            } else {
                None
            }
        })
        .unwrap()
}
fn counts(w: &mut Window) -> (usize, usize) {
    let editor = editor(w);
    let b = editor.buffer();
    (
        b.scroll().line,
        b.lines.iter().filter(|l| l.layout_opt().is_some()).count(),
    )
}

#[test]
fn distant_scroll_keeps_caret_and_accurate_wrap_counts() {
    let text = ("界 Rust λ 🦀 text ".repeat(20) + "\n").repeat(800);
    let mut app = make(&text);
    app.prefs.wrap = true;
    let mut w = Window::new(&app);
    w.prepare(&app, SIZE);
    let first_rows = editor(&mut w).buffer().lines[4].measured_rows();
    assert!(first_rows > 1);
    let scroll = |app: &mut App, w: &mut Window, lines| {
        send(app, Msg::Edit(ed::Action::Scroll { lines }));
        w.prepare(app, SIZE);
        let e = editor(w);
        let b = e.buffer();
        assert!(
            b.lines[app.tab().buffer.cursor().position.line]
                .layout_opt()
                .is_some()
        );
        assert!(
            b.lines
                .iter()
                .filter(|line| line.layout_opt().is_some())
                .count()
                < 300
        );
    };
    scroll(&mut app, &mut w, 100_000);
    assert!(counts(&mut w).0 > 750);
    assert!(editor(&mut w).buffer().lines[4].layout_opt().is_none());
    assert_eq!(editor(&mut w).buffer().lines[4].measured_rows(), first_rows);
    assert!(app.tab().viewport.get() > 0.98);
    let id = app.tab().id;
    send(&mut app, Msg::New(false));
    w.prepare(&app, SIZE);
    send(&mut app, Msg::Select(id));
    w.prepare(&app, SIZE);
    assert!(app.tab().viewport.get() > 0.98);
    send(&mut app, Msg::Zoom(2));
    w.prepare(&app, SIZE);
    assert_eq!(editor(&mut w).buffer().lines[4].measured_rows(), 0);
    scroll(&mut app, &mut w, -100_000);
    assert_eq!(counts(&mut w).0, 0);
    assert_eq!(app.tab().viewport.get(), 0.);
    assert_eq!(app.tab().source(), text);
}

#[test]
fn select_all_and_syntax_changes_survive_eviction() {
    let text = "fn example() { let answer = 42; }\n".repeat(1200);
    let mut app = make(&text);
    let mut w = Window::new(&app);
    w.prepare(&app, SIZE);
    send(&mut app, Msg::Edit(ed::Action::Scroll { lines: 600 }));
    w.prepare(&app, SIZE);
    send(&mut app, Msg::Language("rs"));
    let _ = w.paint(&app);
    assert!(editor(&mut w).buffer().lines[0].layout_opt().is_some());
    send(&mut app, Msg::Edit(ed::Action::SelectAll));
    let _ = w.paint(&app);
    assert_eq!(app.tab().buffer.selection().as_deref(), Some(text.as_str()));
    send(&mut app, Msg::Edit(ed::Action::Edit(ed::Edit::Insert('x'))));
    w.prepare(&app, SIZE);
    assert_eq!(app.tab().source(), "x");
    send(&mut app, Msg::Undo(false));
    w.prepare(&app, SIZE);
    assert_eq!(app.tab().buffer.selection().as_deref(), Some(text.as_str()));
    assert!(counts(&mut w).1 <= 300);
}

#[test]
fn repeated_moves_and_edits_across_cache_boundaries() {
    let text = sample().repeat(1400);
    let mut app = make(&text);
    let mut w = Window::new(&app);
    for wrap in [true, false] {
        app.prefs.wrap = wrap;
        for line in [0, 405, 803, 1396, 585, 12, 1150, 0] {
            let offset = line * sample().len();
            app.tab_mut().locate(&text, offset, offset);
            w.prepare(&app, SIZE);
            send(&mut app, Msg::Edit(ed::Action::Edit(ed::Edit::Enter)));
            w.prepare(&app, SIZE);
            send(&mut app, Msg::Undo(false));
            w.prepare(&app, SIZE);
            assert_eq!(app.tab().source(), text);
            assert_eq!(app.tab().snapshot().cursor, offset);
            assert!(counts(&mut w).1 <= 300);
        }
    }
}

pub(super) fn mark(s: &str) {
    if std::env::var_os("NSX_PROBE").is_some() {
        use std::io::Write;
        println!("MEASURE {s}");
        std::io::stdout().flush().unwrap();
        let mut line = String::new();
        std::io::stdin().read_line(&mut line).unwrap();
    }
}

#[test]
#[ignore = "run via scripts/profile-memory.ps1 for isolated working set samples"]
fn audit_memory() {
    if std::env::var_os("NSX_PROBE").is_none() {
        return;
    }
    let text = sample().repeat(10_000);
    let mut app = make(&text);
    if std::env::var_os("NSX_SCROLL").is_some() {
        let mut w = Window::new(&app);
        w.prepare(&app, SIZE);
        mark(&format!("start {:?}", counts(&mut w)));
        for step in [10, -10] {
            let now = Instant::now();
            for _ in 0..1000 {
                send(&mut app, Msg::Edit(ed::Action::Scroll { lines: step }));
                w.prepare(&app, SIZE);
            }
            let elapsed = now.elapsed().as_millis();
            mark(&format!(
                "after_{step} {:?} elapsed={elapsed}ms",
                counts(&mut w)
            ));
        }
        assert_eq!(app.tab().source(), text);
        send(&mut app, Msg::New(false));
        w.prepare(&app, SIZE);
        mark("switch_to_new_tab");
        send(&mut app, Msg::Close(1));
        w.prepare(&app, SIZE);
        mark("close_original_dirty_prompt");
        send(&mut app, Msg::Discard(1));
        w.prepare(&app, SIZE);
        mark("after_discard_generated_fixture");
    } else {
        mark("one-650k-tab");
        for i in 2..=8 {
            app.tabs.push(note(i, &text));
        }
        mark("eight-650k-tabs");
        for tab in &mut app.tabs {
            for _ in 0..20 {
                tab.history.break_group();
                tab.edit(ed::Action::Edit(ed::Edit::Insert('x')));
            }
        }
        mark("20-separate-edits-per-tab");
        for tab in &mut app.tabs {
            tab.history = nsx_application::history::History::new(true);
        }
        mark("after-clearing-only-undo-in-fixture");
    }
    black_box(app);
}
