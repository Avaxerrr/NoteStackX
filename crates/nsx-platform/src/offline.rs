//! Embedded US English fallback, initialized only on first use.
use super::{Misspelling, prose};
use std::{collections::HashMap, sync::LazyLock};

pub(super) fn english(lang: &str) -> bool {
    lang.eq_ignore_ascii_case("en-US") || lang.eq_ignore_ascii_case("en")
}

pub(super) fn check(source: &str) -> Result<Vec<Misspelling>, String> {
    static DICT: LazyLock<Result<spellbook::Dictionary, String>> = LazyLock::new(|| {
        spellbook::Dictionary::new(
            include_str!("../dictionary/en_US.aff"),
            include_str!("../dictionary/en_US.dic"),
        )
        .map_err(|_| "Cannot initialize the built-in English dictionary.".to_string())
    });
    static WORD: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"\b[A-Za-z]+(?:['’][A-Za-z]+)*\b").unwrap());
    let dict = DICT.as_ref().map_err(Clone::clone)?;
    let masked = prose(source);
    let mut results = vec![];
    let mut answers = HashMap::<&str, Vec<String>>::new();
    for token in WORD.find_iter(&masked) {
        let word = token.as_str();
        if word.len() > 64 || dict.check(word) {
            continue;
        }
        // Keep discovery independent of suggestion cost on generated text.
        let suggestions = if let Some(s) = answers.get(word) {
            s.clone()
        } else if answers.len() < 128 && word.len() <= 32 {
            let mut out = vec![];
            dict.suggest(word, &mut out);
            out.truncate(5);
            answers.insert(word, out.clone());
            out
        } else {
            vec![]
        };
        results.push(Misspelling {
            word: word.to_owned(),
            range: token.range(),
            suggestions,
        });
    }
    Ok(results)
}

#[test]
fn offsets_and_suggestions_survive_skipped_prose() {
    let text = "🌐 hello \x60wrnggg\x60 https://example.org/speling a speling mistake.";
    let issues = check(text).unwrap();
    assert_eq!(issues.len(), 1);
    assert_eq!(&text[issues[0].range.clone()], "speling");
    assert!(issues[0].suggestions.iter().any(|s| s == "spelling"));
    assert!(!english("fr-FR"));
}
