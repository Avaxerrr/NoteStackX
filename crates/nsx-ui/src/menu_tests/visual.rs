use super::*;

fn setup(md: &str) -> App {
    let mut app = boot(None, false);
    send(&mut app, Msg::New(true));
    paste(&mut app, md);
    app.tab_mut().locate(md, 0, 0);
    send(&mut app, Msg::Tick);
    assert!(app.visual.is_some());
    app
}

#[test]
fn visual_edits_preserve_source_history_and_unaffected_markup() {
    let source = "# Garden\n\n**Red** and _green_ leaves 🌱.\n\n![Plan](figures/plan.png)";
    let mut app = setup(source);
    let mut w = Window::new(&app);
    w.paint(&app);
    let t = &app.visual.as_ref().unwrap().tab;
    assert_eq!(t.source(), "Garden\n\nRed and green leaves 🌱.\n\n▧Plan");
    assert_eq!(t.rich.as_ref().unwrap().at(0), Default::default());
    assert_eq!(t.headings.as_ref().unwrap().get(&0), Some(&1));
    assert_eq!(app.tab().source(), source);
    let pos = source.find("Red").unwrap() + 1;
    app.tab_mut().locate(source, pos, pos);
    send(&mut app, Msg::Tick);
    edit(&mut app, ed::Edit::Insert('é'));
    w.paint(&app);
    let expected = source.replace("Red", "Réed");
    assert_eq!(app.tab().source(), expected);
    let snapshot = app.tab().snapshot();
    assert_eq!(snapshot.text, expected);
    assert!(snapshot.rich.is_none());
    send(&mut app, Msg::Undo(false));
    assert_eq!(app.tab().source(), source);
    send(&mut app, Msg::Undo(true));
    assert_eq!(app.tab().source(), expected);
    send(&mut app, Msg::Mode(Mode::Source));
    assert!(app.visual.is_none());
    assert_eq!(app.tab().source(), expected);
}

#[test]
fn visual_selection_and_keyboard_formatting_use_source_offsets() {
    let mut app = setup("**one** two");
    send(&mut app, Msg::Edit(ed::Action::Move(ed::Motion::End)));
    for _ in 0..3 {
        send(&mut app, Msg::Edit(ed::Action::Select(ed::Motion::Left)));
    }
    assert_eq!(app.tab().buffer.selection().as_deref(), Some("two"));
    send(&mut app, Msg::Format(Format::Italic));
    assert_eq!(app.tab().source(), "**one** _two_");
    assert_eq!(app.visual.as_ref().unwrap().tab.source(), "one two");
    paste(&mut app, "deux");
    assert_eq!(app.tab().source(), "**one** _deux_");
    send(&mut app, Msg::Edit(ed::Action::SelectAll));
    edit(&mut app, ed::Edit::Delete);
    assert_eq!(app.tab().source(), "");
    send(&mut app, Msg::Undo(false));
    assert_eq!(app.tab().source(), "**one** _deux_");
}

#[test]
fn visual_fallback_keeps_large_files_and_other_tabs_intact() {
    let s = "a".repeat(262145);
    let mut app = boot(None, false);
    send(&mut app, Msg::New(true));
    paste(&mut app, &s);
    send(&mut app, Msg::Visual);
    assert!(app.visual.is_none());
    assert_eq!(app.tab().source(), s);
    let mut app = setup("**title**");
    send(&mut app, Msg::Edit(ed::Action::Move(ed::Motion::End)));
    paste(&mut app, &s);
    assert!(app.visual.is_none());
    assert!(app.tab().source().contains(&s));
    send(&mut app, Msg::Undo(false));
    assert_eq!(app.tab().source(), "**title**");
    let mut app = setup("**abc**");
    send(&mut app, Msg::New(false));
    assert!(app.visual.is_none());
}

