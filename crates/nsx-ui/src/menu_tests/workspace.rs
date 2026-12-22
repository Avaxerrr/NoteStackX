use super::*;
use crate::commands::Action;
use iced::keyboard::{Key, Modifiers as Mods, key::Named};

fn key(app: &mut App, k: Key, mods: Mods) {
    send(app, Msg::Key(k, mods));
}
#[test]
fn compare_keeps_two_real_histories_and_stable_sides() {
    let mut app = boot(None, false);
    paste(&mut app, "left");
    let left = app.tab().id;
    send(&mut app, Msg::New(false));
    paste(&mut app, "right");
    let right = app.tab().id;
    key(&mut app, Key::Character("\\".into()), Mods::CTRL);
    let mut w = Window::new(&app);
    assert_eq!(app.workspace.companion, Some(left));
    w.paint(&app);
    click(&mut w, &mut app, 180., 147.);
    assert_eq!(app.tab().id, left);
    assert_eq!(app.workspace.companion, Some(right));
    assert!(!app.workspace.other_left);
    edit(&mut app, ed::Edit::Insert('!'));
    assert_eq!(app.tab().source(), "left!");
    w.paint(&app);
    click(&mut w, &mut app, 780., 147.);
    assert_eq!(app.tab().id, right);
    assert!(app.workspace.other_left);
    assert_eq!(app.tab().source(), "right");
    key(&mut app, Key::Named(Named::F6), Mods::empty());
    assert_eq!(app.tab().id, left);
    send(&mut app, Msg::Undo(false));
    assert_eq!(app.tab().source(), "left");
    send(&mut app, Msg::Mode(Mode::Split));
    assert_eq!(app.workspace.companion, None);
    assert_eq!(app.tabs[1].source(), "right");
}

