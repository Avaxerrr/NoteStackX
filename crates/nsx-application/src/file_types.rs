//! A PDF is never a tab. Office imports become detached, editable drafts.
use std::path::Path;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ImportKind {
    Docx,
    Odt,
    Rtf,
    Xlsx,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FileKind {
    Text,
    Markdown,
    Note,
    Csv,
    Tsv,
    Html,
    Pdf,
    Import(ImportKind),
    UnsupportedOffice,
}
use FileKind::*;

pub struct Filter {
    pub label: &'static str,
    pub formats: &'static [(&'static str, FileKind)],
}
pub const EDITABLE: &[Filter] = &[
    Filter {
        label: "Text",
        formats: &[("txt", Text), ("log", Text)],
    },
    Filter {
        label: "Delimited text",
        formats: &[("csv", Csv), ("tsv", Tsv)],
    },
    Filter {
        label: "HTML source",
        formats: &[("html", Html), ("htm", Html)],
    },
    Filter {
        label: "Markdown",
        formats: &[("md", Markdown), ("markdown", Markdown)],
    },
    Filter {
        label: "NoteStackX document",
        formats: &[("nsx", Note), ("nsxd", Note)],
    },
];
pub const OPEN_ONLY: &[Filter] = &[
    Filter {
        label: "Import documents",
        formats: &[
            ("docx", Import(ImportKind::Docx)),
            ("rtf", Import(ImportKind::Rtf)),
            ("odt", Import(ImportKind::Odt)),
            ("xlsx", Import(ImportKind::Xlsx)),
        ],
    },
    Filter {
        label: "PDF reader",
        formats: &[("pdf", Pdf)],
    },
];

impl FileKind {
    pub fn detect(path: &Path) -> Self {
        Self::extension(
            path.extension()
                .and_then(|e| e.to_str())
                .unwrap_or_default(),
        )
    }
    pub fn extension(ext: &str) -> Self {
        EDITABLE
            .iter()
            .chain(OPEN_ONLY)
            .flat_map(|f| f.formats)
            .find_map(|(name, kind)| ext.eq_ignore_ascii_case(name).then_some(*kind))
            .unwrap_or_else(|| {
                if ["doc", "xls", "docm", "xlsm", "pptx"]
                    .iter()
                    .any(|name| ext.eq_ignore_ascii_case(name))
                {
                    UnsupportedOffice
                } else {
                    Text
                }
            })
    }
    pub fn permits_text_save(self) -> bool {
        !matches!(self, Pdf | Import(_) | UnsupportedOffice)
    }
}
impl ImportKind {
    pub fn detect(path: &Path) -> Option<Self> {
        match FileKind::detect(path) {
            Import(k) => Some(k),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_filter_has_one_route_and_save_policy() {
        let mut seen = std::collections::HashSet::new();
        for filter in EDITABLE.iter().chain(OPEN_ONLY) {
            for &(ext, kind) in filter.formats {
                assert!(seen.insert(ext));
                assert_eq!(
                    FileKind::detect(Path::new(&format!("file.{}", ext.to_uppercase()))),
                    kind
                );
                assert_eq!(
                    kind.permits_text_save(),
                    EDITABLE.iter().any(|f| f.label == filter.label)
                );
            }
        }
        assert_eq!(FileKind::detect(Path::new("a.pdf.txt")), Text);
        assert_eq!(FileKind::detect(Path::new("sample.PdF")), Pdf);
        assert!(!FileKind::extension("XLSM").permits_text_save());
    }
}
