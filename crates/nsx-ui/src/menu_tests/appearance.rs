//! Exercise the same pointer targets and redraw path as the desktop shell.
use super::*;

#[test]
fn settings_row_and_switch_share_the_action_and_gate_indent_width() {
    for dark in [false, true] {
        let mut app = boot(None, false);
        app.prefs.dark = dark;
        app.prefs.tab_width = 4;
        app.prefs.insert_spaces = true;
        send(&mut app, Msg::Panel(Panel::Settings));
        let mut window = Window::new(&app);
        let on = window.paint(&app).pixel(1028, 628);
        click(&mut window, &mut app, 840., 628.);
        assert!(!app.prefs.insert_spaces);
        let off = window.paint(&app).pixel(1028, 628);
        assert_ne!(on, off);
        click(&mut window, &mut app, 1030., 666.);
        assert_eq!(app.prefs.tab_width, 4);
        click(&mut window, &mut app, 1030., 628.);
        assert!(app.prefs.insert_spaces);
        click(&mut window, &mut app, 1030., 666.);
        assert_eq!(app.prefs.tab_width, 5);
        assert!(app.pending);
    }
}

#[test]
fn appearance_swatches_are_independent_and_groups_collapse() {
    use crate::design::app_palette;
    let mut app = boot(None, false);
    send(&mut app, Msg::Panel(Panel::Settings));
    let mut w = Window::new(&app);
    let original = w.paint(&app);
    click(&mut w, &mut app, 925., 269.);
    let tinted = w.paint(&app);
    assert_ne!(original.pixel(430, 230), tinted.pixel(430, 230));
    assert_eq!((app.prefs.app_color, app.prefs.accent), (2, 0));
    click(&mut w, &mut app, 1027., 309.);
    let accented = w.paint(&app);
    assert_eq!(tinted.pixel(430, 230), accented.pixel(430, 230));
    assert_eq!((app.prefs.app_color, app.prefs.accent), (2, 4));
    for dark in [false, true] {
        let theme = app_palette(dark, 2, 4);
        assert_eq!(theme.paper, app_palette(dark, 2, 0).paper);
        assert_eq!(theme.accent, app_palette(dark, 0, 4).accent);
    }
    click(&mut w, &mut app, 1032., 175.);
    assert!(
        app.desktop
            .collapsed
            .contains(&crate::desktop::Group::Appearance)
    );
    click(&mut w, &mut app, 890., 175.);
    assert!(app.desktop.collapsed.is_empty());
    click(&mut w, &mut app, 838., 224.);
    assert!(app.prefs.follow_system);
    click(&mut w, &mut app, 995., 224.);
    assert!(app.prefs.dark && !app.prefs.follow_system);
    assert_eq!((app.prefs.app_color, app.prefs.accent), (2, 4));
}

#[test]
fn status_encoding_clicks_stage_both_choices_and_require_save_as() {
    let mut app = boot(None, false);
    let original = file("fixture.txt");
    app.tab_mut().file = Some(original.clone());
    let mut w = Window::new(&app);
    for x in [920., 966.] {
        click(&mut w, &mut app, x, 704.);
        assert_eq!(app.menu, Some(Menu::Encoding));
        assert_eq!(app.conversion().encoding, "UTF-8");
        assert!(!app.conversion().crlf);
        click(&mut w, &mut app, 827., 460.);
        click(&mut w, &mut app, 832., 604.);
        assert_eq!(app.menu, Some(Menu::Encoding));
        assert_eq!(app.conversion().encoding, "UTF-16 LE");
        assert!(app.conversion().crlf);
        assert_eq!(app.saving, None);
        assert_eq!(app.tab().file.as_ref(), Some(&original));
        click(&mut w, &mut app, 450., 240.);
        assert!(app.menu.is_none());
    }
    click(&mut w, &mut app, 920., 704.);
    click(&mut w, &mut app, 826., 524.);
    click(&mut w, &mut app, 960., 655.);
    assert!(app.menu.is_none());
    assert_eq!(app.saving, Some(app.tab().id));
    let id = app.tab().id;
    let revision = app.tab().history.revision;
    send(&mut app, Msg::Saved(id, revision, Ok(None)));
    assert_eq!(app.tab().file.as_ref(), Some(&original));
    app.tab_mut().file = Some(file("native.nsx"));
    click(&mut w, &mut app, 930., 704.);
    assert!(app.menu.is_none());
    send(&mut app, Msg::Menu(Menu::Encoding));
    assert!(app.menu.is_none());
}

