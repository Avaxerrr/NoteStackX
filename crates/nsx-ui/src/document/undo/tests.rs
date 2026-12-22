use super::*;

fn note(text: &str, cursor: usize, anchor: usize) -> Tab {
    Tab::from(
        1,
        Snapshot {
            text: text.into(),
            cursor,
            anchor,
            ..Snapshot::default()
        },
    )
}
fn state(tab: &Tab) -> (String, usize, usize, u64) {
    let snap = tab.snapshot();
    (snap.text, snap.cursor, snap.anchor, tab.history.revision)
}

#[test]
fn unicode_and_line_breaks_round_trip_both_directions() {
    let text = "λa\u{301}🦀\n\n🇯🇵文字\nend";
    let offsets = text
        .char_indices()
        .map(|(i, _)| i)
        .chain([text.len()])
        .collect::<Vec<_>>();
    for &i in &offsets {
        for j in [i, 0, text.len()] {
            for edit in [
                Edit::Delete,
                Edit::Backspace,
                Edit::Insert('🪶'),
                Edit::Enter,
                Edit::Paste(Arc::new("🌍\n\n新\n".into())),
            ] {
                let mut tab = note(text, i, j);
                let before = state(&tab);
                tab.edit(Action::Edit(edit));
                let after = state(&tab);
                tab.refresh();
                assert_eq!(tab.chars, after.0.chars().count());
                assert_eq!(tab.words, after.0.split_whitespace().count());
                tab.step(false);
                assert!(tab.pending_line.is_none());
                assert_eq!(state(&tab), before);
                assert!(!tab.history.dirty());
                tab.step(true);
                assert_eq!(state(&tab), after);
            }
        }
    }
}

#[test]
fn typing_replaces_one_selection_then_preserves_save_point_and_redo_cursor() {
    let mut tab = note("x😀\nλz", 1, 8);
    let before = state(&tab);
    for c in "🦀ab".chars() {
        tab.edit(Action::Edit(Edit::Insert(c)));
    }
    let saved = state(&tab);
    assert_eq!(saved.0, "x🦀abz");
    tab.history.mark_saved(saved.3);
    tab.edit(Action::Edit(Edit::Insert('c')));
    tab.locate("x🦀abcz", 1, 0);
    let after = state(&tab);
    tab.step(false);
    assert_eq!(state(&tab), saved);
    assert!(!tab.history.dirty());
    tab.step(false);
    assert_eq!(state(&tab), before);
    assert!(tab.history.dirty());
    tab.step(true);
    assert_eq!(state(&tab), saved);
    tab.step(true);
    assert_eq!(state(&tab), after);
    tab.step(false);
    tab.edit(Action::Edit(Edit::Insert('!')));
    let branched = state(&tab);
    tab.step(true);
    assert_eq!(state(&tab), branched);
    assert!(branched.3 > after.3);
}

#[test]
fn small_edits_and_full_replacements_share_one_history() {
    let mut tab = note("🦀 start\n", 4, 4);
    let mut states = vec![state(&tab)];
    tab.edit(Action::Edit(Edit::Insert('μ')));
    states.push(state(&tab));
    tab.replace("λ\nλ", 0..2);
    states.push(state(&tab));
    tab.edit(Action::Edit(Edit::Delete));
    states.push(state(&tab));
    tab.edit(Action::Edit(Edit::Paste(Arc::new("multi\n".repeat(650)))));
    states.push(state(&tab));
    tab.edit(Action::Edit(Edit::Backspace));
    states.push(state(&tab));
    for expected in states.iter().rev().skip(1) {
        tab.step(false);
        assert_eq!(&state(&tab), expected);
    }
    for expected in states.iter().skip(1) {
        tab.step(true);
        assert_eq!(&state(&tab), expected);
    }
}
