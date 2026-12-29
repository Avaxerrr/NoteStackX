//! Portable document formats and language detection for NoteStackX.
#![forbid(unsafe_code)]

use std::{borrow::Cow, path::Path};

use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd, html};
use serde::{Deserialize, Serialize};

pub mod office;
mod rich;

/// Text-only rendering. Never resolve links or load page resources.
pub fn html_preview(source: &str) -> Result<String, String> {
    if source.len() > 2_000_000 {
        return Err("HTML preview is limited to 2 MB.".into());
    }
    html2text::from_read(source.as_bytes(), 96).map_err(|_| "Cannot render this HTML.".into())
}
pub use rich::{decode_document, encode_rich, export_rich};

const NSXD_VERSION: u32 = 1;

// A single block keeps source offsets, whitespace and Markdown references intact.
// Reject unknown data so a newer document cannot be accidentally downgraded.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Document<'a> {
    v: u32,
    #[serde(borrow)]
    blocks: [Block<'a>; 1],
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Block<'a> {
    Markdown(#[serde(borrow)] Cow<'a, str>),
}

/// Read an NSXD v1 document without parsing or normalizing its Markdown.
pub fn decode_nsxd(json: &str) -> Result<String, String> {
    // Serde also accepts a positional array for a struct. NSXD requires named fields.
    if !json.trim_start().starts_with('{') {
        return Err("Expected a NoteStackX document (JSON object).".into());
    }
    let document: Document<'_> = serde_json::from_str(json)
        .map_err(|error| format!("Invalid or unsupported NoteStackX document. {error}"))?;
    if document.v != NSXD_VERSION {
        return Err(format!(
            "Unsupported NoteStackX document version {}.",
            document.v
        ));
    }
    let [Block::Markdown(source)] = document.blocks;
    Ok(source.into_owned())
}

/// Write the exact Markdown source as a compact NSXD v1 document.
pub fn encode_nsxd(source: &str) -> Result<String, String> {
    serde_json::to_string(&Document {
        v: NSXD_VERSION,
        blocks: [Block::Markdown(Cow::Borrowed(source))],
    })
    .map_err(|error| format!("Could not encode the NoteStackX document. {error}"))
}

/// Both file extensions carry the same versioned Markdown envelope.
pub fn is_notestack_document(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("nsx") || ext.eq_ignore_ascii_case("nsxd"))
}

/// Select a syntax token for Iced. Unrecognized files use plain text.
pub fn language_for(path: &Path) -> &'static str {
    if is_notestack_document(path) {
        return "md";
    }
    const LANGUAGES: &[&str] = &[
        "bat", "c", "cpp", "cs", "css", "go", "html", "ini", "java", "js", "json", "jsx", "lua",
        "md", "php", "ps1", "py", "rb", "rs", "sh", "sql", "toml", "ts", "tsx", "xml", "yaml",
    ];
    let Some(ext) = path.extension().and_then(|ext| ext.to_str()) else {
        return "txt";
    };
    match ext.to_ascii_lowercase().as_str() {
        "markdown" | "mdown" => "md",
        "h" => "c",
        "cc" | "cxx" | "hpp" | "hxx" => "cpp",
        "htm" => "html",
        "cjs" | "mjs" => "js",
        "yml" => "yaml",
        "cmd" => "bat",
        "bash" | "zsh" => "sh",
        "psm1" | "psd1" => "ps1",
        "svg" => "xml",
        token => LANGUAGES
            .iter()
            .copied()
            .find(|&s| s == token)
            .unwrap_or("txt"),
    }
}

/// Render a standalone offline document. Preserve link labels and image alt
/// text, discard destinations and show embedded HTML as literal text.
pub fn export_html(source: &str) -> String {
    let options =
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    let events = Parser::new_ext(source, options).filter_map(|event| match event {
        Event::Start(Tag::Link { .. } | Tag::Image { .. })
        | Event::End(TagEnd::Link | TagEnd::Image) => None,
        Event::Html(text) | Event::InlineHtml(text) => Some(Event::Text(text)),
        event => Some(event),
    });
    let mut page = String::from(include_str!("header.html"));
    html::push_html(&mut page, events);
    page.push_str("</body></html>\n");
    page
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_round_trips_exactly() {
        for source in [
            "",
            "# Plan\r\n\r\n- [x] café 🦀  \r\n- [ ] 次へ\r\n",
            "\u{feff}tabs\tand \\quotes\" with \0\n\nno final newline",
            "~~~rust\nfn main() {}\n~~~\n\n[ref]: ../file.md\n",
        ] {
            assert_eq!(decode_nsxd(&encode_nsxd(source).unwrap()).unwrap(), source);
        }
        assert_eq!(
            encode_nsxd("note").unwrap(),
            r#"{"v":1,"blocks":[{"markdown":"note"}]}"#
        );
    }

    #[test]
    fn rejects_malformed_or_unrepresentable_documents() {
        for input in [
            "",
            r#"[1,[{"markdown":"wrong shape"}]]"#,
            r#"{"v":2,"blocks":[{"markdown":"newer"}]}"#,
            r#"{"v":1,"v":1,"blocks":[{"markdown":"duplicate"}]}"#,
            r#"{"v":1,"blocks":[]}"#,
            r#"{"v":1,"blocks":[{"markdown":"ok"},{"markdown":"more"}]}"#,
            r#"{"v":1,"blocks":[{"html":"unsupported"}]}"#,
            r#"{"v":1,"blocks":[{"markdown":"title","style":"blue"}]}"#,
            r#"{"v":1,"blocks":[{"markdown":"title"}],"media":[]}"#,
        ] {
            assert!(decode_nsxd(input).is_err(), "Accepted {input}");
        }
    }

    #[test]
    fn syntax_is_case_insensitive_and_has_a_fallback() {
        for (name, expected) in [
            ("src/lib.rs", "rs"),
            ("index.TS", "ts"),
            ("Daily.NsX", "md"),
            ("Daily.NsXd", "md"),
            ("README.md", "md"),
            ("file.yml", "yaml"),
            ("notes", "txt"),
            ("notes.weird", "txt"),
        ] {
            assert_eq!(language_for(Path::new(name)), expected);
        }
    }

    #[test]
    fn export_preserves_markdown_formatting() {
        let html = export_html("# Title\n\n- [x] **done**\n\n| a |\n|---|\n| ~~b~~ |");
        for expected in [
            "<h1>Title</h1>",
            "<strong>done</strong>",
            "checked",
            "<table>",
            "<del>b</del>",
        ] {
            assert!(html.contains(expected), "Missing {expected}");
        }
    }

    #[test]
    fn export_disables_active_content_and_external_resources() {
        let html = export_html(
            "<script>bad()</script>\n\nInline <img src='x'>\n\n[site](https://example.com) ![diagram](file:///private)\n\n<https://example.org>",
        );
        assert!(html.contains("&lt;script&gt;"));
        assert!(html.contains("&lt;img"));
        assert!(html.contains("site diagram"));
        for forbidden in ["<script", "<img", "href=", "file://", "example.com"] {
            assert!(!html.contains(forbidden), "Found {forbidden}");
        }
    }
}