#[test]
fn deleting_the_glyph_and_replacing_an_image_are_reversible() {
    let original = "![Plan](sub/plan.png)";
    let mut app = setup(original);
    edit(&mut app, ed::Edit::Delete);
    assert_eq!(app.tab().source(), "Plan");
    assert_eq!(app.visual.as_ref().unwrap().tab.source(), "Plan");
    edit(&mut app, ed::Edit::Insert('a'));
    assert_eq!(app.tab().source(), "aPlan");
    send(&mut app, Msg::Undo(false));
    send(&mut app, Msg::Undo(false));
    assert_eq!(app.tab().source(), original);
    send(&mut app, Msg::Edit(ed::Action::SelectAll));
    paste(&mut app, "new");
    assert_eq!(app.tab().source(), "new");
    send(&mut app, Msg::Undo(false));
    assert_eq!(app.tab().source(), original);
}
#[test]
fn visual_format_and_type_with_no_selection_does_not_create_a_rule() {
    let mut app = setup("");
    send(&mut app, Msg::Format(Format::Bold));
    for c in "Hello".chars() {
        edit(&mut app, ed::Edit::Insert(c));
    }
    assert_eq!(app.tab().source(), "**Hello**");
    edit(&mut app, ed::Edit::Insert(' '));
    assert_eq!(app.tab().source(), "**Hello** ");
}
#[test]
fn visual_toolbar_is_clickable_and_renders_a_cached_markdown_image() {
    let mut app = setup("Heading\n\n![Logo](logo.png)\n\nCaption");
    let mut w = Window::new(&app);
    click(&mut w, &mut app, 886., 105.);
    assert!(app.visual.is_none());
    let image = iced::widget::image::Handle::from_rgba(2, 2, [10, 211, 43, 255].repeat(4));
    app.tab_mut().pictures.push(("logo.png".into(), image));
    click(&mut w, &mut app, 886., 105.);
    let visual = &app.visual.as_ref().unwrap().tab;
    assert_eq!(visual.rich.as_ref().unwrap().positions.get(&0), Some(&2));
    let pix = w.paint(&app);
    assert!(pix.data().as_chunks::<4>().0.contains(&[10, 211, 43, 255]));
}

fn shown(app: &App) -> String {
    app.visual
        .as_ref()
        .expect("still editing visually")
        .tab
        .source()
}
fn end(app: &mut App) {
    send(app, Msg::Edit(ed::Action::Move(ed::Motion::End)))
}

#[test]
fn checkbox_click_is_undoable_and_enter_continues_then_exits_lists() {
    let mut app = setup("- [ ] **Read**");
    let mut w = Window::new(&app);
    w.paint(&app);
    assert_eq!(shown(&app), "☐ Read");
    let check = {
        let v = app.visual.as_ref().unwrap();
        let e = v.tab.rendered.borrow().as_ref().unwrap().upgrade().unwrap();
        let buf = e.buffer();
        let run = buf.layout_runs().next().unwrap();
        let g = run.glyphs.iter().find(|g| g.start == 0).unwrap();
        g.x + g.w / 2.
    };
    click(&mut w, &mut app, 20. + check, 154.);
    assert_eq!(app.tab().source(), "- [x] **Read**");
    send(&mut app, Msg::Undo(false));
    assert_eq!(shown(&app), "☐ Read");
    send(&mut app, Msg::Format(Format::ToggleTask));
    end(&mut app);
    edit(&mut app, ed::Edit::Enter);
    assert_eq!(app.tab().source(), "- [x] **Read**\n- [ ] ");
    edit(&mut app, ed::Edit::Enter);
    assert_eq!(app.tab().source(), "- [x] **Read**\n");
    for (s, want) in [("9. Nine", "10. "), ("> Hello", "> "), ("* apple", "* ")] {
        let mut app = setup(s);
        end(&mut app);
        edit(&mut app, ed::Edit::Enter);
        assert_eq!(app.tab().source(), format!("{s}\n{want}"));
        edit(&mut app, ed::Edit::Backspace);
        assert_eq!(app.tab().source(), format!("{s}\n"));
    }
}

