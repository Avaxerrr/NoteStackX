//! A small plain-text preview. Never follow URLs or render markup from release bodies.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Notes {
    pub highlights: Vec<String>,
    pub notice: Option<String>,
}

const MAX_ITEMS: usize = 5;
const MAX_LINE: usize = 110;

fn bullet(line: &str) -> Option<&str> {
    ["- ", "* ", "+ ", "• "]
        .iter()
        .find_map(|prefix| line.strip_prefix(prefix))
}

fn section<'a>(body: &'a str, heading: &str) -> Option<impl Iterator<Item = &'a str>> {
    let mut lines = body.lines().map(str::trim);
    lines.find(|line| line.eq_ignore_ascii_case(heading))?;
    Some(lines.take_while(|line| !line.starts_with('#')))
}

fn compact(line: &str, limit: usize) -> Option<String> {
    let cleaned: String = line
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(limit + 1)
        .collect();
    if cleaned.is_empty() {
        return None;
    }
    let Some((end, _)) = cleaned.char_indices().nth(limit) else {
        return Some(cleaned);
    };
    let excerpt = &cleaned[..end];
    let end = excerpt.rfind(char::is_whitespace).unwrap_or(end);
    Some(format!("{}…", excerpt[..end].trim_end()))
}

impl Notes {
    pub fn parse(body: &str) -> Self {
        let notice = section(body, "## Before updating").and_then(|mut lines| {
            lines.find_map(|line| compact(bullet(line).unwrap_or(line), 160))
        });
        let highlights = if let Some(lines) = section(body, "## Highlights") {
            lines
                .filter_map(bullet)
                .filter_map(|line| compact(line, MAX_LINE))
                .take(MAX_ITEMS)
                .collect()
        } else {
            // Older releases included a version title and previous versions in the same body.
            body.lines()
                .map(str::trim)
                .take_while(|line| {
                    !line
                        .trim_start_matches('#')
                        .trim_start()
                        .starts_with("Also available since")
                        && !line.starts_with("## Before updating")
                        && !line.starts_with("## Full release notes")
                })
                .filter(|line| {
                    !line.starts_with(['#', '|', '<', '!']) && !line.starts_with("NoteStackX ")
                })
                .filter_map(|line| {
                    let line = bullet(line).unwrap_or(line);
                    let first = line.find(". ").map_or(line, |i| &line[..=i]);
                    compact(first, MAX_LINE)
                })
                .take(3)
                .collect()
        };
        Self { highlights, notice }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sections_are_bounded_and_upgrade_steps_are_separate() {
        let body = format!(
            "# Version\r\n## Highlights\r\n- One\r\n* Two\n+ Three\n- Four\n- Five\n- Six\n## Full release notes\n- {}\n## Before updating\n\nSave your work.\n## Fixed\n- Other",
            "x".repeat(2000)
        );
        let notes = Notes::parse(&body);
        assert_eq!(notes.highlights, ["One", "Two", "Three", "Four", "Five"]);
        assert_eq!(notes.notice.as_deref(), Some("Save your work."));
    }

    #[test]
    fn legacy_preview_omits_history_and_extra_sentences() {
        let notes = Notes::parse(
            "NoteStackX 0.1.3\n\nExplorer shows file types. See Settings.\n\nAlso available since 0.1.2\n\nOld content.",
        );
        assert_eq!(notes.highlights, ["Explorer shows file types."]);
        assert_eq!(Notes::parse(""), Notes::default());
        assert!(
            Notes::parse("## Highlights\n## Fixed\n- Details")
                .highlights
                .is_empty()
        );
    }

    #[test]
    fn remote_text_is_short_and_safe_to_display() {
        let body = format!(
            "## Highlights\n- ok\u{0}ay\n- Hello {}\n- {}",
            "long ".repeat(70),
            "世".repeat(200)
        );
        let notes = Notes::parse(&body);
        assert_eq!(notes.highlights[0], "okay");
        assert!(notes.highlights[1].ends_with("long…"));
        assert_eq!(notes.highlights[2].chars().count(), MAX_LINE + 1);
    }
}
