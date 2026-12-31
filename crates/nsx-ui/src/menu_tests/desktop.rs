use super::*;
use crate::design::app_palette;
use crate::desktop::Action::*;
use iced::keyboard::{Key, Modifiers, key::Named};

#[test]
fn print_preview_is_paginated_read_only_and_revision_scoped() {
    let rt = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let mut app = boot(None, false);
    let source = "any document λ\n".repeat(101);
    paste(&mut app, &source);
    let open = || Msg::Key(Key::Character("p".into()), Modifiers::CTRL);
    let stale = workloads::completion(&rt, app.update(open()));
    edit(&mut app, ed::Edit::Insert('x'));
    send(&mut app, stale);
    assert!(app.desktop.preview.is_none());
    let original = app.tab().source();
    let ready = workloads::completion(&rt, app.update(open()));
    send(&mut app, ready);
    assert!(app.desktop.preview.is_some());
    let mut w = Window::new(&app);
    let first = w.paint(&app);
    send(
        &mut app,
        Msg::Key(Key::Named(Named::PageDown), Modifiers::empty()),
    );
    let second = w.paint(&app);
    assert!(first.data() != second.data());
    send(&mut app, Msg::Desktop(Print));
    send(&mut app, Msg::Quit);
    assert!(!app.quitting);
    send(&mut app, Msg::Desktop(Printed(Ok(false))));
    assert!(app.desktop.preview.is_some());
    send(
        &mut app,
        Msg::Key(Key::Named(Named::Escape), Modifiers::empty()),
    );
    assert!(app.desktop.preview.is_none());
    assert_eq!(app.tab().source(), original);
}

#[test]
fn dictionary_header_stays_reachable_after_scrolling_and_escape_goes_back() {
    let mut app = boot(None, false);
    let mut w = Window::new(&app);
    app.prefs.ignored = (0..80).map(|i| format!("example{i}")).collect();
    send(&mut app, Msg::Panel(Panel::Settings));
    w.paint(&app);
    let wheel = |w: &mut Window, app: &mut App| {
        w.pointer(
            app,
            Point::new(950., 450.),
            Mouse::WheelScrolled {
                delta: iced::mouse::ScrollDelta::Lines { x: 0., y: -10. },
            },
        );
    };
    wheel(&mut w, &mut app);
    let offset = app.settings_scroll;
    assert!(offset > 0.);
    send(&mut app, Msg::Desktop(Dictionary));
    let before = w.paint(&app);
    wheel(&mut w, &mut app);
    let after = w.paint(&app);
    assert_ne!(before.data(), after.data());
    assert_eq!(app.settings_scroll, offset);
    click(&mut w, &mut app, 804., 110.);
    assert_eq!(app.panel, Some(Panel::Settings));
    assert!(!app.desktop.dictionary);
    assert_eq!(app.settings_scroll, offset);
    send(&mut app, Msg::Desktop(Dictionary));
    send(&mut app, Msg::Menu(Menu::Tools));
    let escape = || Msg::Key(Key::Named(Named::Escape), Modifiers::empty());
    send(&mut app, escape());
    assert!(app.desktop.dictionary && app.menu.is_none());
    send(&mut app, escape());
    assert!(!app.desktop.dictionary);
    assert_eq!(app.panel, Some(Panel::Settings));
    assert_eq!(app.settings_scroll, offset);
    send(&mut app, Msg::Desktop(Dictionary));
    click(&mut w, &mut app, 1050., 110.);
    assert_eq!(app.panel, None);
    assert!(!app.desktop.dictionary);
    assert_eq!(app.prefs.ignored.len(), 80);
}

