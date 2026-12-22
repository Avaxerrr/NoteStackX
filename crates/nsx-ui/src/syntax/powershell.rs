//! PowerShell is absent from the bundled grammars. Keep one byte of state per
//! parsed line so editing a delimiter can restart parsing at that line.
use super::{Color, Range, ink};
use std::sync::LazyLock;

#[derive(Default, Clone, Copy)]
pub(super) enum Context {
    #[default]
    Code,
    Comment,
    Single,
    Double,
}

static TOKENS: LazyLock<regex::Regex> = LazyLock::new(|| {
    regex::Regex::new(
        r#"(?i)(<\#|\#.*)|(@['"]\s*$|'(?:''|[^'])*'|"(?:\x60.|[^"\x60])*")|(\$[\w:?]+)|(\b\d+(?:\.\d+)?\b)|(\b(?:if|else|elseif|function|param|return|foreach|in|switch|while|do|break|continue|try|catch|finally|throw|class|filter|begin|process|end|for)\b)|(\b[a-z]+-[\w-]+\b)|(-[a-z]+\b)"#
    ).expect("valid PowerShell tokens")
});

pub(super) fn tokens(
    line: &str,
    dark: bool,
    history: &mut Vec<Context>,
) -> Vec<(Range<usize>, Color)> {
    use Context::*;
    let mut context = history.last().copied().unwrap_or_default();
    let mut spans = Vec::new();
    let mut start = 0;
    while start < line.len() {
        let rest = &line[start..];
        let (kind, end) = match context {
            Code => {
                let Some(caps) = TOKENS.captures_at(line, start) else {
                    break;
                };
                let m = caps.get(0).unwrap();
                start = m.start();
                if m.as_str() == "<#" {
                    context = Comment;
                    continue;
                }
                if m.as_str().starts_with('@') {
                    context = if m.as_str().starts_with("@'") {
                        Single
                    } else {
                        Double
                    };
                }
                let group = (1..caps.len()).find(|&i| caps.get(i).is_some()).unwrap();
                (group - 1, m.end())
            }
            Comment => (
                0,
                if let Some(i) = rest.find("#>") {
                    context = Code;
                    start + i + 2
                } else {
                    line.len()
                },
            ),
            Single | Double => {
                let close = if matches!(context, Single) {
                    "'@"
                } else {
                    "\"@"
                };
                (
                    1,
                    if rest.starts_with(close) {
                        context = Code;
                        start + 2
                    } else {
                        line.len()
                    },
                )
            }
        };
        let key = [
            0x65737e, 0xa3be8c, 0xbf616a, 0xd08770, 0xb48ead, 0x8fa1b3, 0x96b5b4,
        ][kind];
        spans.push((start..end, ink(crate::design::rgb(key), dark)));
        start = end;
    }
    history.push(context);
    spans
}
