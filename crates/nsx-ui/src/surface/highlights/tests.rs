use super::*;
use iced::advanced::text::editor::Editor as _;
use nsx_application::Snapshot;
fn pos(line: usize, column: usize) -> ed::Position {
    ed::Position { line, column }
}
#[test]
fn adjacent_matching_respects_quotes_comments_unicode_and_nesting() {
    let editor = Editor::with_text("🦀( [1] /* ) */\n\"escaped \\\" )\" // )\n)");
    let b = editor.buffer();
    let expected = Some([pos(0, 4), pos(2, 0)]);
    assert_eq!(bracket_pair(b, pos(0, 4), "rs"), expected);
    assert_eq!(bracket_pair(b, pos(2, 1), "rs"), expected);
    assert_eq!(
        bracket_pair(b, pos(0, 6), "rs"),
        Some([pos(0, 6), pos(0, 8)])
    );
    assert_eq!(bracket_pair(b, pos(0, 13), "rs"), None);
    let bad = Editor::with_text("([)]");
    assert_eq!(bracket_pair(bad.buffer(), pos(0, 0), "rs"), None);
}
#[test]
fn selected_word_and_regex_offsets_match_unicode_source() {
    let source = "漢 foo food\nbar foo FOO";
    let mut tab = Tab::from(
        1,
        Snapshot {
            text: source.into(),
            cursor: 4,
            anchor: 7,
            ..Snapshot::default()
        },
    );
    let editor = Editor::with_text(source);
    let query = selected_word(&tab, editor.buffer()).unwrap();
    let b = editor.buffer();
    tab.locate(source, 8, 11);
    assert!(selected_word(&tab, b).is_none());
    let hits = Hits::build(query, 0, 0..2, b);
    assert!(hits.intersects(0, 4, 5));
    assert!(!hits.intersects(0, 8, 9));
    assert!(hits.intersects(1, 4, 5));
    assert!(!hits.intersects(1, 8, 9));
    let hits = Hits::build(
        Search {
            query: r"food\nbar".into(),
            regex: true,
            ..Search::default()
        },
        0,
        0..2,
        b,
    );
    assert!(hits.intersects(0, 8, 9));
    assert!(hits.intersects(1, 0, 1));
    assert!(!hits.intersects(1, 4, 5));
}
