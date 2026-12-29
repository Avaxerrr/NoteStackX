#[cfg(windows)]
mod drives;
#[cfg(windows)]
pub mod instance;
#[cfg(windows)]
pub use drives::local_drive;
pub mod protection;
use std::ops::Range;

#[derive(Clone, Debug)]
pub struct Misspelling {
    pub word: String,
    pub range: Range<usize>,
    pub suggestions: Vec<String>,
}

#[cfg(windows)]
mod desktop;
mod offline;
#[cfg(windows)]
mod pdf;
#[cfg(windows)]
mod printing;
#[cfg(windows)]
pub use desktop::{associations, quick_note};
#[cfg(windows)]
pub use pdf::Pdf;
#[cfg(windows)]
pub use printing::{print, print_styled};

/// SetupWeave fixes the shared destination under this Windows known folder.
#[cfg(windows)]
pub fn program_files() -> Result<std::path::PathBuf, String> {
    use windows::Win32::{System::Com::CoTaskMemFree, UI::Shell::*};
    // SAFETY: the shell returns a null-terminated path owned by the caller.
    // Copy it before releasing the allocation, including on conversion failure.
    unsafe {
        let ptr = SHGetKnownFolderPath(&FOLDERID_ProgramFilesX64, KF_FLAG_DEFAULT, None)
            .map_err(|e| e.to_string())?;
        let path = ptr.to_string();
        CoTaskMemFree(Some(ptr.as_ptr().cast()));
        path.map(Into::into).map_err(|e| e.to_string())
    }
}

/// Prefer the installed provider. Never apply English rules to another locale.
pub fn spellcheck(text: &str, lang: &str) -> Result<Vec<Misspelling>, String> {
    if lang.is_empty() || lang.contains('\0') {
        return Err("Select a spelling language, for example en-US.".into());
    }
    #[cfg(windows)]
    match native::check(text, lang) {
        Ok(Some(words)) => return Ok(words),
        Err(e) if !offline::english(lang) => {
            return Err(format!("Windows spell check failed for {lang}: {e}"));
        }
        _ => {}
    }
    if offline::english(lang) {
        offline::check(text)
    } else {
        Err(format!(
            "No {lang} dictionary is available. Install the language or use en-US."
        ))
    }
}

// One space per byte preserves all source offsets, even inside non-ASCII URLs.
fn prose(text: &str) -> String {
    use std::sync::LazyLock;
    static SKIP: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"(?i)(?:\b(?:https?://|www\.|mailto:)[^\s<>]+|[\w.%+-]+@[\w.-]+\.\w+|`+[^`\n]+`+|\x00)")
            .unwrap()
    });
    let mut masked = String::with_capacity(text.len());
    let mut fence = None;
    for line in text.split_inclusive('\n') {
        let stripped = line.trim_start();
        let marker = stripped.as_bytes().first().copied();
        let width = stripped.bytes().take_while(|&b| Some(b) == marker).count();
        let inside = fence.is_some();
        if let Some((token, length)) = fence {
            if token == marker && width >= length && stripped[width..].trim().is_empty() {
                fence = None;
            }
        } else if matches!(marker, Some(b'`' | b'~')) && width >= 3 {
            fence = Some((marker, width));
        }
        if inside || fence.is_some() {
            masked.extend(std::iter::repeat_n(' ', line.trim_end_matches('\n').len()));
            if line.ends_with('\n') {
                masked.push('\n');
            }
        } else {
            let mut start = 0;
            for skip in SKIP.find_iter(line) {
                masked.push_str(&line[start..skip.start()]);
                masked.extend(std::iter::repeat_n(' ', skip.len()));
                start = skip.end();
            }
            masked.push_str(&line[start..]);
        }
    }
    masked
}

#[cfg(windows)]
mod native {
    use super::{Misspelling, prose};
    use windows::{
        Win32::{
            Foundation::{RPC_E_CHANGED_MODE, S_FALSE},
            Globalization::{ISpellChecker, ISpellCheckerFactory, SpellCheckerFactory},
            System::Com::{
                CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
                CoTaskMemFree, CoUninitialize,
            },
        },
        core::{HSTRING, PWSTR, Result},
    };

    struct Apartment;

    impl Drop for Apartment {
        fn drop(&mut self) {
            // SAFETY: only created for successful CoInitializeEx calls on this thread.
            unsafe { CoUninitialize() }
        }
    }

