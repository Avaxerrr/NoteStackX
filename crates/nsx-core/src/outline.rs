//! Text-only navigation targets. Always use source line numbers, including
//! when jumping from the rendered Markdown preview.
use regex::Regex;
use std::sync::LazyLock;

#[derive(Debug, PartialEq, Eq)]
pub struct Heading {
    pub line: usize,
    pub level: u8,
    pub title: String,
}

pub fn outline(source: &str, language: &str) -> Vec<Heading> {
    static SYMBOL: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r"^(?:(?:pub(?:\([^)]*\))?|export|static|public|private|protected|async|default|abstract|unsafe)\s+)*(?:fn|struct|enum|class|mod|interface|type|trait|def|function|func|impl|namespace)\s+([^\s(<:{]+)"
    ).unwrap()
    });
    let mut rows = Vec::new();
    let mut fence = None;
    let mut previous = "";
    let prose = matches!(language, "md" | "txt");
    for (line, raw) in source.lines().enumerate() {
        let s = raw.trim();
        let first = s.as_bytes().first().copied();
        let count = s.bytes().take_while(|&c| Some(c) == first).count();
        if let Some((token, n)) = fence {
            if first == token && count >= n && count == s.len() {
                fence = None;
            }
            continue;
        }
        if prose && count >= 3 && matches!(first, Some(b'`' | b'~')) {
            fence = Some((first, count));
            previous = "";
            continue;
        }
        let mut target = line;
        let (level, label) = if prose
            && first == Some(b'#')
            && count <= 6
            && s[count..].starts_with(char::is_whitespace)
        {
            (count as u8, s[count..].trim_end_matches('#').trim())
        } else if prose
            && !previous.is_empty()
            && matches!(first, Some(b'-' | b'='))
            && count == s.len()
        {
            target = line - 1;
            (if first == Some(b'=') { 1 } else { 2 }, previous)
        } else if matches!(language, "ini" | "toml") && s.starts_with('[') && s.ends_with(']') {
            (1, s.trim_matches(['[', ']']))
        } else if !prose && let Some(captures) = SYMBOL.captures(s) {
            (
                if raw.starts_with(char::is_whitespace) {
                    2
                } else {
                    1
                },
                captures.get(1).unwrap().as_str(),
            )
        } else {
            previous = if raw.starts_with("    ") { "" } else { s };
            continue;
        };
        previous = "";
        if !label.is_empty() {
            rows.push(Heading {
                line: target,
                level,
                title: label.chars().take(120).collect(),
            });
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn skips_fences_and_keeps_physical_lines() {
        let rows = outline(
            "# Project\n```md\n## hidden\n```\n\nRésumé\n---\n### Next ###",
            "md",
        );
        assert_eq!(
            rows.iter()
                .map(|h| (h.title.as_str(), h.line, h.level))
                .collect::<Vec<_>>(),
            [("Project", 0, 1), ("Résumé", 5, 2), ("Next", 7, 3)]
        );
        let rows = outline(
            "pub struct Sample {}\n    pub async fn run() {}\n// fn ignored()",
            "rs",
        );
        assert_eq!(rows[1].title, "run");
        assert_eq!(rows.len(), 2);
    }
}