#[test]
fn narrow_status_keeps_format_control_reachable_with_a_long_notice() {
    let mut app = boot(None, false);
    let mut metadata = file("fixture.txt");
    metadata.encoding = "Windows-1252".into();
    app.tab_mut().file = Some(metadata);
    let size = Size::new(720., 420.);
    send(&mut app, Msg::Resized(size));
    app.tell("A very long status message. ".repeat(8));
    let mut w = Window::new(&app);
    for scale in [1., 1.25, 1.5, 2.] {
        w.paint_scaled(&app, size, scale);
        let click_at = |w: &mut Window, app: &mut App, p: Point| {
            for e in [
                Mouse::ButtonPressed(Button::Left),
                Mouse::ButtonReleased(Button::Left),
            ] {
                w.event_sized(app, p, Event::Mouse(e), size);
            }
        };
        click_at(&mut w, &mut app, Point::new(571., 403.));
        assert_eq!(app.menu, Some(Menu::Encoding));
        w.paint_scaled(&app, size, scale);
        click_at(&mut w, &mut app, Point::new(460., 98.));
        assert_eq!(app.conversion().encoding, "UTF-8");
        send(&mut app, Msg::Dismiss);
        assert!(app.menu.is_none());
        assert_eq!(app.tab().file.as_ref().unwrap().encoding, "Windows-1252");
    }
}

#[test]
fn cancelling_private_mode_keeps_the_dirty_tab_and_session() {
    let mut app = boot(None, false);
    paste(&mut app, "Unsaved");
    send(&mut app, Msg::Clear);
    let mut window = Window::new(&app);
    window.paint(&app);
    assert!(matches!(app.prompt, Some(Prompt::Clear)));
    click(&mut window, &mut app, 580., 420.);
    assert!(app.prompt.is_none());
    assert!(!app.private);
    assert_eq!(app.tab().source(), "Unsaved");
    assert!(app.tab().history.dirty());
}

#[test]
#[ignore = "manual release timing for visible spelling decorations"]
fn spelling_paint_profile() {
    let mut app = boot(None, false);
    app.prefs.auto_spell = true;
    let sample = "speling hello speling again ".repeat(4) + "\n";
    let source = sample.repeat(500);
    paste(&mut app, &source);
    app.tab_mut().locate(&source, 0, 0);
    send(&mut app, Msg::Tick);
    let mut w = Window::new(&app);
    for step in [0, 12, 1] {
        let flagged = source
            .match_indices("speling")
            .enumerate()
            .filter(|(n, _)| step != 0 && n % step == 0)
            .map(|(_, (i, s))| Spelling {
                word: s.into(),
                range: i..i + s.len(),
                suggestions: vec![],
            })
            .collect();
        let t = app.tab();
        let result = Msg::Checked(
            t.id,
            t.history.revision,
            app.prefs.spell_language.clone(),
            Ok(flagged),
        );
        send(&mut app, result);
        let mut times = vec![];
        for i in 0..35 {
            let start = Instant::now();
            std::hint::black_box(w.paint(&app));
            if i >= 5 {
                times.push(start.elapsed().as_micros());
            }
        }
        times.sort();
        println!(
            "{} marks, {} quads, full repaint median {} us / p95 {} us",
            app.tab().spelling.len(),
            software(&mut w.renderer)
                .layers()
                .iter()
                .map(|l| l.quads.len())
                .sum::<usize>(),
            times[15],
            times[28]
        );
    }
}