    pub(super) fn check(text: &str, lang: &str) -> Result<Option<Vec<Misspelling>>> {
        // SAFETY: interface references stay on this thread and drop before the
        // apartment. An existing STA belongs to the caller and needs no cleanup.
        let status = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let _apartment = if status == RPC_E_CHANGED_MODE {
            None
        } else {
            status.ok()?;
            Some(Apartment)
        };
        let factory: ISpellCheckerFactory =
            unsafe { CoCreateInstance(&SpellCheckerFactory, None, CLSCTX_INPROC_SERVER)? };
        let tag = HSTRING::from(lang);
        // SAFETY: tag is a live, NUL-terminated UTF-16 string for both calls.
        if !unsafe { factory.IsSupported(&tag)? }.as_bool() {
            return Ok(None);
        }
        let checker = unsafe { factory.CreateSpellChecker(&tag)? };
        let mut results = Vec::new();
        // Suggest receives just a word. Reuse that answer across chunks of this
        // check, without retaining any document text between requests.
        let mut seen = std::collections::HashMap::new();
        let masked = prose(text);
        let mut offset = 0;
        while offset < masked.len() {
            // Keep provider calls bounded and avoid splitting ordinary words.
            let rest = &masked[offset..];
            let limit = rest.floor_char_boundary(4096);
            let len = if limit < rest.len() {
                rest[..limit]
                    .rfind(char::is_whitespace)
                    .filter(|n| *n > 0)
                    .unwrap_or(limit)
            } else {
                limit
            };
            let chunk = &rest[..len];
            if !chunk.trim().is_empty() {
                check_chunk(&checker, chunk, offset, &mut results, &mut seen)?;
            }
            offset += len;
        }
        Ok(Some(results))
    }

    fn check_chunk<'a>(
        checker: &ISpellChecker,
        chunk: &'a str,
        offset: usize,
        results: &mut Vec<Misspelling>,
        seen: &mut std::collections::HashMap<&'a str, usize>,
    ) -> Result<()> {
        let wide = HSTRING::from(chunk);
        // SAFETY: wide outlives the enumerator, and Next gets a valid out pointer.
        let errors = unsafe { checker.Check(&wide)? };
        let mut bytes = Vec::with_capacity(wide.len() + 1);
        for (i, c) in chunk.char_indices() {
            bytes.push(i);
            if c.len_utf16() == 2 {
                bytes.push(usize::MAX); // Mid-surrogate positions are not valid UTF-8 boundaries.
            }
        }
        bytes.push(chunk.len());
        loop {
            let mut error = None;
            unsafe { errors.Next(&mut error).ok()? };
            let Some(error) = error else { break };
            // SAFETY: the error interface is valid for these getters. Validate
            // both provider offsets against our own UTF-16 to UTF-8 mapping.
            let start = unsafe { error.StartIndex()? } as usize;
            let end = start.saturating_add(unsafe { error.Length()? } as usize);
            let (Some(&begin), Some(&end)) = (bytes.get(start), bytes.get(end)) else {
                continue;
            };
            let Some(word) = chunk.get(begin..end) else {
                continue;
            };
            if word.trim().is_empty() {
                continue;
            }
            let choices = if let Some(&i) = seen.get(word) {
                results[i].suggestions.clone()
            } else {
                seen.insert(word, results.len());
                suggestions(checker, word).unwrap_or_default()
            };
            results.push(Misspelling {
                word: word.into(),
                range: offset + begin..offset + end,
                suggestions: choices,
            });
        }
        Ok(())
    }

    fn suggestions(checker: &ISpellChecker, word: &str) -> Result<Vec<String>> {
        let mut output = Vec::new();
        // SAFETY: the provider receives a terminated string and returns each
        // suggestion in a COM-owned buffer, which must be freed after copying.
        unsafe {
            let words = checker.Suggest(&HSTRING::from(word))?;
            for _ in 0..5 {
                let mut item = [PWSTR::null()];
                let status = words.Next(&mut item, None);
                status.ok()?;
                if status == S_FALSE || item[0].is_null() {
                    break;
                }
                let value = item[0].to_string();
                CoTaskMemFree(Some(item[0].0.cast()));
                if let Ok(s) = value {
                    output.push(s);
                }
            }
        }
        Ok(output)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masks_urls_and_code_without_changing_offsets() {
        let sample = "Hello `code` https://é.example first.last+speling@例.example\n```rust\nbogus\n```\nWorld";
        let masked = prose(sample);
        assert_eq!(masked.len(), sample.len());
        assert_eq!(
            masked.split_whitespace().collect::<Vec<_>>(),
            ["Hello", "World"]
        );
        assert_eq!(masked.find("World"), sample.find("World"));
        assert!(prose("~~~~\n~~~\ninside\n~~~~\n").trim().is_empty());
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "requires an installed Windows en-US spelling provider"]
    fn windows_provider_returns_original_utf8_ranges() {
        let text = "😀 hello https://example.com/worrrld\n```\nwrnggg\n```\nspeling";
        let errors = native::check(text, "en-US").unwrap().unwrap();
        let word = errors
            .iter()
            .find(|e| e.word == "speling")
            .expect("misspelled word");
        assert_eq!(&text[word.range.clone()], "speling");
        assert!(!word.suggestions.is_empty());
        assert!(
            !errors
                .iter()
                .any(|e| e.word == "wrnggg" || e.word == "worrrld")
        );
    }
}

#[cfg(windows)]
#[test]
#[ignore = "manual release timing for repeated spelling suggestions"]
fn repeated_corrections() {
    let source = "This is a speling mistake.\n".repeat(500);
    let mut times = vec![];
    for i in 0..6 {
        let start = std::time::Instant::now();
        let results = spellcheck(&source, "en-US").unwrap();
        if i > 0 {
            times.push(start.elapsed().as_micros());
        }
        assert_eq!(
            results
                .iter()
                .filter(|m| m.word == "speling" && !m.suggestions.is_empty())
                .count(),
            500
        );
    }
    times.sort();
    println!("500 repeated suggestions median {} us", times[2]);
}