#[test]
fn linked_preview_scales_by_scrollable_extent_and_respects_toggle() {
    let mut app = boot(None, false);
    let s = "## A heading\n\nbody\n\n".repeat(80);
    paste(&mut app, &s);
    app.tab_mut().locate(&s, 0, 0);
    send(&mut app, Msg::Mode(Mode::Split));
    let mut w = Window::new(&app);
    w.paint(&app);
    let id = app.tab().id;
    send(&mut app, Msg::SyncSource(id));
    assert!(app.tab().scroll_range.get() > 200.);
    send(&mut app, Msg::PreviewScrolled(id, 0.5));
    let half = app.tab().scroll;
    assert!(half > 120 && half < 180);
    send(&mut app, Msg::SyncScroll);
    send(&mut app, Msg::PreviewScrolled(id, 0.95));
    assert_eq!(app.tab().scroll, half);
    assert_eq!(app.tab().source(), s);
}
#[test]
fn keyboard_palette_is_modal_and_outline_uses_source_lines() {
    let mut app = boot(None, false);
    let text = "# One\nbody\n## Two";
    paste(&mut app, text);
    key(
        &mut app,
        Key::Character("p".into()),
        Mods::CTRL | Mods::SHIFT,
    );
    assert!(app.palette.is_some());
    let mut w = Window::new(&app);
    w.paint(&app);
    edit(&mut app, ed::Edit::Insert('!'));
    assert_eq!(app.tab().source(), text);
    send(&mut app, Msg::Palette(Action::Query("outline".into())));
    key(&mut app, Key::Named(Named::Enter), Mods::empty());
    key(&mut app, Key::Named(Named::ArrowDown), Mods::empty());
    key(&mut app, Key::Named(Named::Enter), Mods::empty());
    assert_eq!(
        app.tab().buffer.cursor().position,
        ed::Position { line: 2, column: 0 }
    );
    assert!(app.palette.is_none());
    assert_eq!(app.tab().source(), text);
}
#[test]
fn shortcut_capture_guards_duplicates_clipboard_and_reset() {
    let mut app = boot(None, false);
    send(&mut app, Msg::Shortcuts);
    send(&mut app, Msg::Palette(Action::Query("new note".into())));
    key(&mut app, Key::Named(Named::Enter), Mods::empty());
    for s in ["v", "s"] {
        key(&mut app, Key::Character(s.into()), Mods::CTRL);
    }
    assert!(app.prefs.shortcuts.is_empty());
    key(&mut app, Key::Named(Named::F8), Mods::empty());
    key(&mut app, Key::Named(Named::Escape), Mods::empty());
    assert_eq!(app.binding_label("Ctrl+T"), "F8");
    key(&mut app, Key::Character("t".into()), Mods::CTRL);
    assert_eq!(app.tabs.len(), 1);
    key(&mut app, Key::Named(Named::F8), Mods::empty());
    assert_eq!(app.tabs.len(), 2);
    send(&mut app, Msg::Shortcuts);
    send(&mut app, Msg::Palette(Action::Reset));
    assert_eq!(app.binding_label("@new"), "Ctrl+T");
}
#[test]
fn last_partial_text_row_cannot_paint_outside_the_scroll_clip() {
    let mut app = boot(None, false);
    let source = "### Update\nSome **bold** text and a list.\n- First\n- Second\n".repeat(30);
    paste(&mut app, &source);
    app.tab_mut().locate(&source, 0, 0);
    send(&mut app, Msg::Mode(Mode::Split));
    let mut window = Window::new(&app);
    for scale in [1., 1.25, 1.5, 2., 1.] {
        let frame = window.paint_scaled(&app, SIZE, scale);
        let background = frame.pixel((410. * scale) as u32, (683. * scale) as u32);
        let mut outside = 0;
        for y in (676. * scale) as u32..(687. * scale) as u32 {
            for x in (20. * scale) as u32..(355. * scale) as u32 {
                outside += usize::from(frame.pixel(x, y) != background);
            }
        }
        assert_eq!(outside, 0, "glyphs in bottom padding at scale {scale}");
    }
}
#[test]
fn narrow_scaled_window_keeps_the_palette_and_document_separate() {
    let mut app = boot(None, false);
    let small = Size::new(720., 420.);
    send(&mut app, Msg::Resized(small));
    paste(&mut app, "# Heading\nbody");
    send(&mut app, Msg::Mode(Mode::Split));
    send(&mut app, Msg::Commands);
    let mut w = Window::new(&app);
    for scale in [1., 1.5, 2.] {
        let overlay = w.paint_scaled(&app, small, scale);
        assert_ne!(
            overlay.pixel((20. * scale) as u32, (207. * scale) as u32),
            overlay.pixel((311. * scale) as u32, (207. * scale) as u32)
        );
    }
    send(&mut app, Msg::Dismiss);
    assert_eq!(app.tab().source(), "# Heading\nbody");
}

#[test]
fn long_outline_search_jumps_beyond_initial_render_window() {
    let mut app = boot(None, false);
    let source = (0..2000)
        .map(|i| format!("## Heading {i}\n"))
        .collect::<String>();
    paste(&mut app, &source);
    send(&mut app, Msg::Outline);
    let mut w = Window::new(&app);
    w.paint(&app);
    send(&mut app, Msg::Palette(Action::Scrolled(1500)));
    w.paint(&app);
    send(&mut app, Msg::Palette(Action::Query("Heading 1999".into())));
    key(&mut app, Key::Named(Named::Enter), Mods::empty());
    assert_eq!(app.tab().buffer.cursor().position.line, 1999);
    assert_eq!(app.tab().source(), source);
}

#[test]
fn gutter_numbers_keep_nonempty_damage_bounds_when_scrolled() {
    use iced::advanced::graphics::text::Text;
    let mut app = boot(None, false);
    let sample = "fn example() {}\n".repeat(80);
    paste(&mut app, &sample);
    send(&mut app, Msg::Language("rs"));
    let mut w = Window::new(&app);
    w.paint(&app);
    let labels: Vec<_> = software(&mut w.renderer)
        .layers()
        .iter()
        .flat_map(|layer| &layer.text)
        .flat_map(|run| run.as_slice())
        .filter_map(|value| match value {
            Text::Cached { content, .. } if content.trim() == "81" => Some(value.visible_bounds()),
            _ => None,
        })
        .collect();
    assert_eq!(labels.len(), 1);
    assert!(
        labels[0].is_some_and(|b| b.width > 10.),
        "gutter glyphs must invalidate their painted area"
    );
}
