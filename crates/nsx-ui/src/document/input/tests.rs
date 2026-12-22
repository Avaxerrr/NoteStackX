use super::*;

fn code(text: &str, cursor: usize, anchor: usize) -> Tab {
    Tab::from(
        1,
        Snapshot {
            text: text.into(),
            cursor,
            anchor,
            language: "rs".into(),
            ..Snapshot::default()
        },
    )
}
fn insert(t: &mut Tab, c: char) {
    t.configured_edit(Action::Edit(Edit::Insert(c)), &Preferences::default());
}

#[test]
fn nested_pairs_skip_only_generated_closers() {
    let mut t = code("", 0, 0);
    for c in "([\"🦀".chars() {
        insert(&mut t, c);
    }
    let rev = t.history.revision;
    for c in "\"])".chars() {
        insert(&mut t, c);
    }
    assert_eq!(t.source(), "([\"🦀\"])");
    assert_eq!(t.buffer.cursor().position.column, t.source().len());
    assert_eq!(rev, t.history.revision);
    let mut manual = code(")", 0, 0);
    insert(&mut manual, ')');
    assert_eq!(manual.source(), "))");
}

#[test]
fn backspace_in_empty_pair_is_one_undoable_edit() {
    let mut t = code("", 0, 0);
    insert(&mut t, '{');
    insert(&mut t, '[');
    t.configured_edit(Action::Edit(Edit::Backspace), &Preferences::default());
    assert_eq!("{}", t.source());
    t.step(false);
    assert_eq!("{[]}", t.source());
    assert_eq!(t.buffer.cursor().position.column, 2);
    t.step(true);
    assert_eq!("{}", t.source());

    let mut manual = code("()", 1, 1);
    manual.configured_edit(Action::Edit(Edit::Backspace), &Preferences::default());
    assert_eq!(manual.source(), ")");
}

#[test]
fn escaped_and_prose_typing_leave_input_literal() {
    for (text, c) in [("\\", '"'), ("don't", '\''), ("token", '\'')] {
        let mut t = code(text, text.len(), text.len());
        insert(&mut t, c);
        assert_eq!(t.source(), format!("{text}{c}"));
    }
    let mut t = Tab::from(1, Snapshot::default());
    insert(&mut t, '(');
    assert_eq!(t.source(), "(");
    let mut t = code("", 0, 0);
    t.configured_edit(
        Action::Edit(Edit::Insert('[')),
        &Preferences {
            auto_pairs: false,
            ..Default::default()
        },
    );
    assert_eq!(t.source(), "[");
}

#[test]
fn double_click_word_selection_wraps_and_replaces_correctly() {
    let mut tab = code("foo λambda bar", 7, 7);
    tab.edit(Action::SelectWord);
    assert_eq!(tab.buffer.selection().as_deref(), Some("λambda"));
    insert(&mut tab, '[');
    assert_eq!(tab.source(), "foo [λambda] bar");
    assert_eq!(tab.buffer.selection().as_deref(), Some("λambda"));
    tab.step(false);
    let paste = "ab\n".repeat(513);
    tab.edit(Action::Edit(Edit::Paste(Arc::new(paste.clone()))));
    assert_eq!(tab.source(), format!("foo {paste} bar"));
    tab.step(false);
    assert_eq!(tab.buffer.selection().as_deref(), Some("λambda"));
}

#[test]
fn selecting_text_preserves_multiline_direction_and_undo() {
    let src = "λone\n🥝a\nb";
    for (cursor, anchor) in [(2, 10), (10, 2)] {
        let mut t = code(src, cursor, anchor);
        insert(&mut t, '(');
        assert_eq!(t.source(), "λ(one\n🥝)a\nb");
        assert_eq!(t.buffer.selection().as_deref(), Some("one\n🥝"));
        assert_eq!(t.snapshot().cursor, cursor + 1);
        t.step(false);
        assert_eq!(t.source(), src);
        assert_eq!(t.snapshot().cursor, cursor);
    }
}

#[test]
fn configurable_indent_preserves_selected_lines_and_excludes_next_line() {
    let src = "one\nλ\nthree";
    for (spaces, unit) in [(true, "  "), (false, "\t")] {
        let mut t = code(src, 0, 7);
        let prefs = Preferences {
            tab_width: 2,
            insert_spaces: spaces,
            ..Default::default()
        };
        t.configured_edit(Action::Edit(Edit::Indent), &prefs);
        assert_eq!(t.source(), format!("{unit}one\n{unit}λ\nthree"));
        t.configured_edit(Action::Edit(Edit::Unindent), &prefs);
        assert_eq!(t.source(), src);
        assert_eq!((t.snapshot().cursor, t.snapshot().anchor), (0, 7));
        t.step(false);
        t.step(false);
        assert_eq!(t.source(), src);
    }
}

#[test]
fn indentation_changes_spaces_and_keeps_literal_tabs() {
    let mut t = code("\t", 1, 1);
    let mut prefs = Preferences {
        insert_spaces: true,
        tab_width: 3,
        ..Default::default()
    };
    t.configured_edit(Action::Edit(Edit::Indent), &prefs);
    // The existing tab advances to column eight, the next stop is nine.
    assert_eq!(t.source(), "\t ");
    prefs.tab_width = 4;
    t.configured_edit(Action::Edit(Edit::Indent), &prefs);
    assert_eq!(t.source(), "\t    ");
    prefs.insert_spaces = false;
    t.configured_edit(Action::Edit(Edit::Indent), &prefs);
    assert_eq!(t.source(), "\t    \t");
}

#[test]
fn enter_between_delimiters_adds_inner_and_outer_indent() {
    for (spaces, unit) in [(true, "  "), (false, "\t")] {
        let mut t = code("  {}", 3, 3);
        let prefs = Preferences {
            tab_width: 2,
            insert_spaces: spaces,
            ..Default::default()
        };
        t.configured_edit(Action::Edit(Edit::Enter), &prefs);
        assert_eq!(t.source(), format!("  {{\n  {unit}\n  }}"));
        assert_eq!(
            t.buffer.cursor().position,
            Position {
                line: 1,
                column: 2 + unit.len()
            }
        );
        t.step(false);
        assert_eq!(t.source(), "  {}");
    }
}