#[test]
fn theme_accent_and_dictionary_changes_round_trip() {
    let mut app = boot(None, false);
    send(&mut app, Msg::Desktop(Follow));
    send(&mut app, Msg::Desktop(Tone(iced::theme::Mode::Dark)));
    assert!(app.prefs.dark);
    send(&mut app, Msg::SetDark(false));
    send(&mut app, Msg::Desktop(Tone(iced::theme::Mode::Dark)));
    assert!(!app.prefs.dark && !app.prefs.follow_system);
    send(&mut app, Msg::Desktop(AppColor(5)));
    send(&mut app, Msg::Desktop(Accent(2)));
    assert_ne!(
        app_palette(false, 0, 2).accent,
        app_palette(false, 0, 0).accent
    );
    send(&mut app, Msg::Desktop(Dictionary));
    let mut w = Window::new(&app);
    w.paint(&app);
    for word in ["NoteStackX", "notestackx", "two words"] {
        send(&mut app, Msg::Desktop(Query(word.into())));
        send(&mut app, Msg::Desktop(Add));
    }
    assert_eq!(app.prefs.ignored, ["NoteStackX"]);
    let r: Preferences = serde_json::from_str(&serde_json::to_string(&app.prefs).unwrap()).unwrap();
    assert_eq!(r.accent, 2);
    assert_eq!(r.app_color, 5);
    let old: Preferences = serde_json::from_str(r#"{"accent":3}"#).unwrap();
    assert_eq!((old.app_color, old.accent), (0, 3));
    assert_eq!(r.ignored, ["NoteStackX"]);
    app.tab_mut().inspected = Some(0);
    send(&mut app, Msg::Desktop(Forget("NoteStackX".into())));
    assert!(app.tab().inspected.is_none() && app.prefs.ignored.is_empty());
    send(&mut app, Msg::BackToSettings);
    assert_eq!(app.panel, Some(Panel::Settings));
    assert!(!app.desktop.dictionary);
    w.paint(&app);
}

#[test]
fn unavailable_native_integrations_do_not_change_documents() {
    let rt = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let mut app = boot(None, false);
    send(&mut app, Msg::Desktop(Shortcut));
    assert!(!app.prefs.quick_note);
    send(&mut app, Msg::Desktop(Capture));
    assert_eq!(app.tabs.len(), 1);
    let result = workloads::completion(&rt, app.update(Msg::Desktop(Register(true))));
    assert!(matches!(result, Msg::Desktop(Registered(true, Err(_)))));
    send(&mut app, result);
    assert!(!app.tab().history.dirty());
}

#[test]
fn markdown_and_rich_preview_keep_original_edits_and_can_show_plain_source() {
    let rt = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let mut app = boot(None, false);
    send(&mut app, Msg::Language("md"));
    paste(
        &mut app,
        "# Heading

Some **bold** and *italic* text.",
    );
    let escape = || Msg::Key(Key::Named(Named::Escape), Modifiers::empty());
    let mut w = Window::new(&app);
    for rich in [false, true] {
        if rich {
            send(&mut app, Msg::Rich(crate::rich::Action::Copy));
        }
        let original = app.tab().source();
        let revision = app.tab().history.revision;
        let prepared = workloads::completion(&rt, app.update(Msg::Desktop(Preview)));
        send(&mut app, prepared);
        assert!(app.desktop.preview.is_some());
        let styled = w.paint(&app);
        send(&mut app, escape());
        assert!(app.desktop.preview.is_none());
        let prepared = workloads::completion(&rt, app.update(Msg::Desktop(TextPreview)));
        send(&mut app, prepared);
        assert!(app.desktop.preview.is_some());
        let source = w.paint(&app);
        assert!(styled.data() != source.data());
        send(&mut app, escape());
        assert_eq!(app.tab().source(), original);
        assert_eq!(app.tab().history.revision, revision);
    }
}

#[test]
fn about_panel_returns_to_settings_and_checks_are_opt_in() {
    use crate::updates::Action as U;
    let mut app = boot(None, false);
    assert!(!app.prefs.check_updates);
    let mut w = Window::new(&app);
    send(&mut app, Msg::Panel(Panel::Settings));
    send(&mut app, Msg::SettingsScroll(120.));
    send(&mut app, Msg::Updates(U::Show));
    assert!(app.can_go_back_to_settings());
    w.paint(&app);
    click(&mut w, &mut app, 804., 110.);
    assert!(!app.updates.visible);
    assert_eq!(app.settings_scroll, 120.);
    send(&mut app, Msg::Updates(U::Show));
    send(&mut app, Msg::Updates(U::Auto));
    assert!(app.prefs.check_updates);
    send(&mut app, Msg::Updates(U::License));
    w.paint(&app);
    send(
        &mut app,
        Msg::Key(Key::Named(Named::Escape), Modifiers::empty()),
    );
    assert!(!app.updates.visible);
    let mut private = boot(None, true);
    for action in [U::Auto, U::Apply] {
        send(&mut private, Msg::Updates(action));
    }
    assert!(!private.prefs.check_updates && !private.updates.applying());
}

#[test]
fn available_notes_expand_and_collapse_without_losing_the_offer() {
    use crate::updates::{Action as U, NotesPanel};
    use nsx_application::updates::{Build, latest};
    let mut app = boot(None, false);
    let mut window = Window::new(&app);
    let feed = serde_json::json!([{
        "tag_name":"v99.0.0","published_at":"2026-01-01","draft":false,"prerelease":false,
        "body":"## Highlights\n- Open PDFs in separate windows.\n- Spot file types by their icons.\n- Load previews in the background.\n- Jump directly to a page.\n- Print a page range.\n## Before updating\nSave your work before restarting.\n## Full release notes\nMore details.",
        "assets":[{"id":17,"name":"NoteStackX.exe","state":"uploaded","size":21000000,"digest":format!("sha256:{}","a".repeat(64))}]
    }]);
    let release = latest(feed.to_string().as_bytes(), Build::Standard)
        .unwrap()
        .map(Arc::new);
    for action in [U::Show, U::Check, U::Checked(1, Ok(release))] {
        send(&mut app, Msg::Updates(action));
    }
    let compact = window.paint(&app);
    let toggle = || Msg::Updates(U::ToggleNotes(NotesPanel::Available));
    send(&mut app, toggle());
    let expanded = window.paint(&app);
    assert!(compact.data() != expanded.data());
    send(&mut app, toggle());
    assert!(compact.data() == window.paint(&app).data());
    send(&mut app, Msg::Updates(U::Fetch));
    assert!(app.updates.downloading());
}

#[test]
fn updates_reject_stale_results_and_require_explicit_application() {
    use crate::updates::Action as U;
    use nsx_application::updates::{Build, Prepared, latest};
    use std::sync::atomic::{AtomicBool, Ordering};
    #[derive(Debug)]
    struct Mock(AtomicBool);
    impl Prepared for Mock {
        fn apply(&self) -> Result<(), String> {
            self.0.store(true, Ordering::SeqCst);
            Ok(())
        }
    }
    let rt = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let mut app = boot(None, false);
    paste(&mut app, "draft");
    let mut w = Window::new(&app);
    let raw = serde_json::json!([{"tag_name":"v99.0.0","published_at":"2026-01-01","draft":false,"prerelease":false,
        "body":"Release notes","assets":[{"id":17,"name":"NoteStackX.exe","state":"uploaded","size":50,"digest":format!("sha256:{}","a".repeat(64))}]}]);
    let release = latest(raw.to_string().as_bytes(), Build::Standard)
        .unwrap()
        .map(Arc::new);
    let file = Arc::new(Mock(AtomicBool::new(false)));
    let action = |u| Msg::Updates(u);
    send(&mut app, action(U::Show));
    send(&mut app, action(U::Check));
    send(&mut app, action(U::Checked(0, Ok(release.clone()))));
    send(&mut app, action(U::Fetch));
    assert!(!app.updates.downloading());
    send(&mut app, action(U::Checked(1, Ok(release))));
    w.paint(&app);
    send(&mut app, action(U::Fetch));
    assert!(app.updates.downloading());
    send(&mut app, action(U::Fetched(1, Ok(file.clone()))));
    assert!(app.updates.downloading());
    send(&mut app, action(U::Fetched(2, Ok(file.clone()))));
    w.paint(&app);
    assert!(!file.0.load(Ordering::SeqCst));
    let done = workloads::completion(&rt, app.update(action(U::Apply)));
    assert!(app.updates.applying());
    send(&mut app, Msg::Quit);
    assert!(!app.quitting);
    send(&mut app, done);
    assert!(file.0.load(Ordering::SeqCst));
    assert!(!app.updates.applying());
    assert_eq!(app.tab().source(), "draft");
    assert!(app.tab().history.dirty());
}