#[test]
fn nested_files_header_and_escape_return_to_settings_only_when_nested() {
    let mut app = boot(None, false);
    let mut window = Window::new(&app);
    let escape = || {
        Msg::Key(
            iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
            iced::keyboard::Modifiers::empty(),
        )
    };
    send(&mut app, Msg::Panel(Panel::Settings));
    window.paint(&app);
    window.pointer(
        &mut app,
        Point::new(965., 510.),
        Mouse::WheelScrolled {
            delta: iced::mouse::ScrollDelta::Lines { x: 0., y: -200. },
        },
    );
    let offset = app.settings_scroll;
    assert!(offset > 100.);
    window.paint(&app);
    click(&mut window, &mut app, 868., 555.);
    assert_eq!(app.panel, Some(Panel::Files));
    window.paint(&app);
    click(&mut window, &mut app, 804., 110.);
    assert_eq!(app.panel, Some(Panel::Settings));
    assert_eq!(app.settings_scroll, offset);
    send(&mut app, Msg::Panel(Panel::Files));
    send(&mut app, escape());
    assert_eq!(app.panel, Some(Panel::Settings));
    send(&mut app, Msg::Dismiss);
    send(&mut app, Msg::Recent);
    window.paint(&app);
    click(&mut window, &mut app, 804., 110.);
    assert_eq!(app.panel, Some(Panel::Files));
    send(&mut app, escape());
    assert_eq!(app.panel, None);
}

#[test]
#[ignore = "manual release timing for opening saved Markdown after file I/O"]
fn saved_markdown_profile() {
    let source = "## Chapter\n\nThis is some **example** text for a saved note.\n\n".repeat(500);
    for split in [false, true] {
        let mut opening = vec![];
        let mut repaint = vec![];
        for i in 0..8 {
            let mut app = boot(None, false);
            app.prefs.auto_spell = false;
            let mut w = Window::new(&app);
            w.paint(&app);
            let doc = Loaded {
                rich: None,
                file: file("test.md"),
                text: source.clone(),
            };
            let start = Instant::now();
            send(&mut app, Msg::Loaded(doc.file.path.clone(), Ok(doc), None));
            if split {
                send(&mut app, Msg::Mode(Mode::Split));
            }
            w.paint(&app);
            let first = start.elapsed().as_micros();
            let start = Instant::now();
            w.paint(&app);
            if i > 0 {
                opening.push(first);
                repaint.push(start.elapsed().as_micros());
            }
            assert_eq!(app.tab().source(), source);
        }
        opening.sort();
        repaint.sort();
        println!(
            "split={split}, {} bytes, median app load and paint {} us, repaint {} us",
            source.len(),
            opening[3],
            repaint[3]
        );
    }
}

#[test]
fn toolbar_buttons_toggle_panels_and_keep_recheck_explicit() {
    let mut app = boot(None, false);
    let mut window = Window::new(&app);
    for (x, panel) in [(1055., Panel::Settings), (991., Panel::Spelling)] {
        click(&mut window, &mut app, x, 64.);
        assert_eq!(app.panel, Some(panel));
        if panel == Panel::Spelling {
            send(&mut app, Msg::Spell);
            assert_eq!(app.panel, Some(panel));
        }
        click(&mut window, &mut app, x, 64.);
        assert_eq!(app.panel, None);
    }
    send(&mut app, Msg::Recent);
    assert_eq!(app.panel, Some(Panel::Files));
    send(&mut app, Msg::Recent);
    assert_eq!(app.panel, None);
}

