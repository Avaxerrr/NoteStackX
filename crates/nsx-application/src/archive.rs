//! History stays in the regular session. Restore into a fresh tab so copies
//! cannot be confused with the current on-disk file or its fingerprint.
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

pub const MAX_TEXT: usize = 256 * 1024;
const MAX_TOTAL: usize = 2 * 1024 * 1024;
const MAX_COPIES: usize = 24;
const PER_DOCUMENT: usize = 8;
const MAX_RECENT: usize = 12;
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Archive {
    pub automatic: bool,
    recent: Vec<PathBuf>,
    copies: Vec<Copy>,
    serial: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Document {
    File(PathBuf),
    Draft(u64),
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Reason {
    Open,
    Save,
    Manual,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Copy {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rich: Option<crate::RichData>,
    pub id: u64,
    pub document: Document,
    pub reason: Reason,
    pub language: String,
    pub at: u64,
    pub text: Arc<str>,
}
#[derive(Debug, PartialEq, Eq)]
pub enum Recorded {
    Added,
    Unchanged,
    TooLarge,
}
impl Archive {
    pub fn recent(&self) -> &[PathBuf] {
        &self.recent
    }
    pub fn last_draft_number(&self) -> u64 {
        self.copies
            .iter()
            .filter_map(|copy| match copy.document {
                Document::Draft(number) => Some(number),
                Document::File(_) => None,
            })
            .max()
            .unwrap_or_default()
    }
    pub fn copies(&self) -> &[Copy] {
        &self.copies
    }
    pub fn remember(&mut self, path: &Path) {
        self.recent.retain(|p| p != path);
        self.recent.insert(0, path.into());
        self.recent.truncate(MAX_RECENT);
    }
    pub fn clear_recent(&mut self) {
        self.recent.clear()
    }
    pub fn clear_copies(&mut self) {
        self.copies.clear()
    }
    pub fn record(
        &mut self,
        document: Document,
        reason: Reason,
        language: String,
        text: &str,
        at: u64,
    ) -> Recorded {
        self.record_document(document, reason, language, text, None, at)
    }
    pub fn record_document(
        &mut self,
        document: Document,
        reason: Reason,
        language: String,
        text: &str,
        rich: Option<crate::RichData>,
        at: u64,
    ) -> Recorded {
        if text.len() + rich.as_ref().map_or(0, |r| r.bytes()) > MAX_TEXT {
            return Recorded::TooLarge;
        }
        if self
            .copies
            .iter()
            .find(|c| c.document == document)
            .is_some_and(|last| {
                last.text.as_ref() == text && last.language == language && last.rich == rich
            })
        {
            return Recorded::Unchanged;
        }
        self.serial = self.serial.wrapping_add(1);
        self.copies.insert(
            0,
            Copy {
                rich,
                id: self.serial,
                document,
                reason,
                language,
                text: Arc::from(text),
                at,
            },
        );
        self.bound();
        Recorded::Added
    }
    // Reapply caps after restore. Never truncate stored text.
    pub fn bound(&mut self) {
        self.recent.truncate(MAX_RECENT);
        let mut room = MAX_COPIES;
        let mut left = MAX_TOTAL;
        let mut counts: Vec<(Document, usize)> = vec![];
        self.copies.retain(|item| {
            let len = item.text.len() + item.rich.as_ref().map_or(0, |r| r.bytes());
            if room == 0 || len > MAX_TEXT || len > left {
                return false;
            }
            if let Some((_, count)) = counts.iter_mut().find(|(d, _)| *d == item.document) {
                if *count >= PER_DOCUMENT {
                    return false;
                }
                *count += 1;
            } else {
                counts.push((item.document.clone(), 1));
            }
            room -= 1;
            left -= len;
            true
        });
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recent_paths_are_unique_bounded_and_independent_of_history() {
        let mut a = Archive::default();
        for i in 0..20 {
            a.remember(Path::new(&format!("file{i}")));
        }
        a.remember(Path::new("file14"));
        assert_eq!(a.recent().len(), MAX_RECENT);
        assert_eq!(a.recent()[0], Path::new("file14"));
        assert_eq!(
            a.recent().iter().filter(|p| p.ends_with("file14")).count(),
            1
        );
        let doc = Document::File(a.recent()[0].clone());
        for i in 0..10 {
            assert_eq!(
                a.record(doc.clone(), Reason::Save, "rs".into(), &i.to_string(), i),
                Recorded::Added
            );
        }
        assert_eq!(
            a.record(doc, Reason::Manual, "rs".into(), "9", 11),
            Recorded::Unchanged
        );
        a.clear_recent();
        assert!(a.recent().is_empty());
        assert_eq!(a.copies().len(), PER_DOCUMENT);
        assert_eq!(a.copies()[0].text.as_ref(), "9");
        let restored: Archive = serde_json::from_str(&serde_json::to_string(&a).unwrap()).unwrap();
        assert_eq!(restored.copies()[0].id, a.copies()[0].id);
        let saved = a.clone();
        assert!(Arc::ptr_eq(&saved.copies()[0].text, &a.copies()[0].text));
    }
    #[test]
    fn rotating_a_file_at_capacity_keeps_other_documents() {
        let mut a = Archive::default();
        for i in 0..(MAX_COPIES - PER_DOCUMENT) {
            a.record(
                Document::Draft(i as u64),
                Reason::Manual,
                "txt".into(),
                "note",
                0,
            );
        }
        for i in 0..(PER_DOCUMENT + 2) {
            a.record(
                Document::File("changelog.md".into()),
                Reason::Save,
                "md".into(),
                &i.to_string(),
                0,
            );
        }
        assert_eq!(a.copies().len(), MAX_COPIES);
        assert_eq!(a.copies().last().unwrap().document, Document::Draft(0));
    }
    #[test]
    fn caps_apply_to_utf8_bytes_without_splitting_text() {
        let mut a = Archive::default();
        let text = "é".repeat(MAX_TEXT / 2);
        for i in 0..30 {
            a.record(Document::Draft(i), Reason::Manual, "txt".into(), &text, i);
        }
        assert_eq!(a.copies().len(), MAX_TOTAL / MAX_TEXT);
        assert_eq!(a.copies()[0].text.len(), MAX_TEXT);
        assert_eq!(
            a.record(
                Document::Draft(99),
                Reason::Manual,
                "txt".into(),
                &format!("{text}a"),
                42
            ),
            Recorded::TooLarge
        );
        assert_eq!(a.copies()[0].document, Document::Draft(29));
        a.clear_copies();
        for i in 0..35 {
            a.record(Document::Draft(i), Reason::Manual, "txt".into(), "", i);
        }
        assert_eq!(a.copies().len(), MAX_COPIES);
        assert_eq!(a.last_draft_number(), 34);
    }
}