#[test]
fn table_headers_navigate_and_add_rows_without_exposing_the_rule() {
    let mut app = setup("");
    send(&mut app, Msg::Format(Format::Table));
    assert_eq!(shown(&app), "│ Column 1 │ Column 2 │\n│   │   │\n\n");
    assert_eq!(
        app.visual
            .as_ref()
            .unwrap()
            .tab
            .buffer
            .selection()
            .as_deref(),
        Some("Column 1")
    );
    paste(&mut app, "Plant");
    edit(&mut app, ed::Edit::Indent);
    assert_eq!(app.tab().buffer.selection().as_deref(), Some("Column 2"));
    paste(&mut app, "Count");
    edit(&mut app, ed::Edit::Indent);
    paste(&mut app, "🌵");
    edit(&mut app, ed::Edit::Indent);
    paste(&mut app, "2");
    let first = app.tab().source();
    assert_eq!(first, "| Plant | Count |\n| --- | --- |\n| 🌵  | 2  |\n\n");
    edit(&mut app, ed::Edit::Enter);
    assert!(app.tab().source().contains("2  |\n|   |   |"));
    send(&mut app, Msg::Undo(false));
    assert_eq!(app.tab().source(), first);
    Window::new(&app).paint(&app);
    let v = app.visual.as_ref().unwrap();
    let editor = v.tab.rendered.borrow().as_ref().unwrap().upgrade().unwrap();
    let buffer = editor.buffer();
    let rows = buffer
        .layout_runs()
        .take(2)
        .map(|run| {
            run.glyphs
                .iter()
                .filter(|g| run.text.get(g.start..g.end) == Some("│"))
                .map(|g| g.x.round() as i32)
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    assert_eq!(rows[0].len(), 3);
    assert_eq!(rows[0], rows[1]);
}

#[test]
fn fenced_code_edits_and_tab_round_trip_preserve_original_language_and_delimiters() {
    let src = "~~~rust\nlet x = 2;\n~~~\n\n**Text**";
    let mut app = setup(src);
    assert_eq!(shown(&app), "let x = 2;\n\nText");
    end(&mut app);
    edit(&mut app, ed::Edit::Enter);
    paste(&mut app, "*literal*");
    let expected = src.replace("2;", "2;\n*literal*");
    assert_eq!(app.tab().source(), expected);
    assert_eq!(shown(&app), "let x = 2;\n*literal*\n\nText");
    let id = app.tab().id;
    send(&mut app, Msg::New(false));
    send(&mut app, Msg::Select(id));
    assert_eq!(shown(&app), "let x = 2;\n*literal*\n\nText");
    send(&mut app, Msg::Mode(Mode::Source));
    assert_eq!(app.tab().source(), expected);
    let mut app = setup("");
    send(&mut app, Msg::Format(Format::Fence));
    assert_eq!(shown(&app), "");
    paste(&mut app, "a+b");
    assert_eq!(app.tab().source(), "```\na+b\n```");
    send(&mut app, Msg::Format(Format::Fence));
    assert_eq!(app.tab().source(), "a+b");
    send(&mut app, Msg::Undo(false));
    send(&mut app, Msg::Format(Format::ToggleTask));
    paste(&mut app, "next");
    assert_eq!(app.tab().source(), "```\na+b\n```\nnext");
    assert_eq!(shown(&app), "a+b\nnext");
}

#[test]
fn link_dialog_edit_cancel_and_unlink_keep_surrounding_markdown() {
    use crate::visual::Input;
    let mut app = setup("Garden");
    send(&mut app, Msg::Edit(ed::Action::SelectAll));
    send(&mut app, Msg::Format(Format::Link));
    Window::new(&app).paint(&app);
    send(
        &mut app,
        Msg::EditLink(Input::Destination("pages/tea.md".into())),
    );
    send(&mut app, Msg::Confirm);
    assert_eq!(shown(&app), "Garden");
    assert_eq!(app.tab().source(), "[Garden](pages/tea.md)");
    edit(&mut app, ed::Edit::Insert('!'));
    assert_eq!(app.tab().source(), "[Garden](pages/tea.md)!");
    send(&mut app, Msg::Edit(ed::Action::Move(ed::Motion::Left)));
    send(&mut app, Msg::Format(Format::Link));
    send(&mut app, Msg::EditLink(Input::Label("Tea".into())));
    send(&mut app, Msg::Dismiss);
    assert_eq!(shown(&app), "Garden!");
    send(&mut app, Msg::Format(Format::Link));
    send(&mut app, Msg::EditLink(Input::Label("茶".into())));
    send(&mut app, Msg::Confirm);
    assert_eq!(app.tab().source(), "[茶](pages/tea.md)!");
    send(&mut app, Msg::Edit(ed::Action::Move(ed::Motion::Left)));
    send(&mut app, Msg::Format(Format::Link));
    send(&mut app, Msg::EditLink(Input::Unlink));
    assert_eq!(app.tab().source(), "茶!");
    send(&mut app, Msg::Undo(false));
    assert_eq!(app.tab().source(), "[茶](pages/tea.md)!");
}
#[test]
fn visual_picture_deletes_only_clicked_reference_then_undo_restores_it() {
    let src = "![First](local.png)\n![Second](local.png)";
    let mut app = setup(src);
    let color = [132, 214, 81, 255];
    let img = iced::widget::image::Handle::from_rgba(72, 64, color.repeat(72 * 64));
    app.tab_mut().pictures.push(("local.png".into(), img));
    send(&mut app, Msg::Tick);
    let mut w = Window::new(&app);
    let frame = w.paint(&app);
    let at = frame
        .data()
        .as_chunks::<4>()
        .0
        .iter()
        .rposition(|a| *a == color)
        .unwrap();
    click(
        &mut w,
        &mut app,
        (at % 1080) as f32 - 30.,
        (at / 1080) as f32 - 30.,
    );
    assert_eq!(app.selected_picture(), Some(1));
    edit(&mut app, ed::Edit::Delete);
    assert_eq!(app.tab().source(), "![First](local.png)\n");
    assert!(app.selected_picture().is_none());
    send(&mut app, Msg::Undo(false));
    assert_eq!(app.tab().source(), src);
    assert_eq!(shown(&app), "▧First\n▧Second");
}

#[test]
fn toolbar_waits_for_typing_and_can_end_emphasis() {
    let mut app = setup("");
    send(&mut app, Msg::Format(Format::Bold));
    assert_eq!(app.tab().source(), "");
    assert!(app.visual.as_ref().unwrap().active(Format::Bold));
    send(&mut app, Msg::Format(Format::Italic));
    edit(&mut app, ed::Edit::Insert('茶'));
    assert_eq!(app.tab().source(), "**_茶_**");
    assert_eq!(shown(&app), "茶");
    let mut app = setup("**Tea**");
    end(&mut app);
    send(&mut app, Msg::Format(Format::Bold));
    edit(&mut app, ed::Edit::Insert('!'));
    assert_eq!(app.tab().source(), "**Tea**!");
}

#[test]
fn spelling_ranges_ignore_hidden_destinations_and_use_rendered_offsets() {
    let src = "# **Helllo** [world](misspellt)";
    let mut app = setup(src);
    let words = ["Helllo", "misspellt"]
        .into_iter()
        .map(|word| {
            let i = src.find(word).unwrap();
            Spelling {
                range: i..i + word.len(),
                word: word.into(),
                suggestions: vec![],
            }
        })
        .collect();
    let msg = Msg::ContextChecked(
        app.tab().id,
        app.tab().history.revision,
        app.prefs.spell_language.clone(),
        Ok(words),
    );
    send(&mut app, msg);
    assert_eq!(app.tab().spelling.len(), 2);
    let v = &app.visual.as_ref().unwrap().tab;
    assert_eq!(v.spelling.len(), 1);
    assert_eq!(v.spelling[0].range, 0..6);
    assert_eq!(v.spelling_lines, [0]);
}

#[test]
fn heading_backspace_and_invalid_link_are_safe() {
    let mut app = setup("# Title\n\nBody");
    send(&mut app, Msg::Edit(ed::Action::Move(ed::Motion::Home)));
    edit(&mut app, ed::Edit::Backspace);
    assert_eq!(app.tab().source(), "Title\n\nBody");
    send(&mut app, Msg::Format(Format::Link));
    send(
        &mut app,
        Msg::EditLink(crate::visual::Input::Destination("a)bad(".into())),
    );
    send(&mut app, Msg::Confirm);
    assert!(matches!(app.prompt, Some(Prompt::Link(_))));
    send(&mut app, Msg::Dismiss);
    assert_eq!(app.tab().source(), "Title\n\nBody");
    send(&mut app, Msg::Undo(false));
    assert_eq!(app.tab().source(), "# Title\n\nBody");
}

#[test]
fn mixed_visual_note_counts_visible_text_and_keeps_original_markdown() {
    let src = "# Field notes\n\nThe **morning** walk was _quiet_. See the [trail map](map.md).\n\n## Before we leave\n- [x] Pack water\n- [ ] Charge the camera\n\n| Location | Time | Distance |\n| --- | --- | --- |\n| River path | 8 am | 3 km |\n| North ridge | 10 am | 4 km |\n\n> Meet at the station.\n\n~~~rust\nlet distance = 3 + 4;\n~~~\n\n---\n\nBring a notebook.";
    let mut app = setup(src);
    app.prefs.dark = true;
    send(&mut app, Msg::Tick);
    let mut w = Window::new(&app);
    w.paint(&app);
    let v = &app.visual.as_ref().unwrap().tab;
    assert_eq!(v.words, 47);
    assert_eq!(v.chars, v.source().chars().count());
    assert_eq!(v.source().lines().nth(5), Some("☑ Pack water"));
    assert_eq!(v.source().lines().nth(6), Some("☐ Charge the camera"));
    assert_eq!(app.tab().source(), src);
}

#[test]
fn opening_markdown_renders_on_the_first_frame_and_restores_editable_source() {
    let src = "# Tea\n\n**Green** and *black*.\n";
    let mut app = boot(None, false);
    let note = file("sample.md");
    send(
        &mut app,
        Msg::Loaded(
            note.path.clone(),
            Ok(Loaded {
                rich: None,
                file: note,
                text: src.into(),
            }),
            None,
        ),
    );
    assert_eq!(shown(&app), "Tea\n\nGreen and black.\n");
    assert!(!app.tab().history.dirty());
    let mut w = Window::new(&app);
    w.paint(&app);
    let id = app.tab().id;
    let pos = src.find("Green").unwrap() + 2;
    app.tab_mut().locate(src, pos, pos);
    send(&mut app, Msg::Tick);
    edit(&mut app, ed::Edit::Insert('é'));
    let expected = src.replace("Green", "Gréeen");
    assert_eq!(app.tab().source(), expected);
    send(&mut app, Msg::Mode(Mode::Source));
    assert!(app.visual.is_none());
    send(&mut app, Msg::New(false));
    assert!(app.visual.is_none());
    send(&mut app, Msg::Select(id));
    assert!(app.visual.is_none());
    let session = Session {
        version: 1,
        tabs: vec![app.tab().snapshot()],
        active: 0,
        archive: Default::default(),
        prefs: app.prefs.clone(),
    };
    let mut restored = boot(Some(serde_json::to_string(&session).unwrap()), false);
    assert_eq!(shown(&restored), "Tea\n\nGréeen and black.\n");
    edit(&mut restored, ed::Edit::Backspace);
    assert_eq!(restored.tab().source(), src);
}

#[test]
fn typing_markdown_hides_completed_syntax_and_preserves_literal_source() {
    for (source, display) in [
        ("# Hello", "Hello"),
        ("**Hello**", "Hello"),
        ("**Hello** world", "Hello world"),
        ("**Hello**!", "Hello!"),
        ("_Hello_ and ~~goodbye~~", "Hello and goodbye"),
        ("- [ ] Read", "☐ Read"),
        ("[Read](guide.md) now", "Read now"),
        ("## Notes\n\n**One** and *two*.", "Notes\n\nOne and two."),
        ("`x + 1`", "x + 1"),
        ("```rust\nlet a = 1;\n```", "let a = 1;"),
    ] {
        let mut app = boot(None, false);
        send(&mut app, Msg::New(true));
        assert_eq!(shown(&app), "");
        let mut w = Window::new(&app);
        for (i, c) in source.char_indices() {
            edit(
                &mut app,
                if c == '\n' {
                    ed::Edit::Enter
                } else {
                    ed::Edit::Insert(c)
                },
            );
            w.paint(&app);
            assert_eq!(app.tab().source(), source[..i + c.len_utf8()]);
        }
        assert_eq!(shown(&app), display);
        send(&mut app, Msg::Mode(Mode::Source));
        assert_eq!(app.tab().source(), source);
    }
}

#[test]
fn optional_markdown_views_toggle_off_without_editing_the_note() {
    let mut app = setup("# Heading\n\n**text**");
    let initial = app.tab().history.revision;
    let mut w = Window::new(&app);
    for (x, m) in [
        (886., Mode::Source),
        (940., Mode::Split),
        (1015., Mode::Preview),
    ] {
        w.paint(&app);
        click(&mut w, &mut app, x, 105.);
        assert!(app.visual.is_none());
        assert_eq!(app.tab().mode, m);
        w.paint(&app);
        click(&mut w, &mut app, x, 105.);
        assert_eq!(shown(&app), "Heading\n\ntext");
        assert_eq!(app.tab().history.revision, initial);
    }
}

#[test]
fn changing_language_and_formatting_fresh_notes_start_direct_editing() {
    let mut app = boot(None, false);
    paste(&mut app, "**Plain**");
    assert!(app.visual.is_none());
    send(&mut app, Msg::Language("md"));
    assert_eq!(shown(&app), "Plain");
    send(&mut app, Msg::Language("txt"));
    assert!(app.visual.is_none());
    assert_eq!(app.tab().source(), "**Plain**");
    send(&mut app, Msg::New(false));
    send(&mut app, Msg::Format(Format::Bold));
    assert_eq!(shown(&app), "");
    edit(&mut app, ed::Edit::Insert('字'));
    assert_eq!(shown(&app), "字");
    assert_eq!(app.tab().source(), "**字**");
}

#[test]
fn first_click_and_keystroke_edit_the_rendered_markdown_in_place() {
    use iced::keyboard::{
        Key, Modifiers,
        key::{Code, Physical},
    };
    let mut app = boot(None, false);
    let note = file("hello.md");
    send(
        &mut app,
        Msg::Loaded(
            note.path.clone(),
            Ok(Loaded {
                rich: None,
                file: note,
                text: "# Hello\n\n**Tea**".into(),
            }),
            None,
        ),
    );
    let mut w = Window::new(&app);
    w.paint(&app);
    let point = {
        let t = &app.visual.as_ref().unwrap().tab;
        let editor = t.rendered.borrow().as_ref().unwrap().upgrade().unwrap();
        let run = editor.buffer().layout_runs().nth(2).unwrap();
        let g = &run.glyphs[1];
        Point::new(20. + g.x + g.w * 0.2, 153. + run.line_top)
    };
    click(&mut w, &mut app, point.x, point.y);
    let key = Key::Character("r".into());
    w.event(
        &mut app,
        point,
        Event::Keyboard(iced::keyboard::Event::KeyPressed {
            modified_key: key.clone(),
            key,
            physical_key: Physical::Code(Code::KeyR),
            modifiers: Modifiers::empty(),
            location: iced::keyboard::Location::Standard,
            text: Some("r".into()),
            repeat: false,
        }),
    );
    assert_eq!(shown(&app), "Hello\n\nTrea");
    assert_eq!(app.tab().source(), "# Hello\n\n**Trea**");
    send(&mut app, Msg::Undo(false));
    assert_eq!(shown(&app), "Hello\n\nTea");
}

#[test]
fn large_markdown_opens_as_source_and_can_leave_read_only_preview() {
    let mut app = boot(None, false);
    let note = file("long.md");
    let original = "a".repeat(262145);
    send(
        &mut app,
        Msg::Loaded(
            note.path.clone(),
            Ok(Loaded {
                rich: None,
                file: note,
                text: original.clone(),
            }),
            None,
        ),
    );
    assert!(app.visual.is_none());
    send(&mut app, Msg::Mode(Mode::Preview));
    send(&mut app, Msg::Mode(Mode::Preview));
    assert_eq!(app.tab().mode, Mode::Source);
    assert!(app.visual.is_none());
    assert_eq!(app.tab().source(), original);
    assert!(!app.tab().history.dirty());
}

#[test]
fn reading_mode_preserves_preview_typography_and_source() {
    let src = "# Field notes\n\nThe **morning** walk was _quiet_.";
    for (dark, scale) in [(false, 1.), (true, 1.5)] {
        let mut app = setup(src);
        app.prefs.dark = dark;
        send(&mut app, Msg::Tick);
        let p = crate::design::app_palette(dark, app.prefs.app_color, app.prefs.accent);
        let mut w = Window::new(&app);
        for mode in [Mode::Preview, Mode::Split] {
            send(&mut app, Msg::Mode(mode));
            let pix = w.paint_scaled(&app, SIZE, scale);
            let left = if mode == Mode::Split { 540. } else { 0. };
            let mut rows = 0;
            for y in (145. * scale) as u32..(195. * scale) as u32 {
                let mut ink = false;
                for x in ((left + 18.) * scale) as u32..((left + 260.) * scale) as u32 {
                    let i = ((y * pix.width() + x) * 4) as usize;
                    if pix.data()[i..i + 4]
                        .iter()
                        .zip(p.ink.into_rgba8())
                        .all(|(&a, b)| a.abs_diff(b) <= 10)
                    {
                        ink = true;
                        break;
                    }
                }
                rows += usize::from(ink);
            }
            assert!(
                rows as f32 >= 19. * scale,
                "Expected full-size preview heading in {mode:?}, got {rows} rows"
            );
            assert_eq!(app.tab().source(), src);
        }
    }
}

#[test]
fn view_menu_reading_mode_is_read_only_and_easy_to_exit() {
    use iced::keyboard::{Key, Modifiers, key::Named};
    let original = "**Tea**";
    let mut app = setup(original);
    let mut w = Window::new(&app);
    w.paint(&app);
    click(&mut w, &mut app, 172., 64.);
    assert_eq!(app.menu, Some(Menu::View));
    w.paint(&app);
    click(&mut w, &mut app, 213., 166.);
    assert_eq!(app.tab().mode, Mode::Preview);
    let before = app.tab().history.revision;
    for msg in [
        Msg::Format(Format::Italic),
        Msg::Undo(false),
        Msg::DuplicateLine,
        Msg::Paste,
        Msg::Replace(true),
    ] {
        send(&mut app, msg);
    }
    edit(&mut app, ed::Edit::Insert('x'));
    assert_eq!(app.tab().history.revision, before);
    assert_eq!(app.tab().source(), original);
    assert_eq!(app.tab().mode, Mode::Preview);
    w.paint(&app);
    click(&mut w, &mut app, 1015., 105.);
    assert_eq!(shown(&app), "Tea");
    for msg in [
        Msg::Key(Key::Named(Named::Escape), Modifiers::empty()),
        Msg::Key(Key::Character("m".into()), Modifiers::CTRL | Modifiers::ALT),
    ] {
        send(&mut app, Msg::Mode(Mode::Preview));
        send(&mut app, msg);
        assert_eq!(shown(&app), "Tea");
    }
}

#[test]
fn document_style_matches_reader_and_is_independent_of_accent() {
    let src = "# NoteStackX\n\nOrdinary text and **strong words**.\n\n## Start here\n\nOpen `dist` with [Visual](https://example.org) or **Ctrl+O**.\n\nMore paragraphs with some _emphasis_.";
    for (dark, scale) in [(false, 1.), (true, 1.5)] {
        let mut app = setup(src);
        app.prefs.dark = dark;
        app.prefs.accent = 2;
        send(&mut app, Msg::Tick);
        let mut w = Window::new(&app);
        let edit = w.paint_scaled(&app, SIZE, scale);
        app.prefs.accent = 4;
        send(&mut app, Msg::Tick);
        let changed = w.paint_scaled(&app, SIZE, scale);
        send(&mut app, Msg::Mode(Mode::Preview));
        let read = w.paint_scaled(&app, SIZE, scale);
        let document = |img: &tiny_skia::Pixmap| {
            let width = img.width() as usize;
            img.data()
                .chunks_exact(width * 4)
                .take((500. * scale) as usize)
                .skip((135. * scale) as usize)
                .flat_map(|row| {
                    row[(19. * scale) as usize * 4..(950. * scale) as usize * 4]
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .copied()
                })
                .collect::<Vec<_>>()
        };
        let edited = document(&edit);
        assert!(
            edited == document(&changed),
            "Accent changed Markdown content"
        );
        let reader = document(&read);
        let style = crate::markdown_style::style(dark);
        let iced::Background::Color(code) = style.inline_code_highlight.background else {
            panic!()
        };
        for color in [style.link_color, code] {
            let pixels = |img: &[[u8; 4]]| {
                img.iter()
                    .filter(|pixel| {
                        pixel
                            .iter()
                            .zip(color.into_rgba8())
                            .all(|(&a, b)| a.abs_diff(b) < 5)
                    })
                    .count()
            };
            assert!(
                pixels(&reader) > 10 && pixels(&edited) > 10,
                "Missing Markdown color {color:?}"
            );
        }
        // The editor and the block widgets round subpixel positions separately.
        // Compare each line of ink, allowing a pixel of rasterization variance.
        let paper = crate::design::app_palette(dark, app.prefs.app_color, app.prefs.accent)
            .paper
            .into_rgba8();
        let bounds = |img: &[[u8; 4]]| {
            let width = (950. * scale) as usize - (19. * scale) as usize;
            let mut lines = Vec::<[usize; 4]>::new();
            for (y, row) in img.chunks_exact(width).enumerate() {
                let ink =
                    |pixel: &[u8; 4]| pixel.iter().zip(paper).any(|(&a, b)| a.abs_diff(b) > 30);
                if let Some(x) = row.iter().position(ink) {
                    let right = row.iter().rposition(ink).unwrap();
                    if let Some(last) = lines.last_mut().filter(|l| y <= l[3] + 2) {
                        last[0] = last[0].min(x);
                        last[2] = last[2].max(right);
                        last[3] = y;
                    } else {
                        lines.push([x, y, right, y]);
                    }
                }
            }
            lines
        };
        let expected = bounds(&reader);
        let actual = bounds(&edited);
        assert_eq!(expected.len(), 5);
        assert_eq!(actual.len(), expected.len());
        assert!(
            actual
                .iter()
                .flatten()
                .zip(expected.iter().flatten())
                .all(|(a, b)| a.abs_diff(*b) <= 2),
            "{actual:?} vs {expected:?}"
        );
        assert_eq!(app.tab().source(), src);
    }
}

#[test]
fn variable_height_selection_and_caret_track_shaped_rows() {
    use iced::advanced::text::editor::{Editor as _, Selection};
    let src = "# A very long heading that will wrap to multiple lines at high zoom in this window\n\n## Another heading\n\nSome `code` in text.\n\n~~~rust\nlet x = 2;\n~~~";
    let mut app = setup(src);
    let mut w = Window::new(&app);
    for size in [16, 24, 14] {
        app.prefs.font_size = size;
        app.tab_mut()
            .locate(src, src.find("Some").unwrap(), src.find("Some").unwrap());
        send(&mut app, Msg::Tick);
        w.paint(&app);
        {
            let t = &app.visual.as_ref().unwrap().tab;
            let e = t.rendered.borrow().as_ref().unwrap().upgrade().unwrap();
            let runs = e.buffer().layout_runs().collect::<Vec<_>>();
            let Selection::Caret(point) = e.selection() else {
                panic!()
            };
            let body = runs.iter().find(|r| r.line_i == 4).unwrap();
            assert!((body.line_top - point.y).abs() < 0.1);
            let code = runs.iter().find(|r| r.line_i == 6).unwrap();
            assert_eq!(code.glyphs[0].font_size, size as f32 * 0.75);
            assert!(
                code.glyphs
                    .iter()
                    .any(|g| g.color_opt != code.glyphs[0].color_opt)
            );
        }
        send(&mut app, Msg::Edit(ed::Action::SelectAll));
        w.paint(&app);
        let t = &app.visual.as_ref().unwrap().tab;
        let e = t.rendered.borrow().as_ref().unwrap().upgrade().unwrap();
        let Selection::Range(rects) = e.selection() else {
            panic!()
        };
        let runs = e
            .buffer()
            .layout_runs()
            .filter(|r| !r.glyphs.is_empty())
            .collect::<Vec<_>>();
        assert_eq!(rects.len(), runs.len());
        for (r, run) in rects.iter().zip(&runs) {
            assert!((r.y - run.line_top).abs() < 0.1);
            assert_eq!(r.height, run.line_height);
        }
        assert_eq!(app.tab().source(), src);
    }
}