#[test]
fn ctrl_wheel_and_middle_click_change_size_without_scrolling_or_editing() {
    use iced::mouse::ScrollDelta;
    let mut app = boot(None, false);
    let text = "Sample line\n".repeat(150);
    paste(&mut app, &text);
    app.tab_mut().locate(&text, 0, 0);
    let mut w = Window::new(&app);
    w.prepare(&app, SIZE);
    let p = Point::new(350., 255.);
    let ctrl = Event::Keyboard(keyboard::Event::ModifiersChanged(keyboard::Modifiers::CTRL));
    let down = Mouse::WheelScrolled {
        delta: ScrollDelta::Lines { x: 0., y: -1. },
    };
    let partial = Mouse::WheelScrolled {
        delta: ScrollDelta::Pixels { x: 0., y: 24. },
    };
    let revision = app.tab().history.revision;
    w.event(&mut app, p, ctrl.clone());
    w.pointer(&mut app, p, down);
    assert_eq!(app.prefs.font_size, 15);
    w.pointer(&mut app, p, partial);
    assert_eq!(app.prefs.font_size, 15);
    w.pointer(&mut app, p, partial);
    assert_eq!(app.prefs.font_size, 16);
    w.pointer(&mut app, p, down);
    w.pointer(&mut app, p, Mouse::ButtonPressed(Button::Middle));
    assert_eq!(app.prefs.font_size, 16);
    assert_eq!(app.tab().scroll, 0);
    assert_eq!(app.tab().history.revision, revision);
    w.event(&mut app, p, Event::Window(window::Event::Unfocused));
    w.pointer(&mut app, p, down);
    assert_eq!(app.prefs.font_size, 16);
    assert!(app.tab().scroll > 0);
    send(&mut app, Msg::New(true));
    send(&mut app, Msg::Mode(Mode::Split));
    send(&mut app, Msg::Panel(Panel::Settings));
    w.event(&mut app, p, ctrl);
    w.pointer(&mut app, Point::new(970., 265.), down);
    assert_eq!(app.prefs.font_size, 16);
    w.pointer(&mut app, Point::new(630., 265.), down);
    assert_eq!(app.prefs.font_size, 15);
}

#[test]
fn dragging_a_visible_tab_preserves_the_strip_and_draws_a_moving_label() {
    let mut app = boot(None, false);
    for _ in 0..5 {
        send(&mut app, Msg::New(false));
    }
    let mut window = Window::new(&app);
    let range = app.tab_window();
    assert_eq!(range, 2..6);
    window.pointer(
        &mut app,
        Point::new(200., 21.),
        Mouse::ButtonPressed(Button::Left),
    );
    assert_eq!(app.tab_window(), range);
    assert_eq!(app.tab().id, 3);
    window.hover(&mut app, 403., 21.);
    assert_eq!(app.active, 3);
    let a = window.paint(&app);
    window.hover(&mut app, 461., 21.);
    let b = window.paint(&app);
    let header = 44 * a.width() as usize;
    let changed = a.pixels()[..header]
        .iter()
        .zip(&b.pixels()[..header])
        .filter(|(before, after)| before != after)
        .count();
    assert!(changed > 500, "the label should visibly follow the pointer");
    window.hover(&mut app, 591., 21.);
    window.pointer(
        &mut app,
        Point::new(591., 21.),
        Mouse::ButtonReleased(Button::Left),
    );
    assert!(app.dragging.is_none());
    assert_eq!(app.active, 4);
    assert_eq!(app.tab_window(), range);
    assert_eq!(
        app.tabs.iter().map(|t| t.id).collect::<Vec<_>>(),
        [1, 2, 4, 5, 3, 6]
    );
}

#[test]
fn number_shortcuts_reach_hidden_tabs_and_respect_custom_bindings() {
    let mut app = boot(None, false);
    for _ in 0..9 {
        send(&mut app, Msg::New(false));
    }
    let number = |key: &str| {
        Msg::Key(
            keyboard::Key::Character(key.into()),
            keyboard::Modifiers::CTRL,
        )
    };
    send(&mut app, number("1"));
    assert_eq!(app.active, 0);
    assert_eq!(app.tab_window().start, 0);
    send(&mut app, number("8"));
    assert_eq!(app.active, 7);
    send(&mut app, number("9"));
    assert_eq!(app.active, 9);
    app.prefs.shortcuts.insert("new".into(), "Ctrl+1".into());
    send(&mut app, number("1"));
    assert_eq!(app.tabs.len(), 11);
    assert_eq!(app.active, 10);
}

#[test]
fn old_switch_preference_does_not_prevent_restoring_other_preferences() {
    let prefs: Preferences = serde_json::from_str(r#"{"motion":true,"font_size":21}"#).unwrap();
    assert_eq!(prefs.font_size, 21);
    assert!(serde_json::to_value(prefs).unwrap().get("motion").is_none());
}
