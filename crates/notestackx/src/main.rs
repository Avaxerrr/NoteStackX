#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
#![forbid(unsafe_code)]

mod pictures;
mod updates;
use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use nsx_application::{FileInfo, FileKind, Loaded, Services, Spelling};
use nsx_formats::{encode_nsxd, export_html, is_notestack_document, language_for};
use nsx_infrastructure::{self as storage, Encoding, Ending, SessionLock, Stamp};

#[derive(Default)]
struct Backend {
    probe: storage::DiskProbe,
    degraded: AtomicBool,
    encrypted: AtomicBool,
    // Private windows never touch the shared recovery store.
    session: Option<SessionLock>,
}

fn has_extension(path: &Path, ext: &str) -> bool {
    path.extension()
        .is_some_and(|s| s.eq_ignore_ascii_case(ext))
}

fn file_info(path: &Path, encoding: Encoding, ending: Ending, stamp: Stamp) -> FileInfo {
    FileInfo {
        path: path.to_owned(),
        encoding: encoding.to_string(),
        crlf: ending == Ending::Crlf,
        stamp: stamp.to_string(),
    }
}

#[cfg(windows)]
#[derive(Debug)]
struct WindowsPdf(nsx_platform::Pdf);
#[cfg(windows)]
impl nsx_application::PdfDocument for WindowsPdf {
    fn count(&self) -> u32 {
        self.0.count()
    }
    fn render(&self, index: u32) -> Result<Vec<u8>, String> {
        self.0.render(index)
    }
    fn print(&self, owner: isize) -> Result<bool, String> {
        self.0.print(owner)
    }
}

impl Services for Backend {
    fn export_docx(
        &self,
        path: &Path,
        text: &str,
        rich: Option<&nsx_application::rich::Rich>,
    ) -> Result<(), String> {
        if !has_extension(path, "docx") {
            return Err("Choose a new .docx filename.".into());
        }
        storage::export_new(path, &nsx_formats::office::docx(text, rich)?)
    }
    fn html_preview(&self, source: &str) -> Result<String, String> {
        nsx_formats::html_preview(source)
    }
    fn launch_reader(&self, path: &Path) -> Result<(), String> {
        // The reader bypasses session acquisition. Use a literal path even for
        // filenames that start with a switch, and never invoke the shell.
        std::env::current_exe()
            .and_then(|exe| std::process::Command::new(exe).arg("--").arg(path).spawn())
            .map(|_| ())
            .map_err(|e| format!("Could not launch the PDF reader. {e}"))
    }
    #[cfg(windows)]
    fn open_pdf(&self, path: &Path) -> Result<Arc<dyn nsx_application::PdfDocument>, String> {
        let (bytes, _) = storage::read_import(path)?;
        Ok(Arc::new(WindowsPdf(nsx_platform::Pdf::open(&bytes)?)))
    }
    #[cfg(windows)]
    fn listen_launches(
        &self,
        window: isize,
        accept: Box<dyn FnMut(Vec<PathBuf>) -> bool + Send>,
    ) -> Result<(), String> {
        let session = self
            .session
            .as_ref()
            .ok_or("A private window cannot receive launches.")?;
        nsx_platform::instance::listen(session.directory()?, window, accept)
    }

    fn build(&self) -> nsx_application::updates::Build {
        updates::build()
    }
    fn check_update(&self) -> Result<Option<nsx_application::updates::Release>, String> {
        updates::check()
    }
    fn download_update(
        &self,
        release: &nsx_application::updates::Release,
        progress: &std::sync::atomic::AtomicU64,
    ) -> Result<nsx_application::updates::Download, String> {
        if self.session.is_none() {
            return Err("Use your regular window to update.".into());
        }
        updates::download(release, progress)
    }
    fn open_project(&self, link: nsx_application::updates::Link) -> Result<(), String> {
        updates::open(link)
    }
    fn attach_picture(
        &self,
        note: &Path,
        source: Option<&Path>,
        data: &[u8],
        extension: &str,
    ) -> Result<String, String> {
        if let Some(parent) = note.parent() {
            pictures::check_local(parent)?;
        }
        storage::attach_picture(note, source, data, extension)
    }
    #[cfg(windows)]
    fn print_styled(
        &self,
        pages: usize,
        size: (u32, u32),
        render: &dyn Fn(usize) -> Vec<u8>,
    ) -> Result<bool, String> {
        nsx_platform::print_styled(pages, size, render)
    }
    #[cfg(windows)]
    fn print(&self, pages: &[String]) -> Result<bool, String> {
        nsx_platform::print(pages)
    }
    #[cfg(windows)]
    fn associations(&self, enable: bool) -> Result<(), String> {
        nsx_platform::associations(enable)
    }
    #[cfg(windows)]
    fn quick_note(&self, notify: Box<dyn Fn() + Send>) -> Result<Box<dyn Send>, String> {
        nsx_platform::quick_note(notify)
    }

    fn remote_picture(&self, url: &str) -> Result<Vec<u8>, String> {
        pictures::fetch(url)
    }
    fn read_picture(&self, path: &Path) -> Result<Vec<u8>, String> {
        use std::io::Read;
        pictures::check_local(path)?;
        if path.as_os_str().to_string_lossy().starts_with("\\\\")
            || path.is_symlink()
            || !path.is_file()
        {
            return Err("Choose a regular local file.".into());
        }
        let file = std::fs::File::open(path).map_err(|_| "Could not open picture.")?;
        if !file.metadata().is_ok_and(|meta| meta.is_file()) {
            return Err("Choose a regular picture file.".into());
        }
        let limit = nsx_application::rich::MAX_IMAGE_BYTES;
        let mut data = Vec::new();
        file.take((limit + 1) as u64)
            .read_to_end(&mut data)
            .map_err(|_| "Could not read picture.")?;
        if data.len() > limit {
            return Err("Choose a picture under 4 MiB.".into());
        }
        Ok(data)
    }
    fn save_rich(
        &self,
        path: &Path,
        source: &str,
        rich: &nsx_application::rich::Rich,
        previous: Option<&FileInfo>,
    ) -> Result<FileInfo, String> {
        if !is_notestack_document(path) {
            return Err("Save rich documents with the .nsx extension.".into());
        }
        let expected = previous.map(|f| f.stamp.parse::<Stamp>()).transpose()?;
        let json = nsx_formats::encode_rich(source, rich)?;
        let stamp = storage::save(path, &json, Encoding::Utf8, Ending::Lf, expected.as_ref())?;
        Ok(file_info(path, Encoding::Utf8, Ending::Lf, stamp))
    }
    fn load(&self, path: &Path) -> Result<Loaded, String> {
        if let Some(kind) = nsx_application::ImportKind::detect(path) {
            let (bytes, stamp) = storage::read_import(path)?;
            let (text, rich) = nsx_formats::office::import(kind, &bytes)?;
            return Ok(Loaded {
                text,
                rich: rich.map(Arc::new),
                file: file_info(path, Encoding::Utf8, Ending::Lf, stamp),
            });
        }
        allow_text_destination(path)?;
        let mut rich = None;
        let mut doc = storage::load(path)?;
        if is_notestack_document(path) {
            if !matches!(doc.encoding, Encoding::Utf8 | Encoding::Utf8Bom) {
                return Err("A NoteStackX document must be encoded in UTF-8.".into());
            }
            (doc.text, rich) = nsx_formats::decode_document(&doc.text)?;
            // The JSON container's physical line endings do not describe the note.
            doc.ending = source_ending(&doc.text);
        }
        Ok(Loaded {
            rich,
            file: file_info(path, doc.encoding, doc.ending, doc.stamp),
            text: doc.text,
        })
    }

    fn save(
        &self,
        path: &Path,
        source: &str,
        previous: Option<&FileInfo>,
    ) -> Result<FileInfo, String> {
        // Save As can point back to the same file through another spelling.
        allow_text_destination(path)?;
        // Retain the stale-file check and original encoding in that case.
        let previous = previous.filter(|file| {
            file.path == path
                || matches!(
                    (file.path.canonicalize(), path.canonicalize()),
                    (Ok(a), Ok(b)) if a == b
                )
        });
        let expected = previous
            .map(|file| file.stamp.parse::<Stamp>())
            .transpose()?;
        let (encoding, ending, container) = if is_notestack_document(path) {
            (
                Encoding::Utf8,
                source_ending(source),
                Some(encode_nsxd(source)?),
            )
        } else if let Some(file) = previous {
            let ending = if file.crlf { Ending::Crlf } else { Ending::Lf };
            (file.encoding.parse()?, ending, None)
        } else {
            (Encoding::Utf8, Ending::default(), None)
        };
        let stamp = storage::save(
            path,
            container.as_deref().unwrap_or(source),
            encoding,
            ending,
            expected.as_ref(),
        )?;
        Ok(file_info(path, encoding, ending, stamp))
    }

    fn save_as_text(
        &self,
        path: &Path,
        source: &str,
        previous: Option<&FileInfo>,
        encoding: &str,
        crlf: bool,
    ) -> Result<FileInfo, String> {
        allow_text_destination(path)?;
        if is_notestack_document(path) {
            return Err("Choose a text file. NoteStackX documents use UTF-8 JSON.".into());
        }
        let encoding = encoding.parse::<Encoding>()?;
        let ending = if crlf { Ending::Crlf } else { Ending::Lf };
        let expected = previous.map(|f| f.stamp.parse::<Stamp>()).transpose()?;
        let stamp = storage::save(path, source, encoding, ending, expected.as_ref())?;
        Ok(file_info(path, encoding, ending, stamp))
    }

    fn changed(&self, file: &FileInfo) -> Result<bool, String> {
        self.probe.changed(&file.path, &file.stamp.parse()?)
    }

    fn language(&self, path: &Path) -> String {
        language_for(path).into()
    }

    fn check(&self, text: &str, language: &str) -> Result<Vec<Spelling>, String> {
        Ok(nsx_platform::spellcheck(text, language)?
            .into_iter()
            .map(|error| Spelling {
                word: error.word,
                range: error.range,
                suggestions: error.suggestions,
            })
            .collect())
    }

    fn restore(&self) -> Result<Option<String>, String> {
        let Some(session) = &self.session else {
            return Ok(None);
        };
        let checkpoint = session.restore()?;
        self.degraded.store(
            checkpoint.as_ref().is_some_and(|c| c.degraded),
            Ordering::Relaxed,
        );
        self.encrypted.store(
            checkpoint.as_ref().is_some_and(|c| c.encrypted),
            Ordering::Relaxed,
        );
        Ok(checkpoint.map(|c| c.json))
    }

    fn recovery_degraded(&self) -> bool {
        self.degraded.load(Ordering::Relaxed)
    }

    fn persist(&self, json: &str) -> Result<(), String> {
        let Some(session) = &self.session else {
            return Ok(());
        };
        session.persist(json, None)
    }

    fn recovery_encrypted(&self) -> bool {
        self.encrypted.load(Ordering::Relaxed)
    }

    fn persist_session(&self, json: &str, encrypted: bool) -> Result<(), String> {
        let session = self
            .session
            .as_ref()
            .ok_or("Cannot write recovery from a private window.")?;
        session.persist(json, Some(encrypted))?;
        self.degraded.store(false, Ordering::Relaxed);
        self.encrypted.store(encrypted, Ordering::Relaxed);
        Ok(())
    }

    fn clear(&self) -> Result<(), String> {
        let Some(session) = &self.session else {
            return Ok(());
        };
        session.clear()
    }

    fn export_rich(
        &self,
        path: &Path,
        source: &str,
        rich: &nsx_application::rich::Rich,
    ) -> Result<(), String> {
        if !has_extension(path, "html") || path.is_symlink() {
            return Err("Choose a regular file ending in .html for the export.".into());
        }
        let page = nsx_formats::export_rich(source, rich)?;
        storage::save(path, &page, Encoding::Utf8, Ending::Lf, None)?;
        Ok(())
    }
    fn export(&self, path: &Path, source: &str) -> Result<(), String> {
        if !has_extension(path, "html") || path.is_symlink() {
            return Err("Choose a regular file ending in .html for the export.".into());
        }
        storage::save(path, &export_html(source), Encoding::Utf8, Ending::Lf, None)?;
        Ok(())
    }
}

fn source_ending(source: &str) -> Ending {
    if source.contains("\r\n") {
        Ending::Crlf
    } else {
        Ending::Lf
    }
}
fn allow_text_destination(path: &Path) -> Result<(), String> {
    if !FileKind::detect(path).permits_text_save() {
        return Err("This format cannot be used as a text file. Save a .nsx or .txt copy, or export to a new Word document.".into());
    }
    Ok(())
}

fn arguments(args: impl IntoIterator<Item = OsString>) -> (bool, Vec<PathBuf>) {
    let mut private = false;
    let mut flags = true;
    let mut paths = Vec::new();
    for arg in args {
        if flags && arg == "--private" {
            private = true;
        } else if flags && arg == "--" {
            flags = false;
        } else {
            paths.push(PathBuf::from(arg));
        }
    }
    (private, paths)
}

#[cfg(windows)]
fn launch(paths: &[PathBuf]) -> Result<Option<SessionLock>, String> {
    use std::time::{Duration, Instant};
    let dir = storage::data_dir()?;
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(lock) = storage::try_acquire_lock()? {
            return Ok(Some(lock));
        }
        if nsx_platform::instance::forward(&dir, paths)? {
            return Ok(None);
        }
        if Instant::now() >= deadline {
            return Err("Another window owns this session but isn't accepting files. If you just updated, restart that window.".into());
        }
        // Only the short-lived launcher waits. The owner may be restoring
        // drafts or completing its final checkpoint during simultaneous opens.
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn split_launch(paths: Vec<PathBuf>) -> (Vec<PathBuf>, Vec<PathBuf>) {
    paths
        .into_iter()
        .partition(|p| FileKind::detect(p) == FileKind::Pdf)
}

fn main() {
    let (private, paths) = arguments(std::env::args_os().skip(1));
    // The next launch may restore this session from a different working directory.
    let paths = paths
        .into_iter()
        .map(|path| std::path::absolute(&path).unwrap_or(path))
        .collect::<Vec<_>>();
    // Route before acquiring or forwarding the editor's recovery lock. A
    // PDF-only launch must never restore, create, or persist an editor tab.
    let (mut readers, paths) = split_launch(paths);
    let standalone = if paths.is_empty() {
        readers.pop()
    } else {
        None
    };
    for path in readers {
        if let Err(error) = Backend::default().launch_reader(&path) {
            nsx_ui::show_error(&error);
        }
    }
    if let Some(path) = standalone {
        nsx_ui::run_reader(Arc::new(Backend::default()), path);
        return;
    }
    let session = if private {
        None
    } else {
        #[cfg(windows)]
        match launch(&paths) {
            Ok(Some(lock)) => Some(lock),
            Ok(None) => return,
            Err(error) if nsx_ui::offer_private_window(&error) => None,
            Err(_) => return,
        }
        #[cfg(not(windows))]
        {
            storage::acquire_lock().ok()
        }
    };
    let backend = Arc::new(Backend {
        session,
        ..Default::default()
    });
    nsx_ui::run(backend.clone(), paths, backend.session.is_none());
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn split_mixed_launch_preserves_all_paths_in_order() {
        let (readers, tabs) = split_launch(
            [
                "a.PDF",
                "draft.txt",
                "b.pdf",
                "invoice.docx",
                "other.pdf.md",
            ]
            .map(PathBuf::from)
            .into(),
        );
        assert_eq!(readers, ["a.PDF", "b.pdf"].map(PathBuf::from));
        assert_eq!(
            tabs,
            ["draft.txt", "invoice.docx", "other.pdf.md"].map(PathBuf::from)
        );
        assert!(split_launch(vec!["one.pdf".into()]).1.is_empty());
        assert_eq!(split_launch(vec![]), (vec![], vec![]));
    }

    #[test]
    fn office_exports_never_replace_an_original_or_fall_back_to_text() {
        let b = Backend::default();
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("Draft.DOCX");
        b.export_docx(&path, "Hello\n世界", None).unwrap();
        let original = fs::read(&path).unwrap();
        let imported = b.load(&path).unwrap();
        assert_eq!(imported.text, "Hello\n世界");
        assert!(b.export_docx(&path, "changed", None).is_err());
        assert!(b.save(&path, "changed", Some(&imported.file)).is_err());
        assert_eq!(fs::read(&path).unwrap(), original);
        for ext in [
            "docx", "odt", "rtf", "xlsx", "pdf", "doc", "xls", "docm", "pptx",
        ] {
            let path = root.path().join(format!("guard.{ext}"));
            assert!(b.save(&path, "changed", None).is_err());
            assert!(
                b.save_as_text(&path, "changed", None, "UTF-8", false)
                    .is_err()
            );
            assert!(!path.exists());
        }
    }
    #[test]
    fn table_edits_retain_bom_newlines_quotes_and_conflict_checks() {
        let backend = Backend::default();
        let root = tempfile::tempdir().unwrap();
        for (ext, sep) in [("csv", ","), ("tsv", "\t")] {
            let path = root.path().join(format!("sample.{ext}"));
            let data = format!("\u{feff}Code{sep}City\r\n001{sep}\"A{sep}B\"\r\n");
            fs::write(&path, &data).unwrap();
            let doc = backend.load(&path).unwrap();
            let mut table = nsx_application::table::Table::parse(&doc.text, ext == "tsv").unwrap();
            let mut lines: Vec<_> = doc.text.split('\n').map(str::to_owned).collect();
            let change = table.edit_cell(&lines[1], 1, 0, "002").unwrap().unwrap();
            lines[change.line].replace_range(change.columns, &change.replacement);
            let updated = lines.join("\n");
            backend.save(&path, &updated, Some(&doc.file)).unwrap();
            assert_eq!(
                fs::read_to_string(&path).unwrap(),
                data.replace("001", "002")
            );
            assert!(backend.save(&path, &doc.text, Some(&doc.file)).is_err());
        }
    }

    #[test]
    fn explicit_text_conversion_keeps_conflict_checks_and_refuses_lossy_outputs() {
        let backend = Backend::default();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("example.txt");
        let before = backend.save(&path, "test", None).unwrap();
        let next = backend
            .save_as_text(&path, "Ω\n", Some(&before), "UTF-16 BE", true)
            .unwrap();
        assert_eq!(
            fs::read(&path).unwrap(),
            [0xfe, 0xff, 3, 0xa9, 0, 13, 0, 10]
        );
        assert!(next.crlf);
        assert_eq!(backend.load(&path).unwrap().file, next);
        for (label, text) in [
            ("Windows-1252", "Ω"),
            ("Windows-1252", "Ã©"),
            ("UTF-8", "\u{feff}text"),
            ("Unknown", "invalid"),
        ] {
            assert!(
                backend
                    .save_as_text(&path, text, Some(&next), label, false)
                    .is_err()
            );
            assert_eq!(backend.load(&path).unwrap().file, next);
        }
        assert!(
            backend
                .save_as_text(&path, "old", Some(&before), "UTF-8", false)
                .is_err()
        );
        assert_eq!(backend.load(&path).unwrap().file, next);
        let native = dir.path().join("test.NSX");
        assert!(
            backend
                .save_as_text(&native, "text", None, "UTF-8", false)
                .is_err()
        );
        assert!(!native.exists());
    }

    #[test]
    fn options_and_literal_filenames_are_separate() {
        let (private, paths) =
            arguments(["--private", "note.txt", "--", "--private"].map(OsString::from));
        assert!(private);
        assert_eq!(
            paths,
            [PathBuf::from("note.txt"), PathBuf::from("--private")]
        );
    }

    #[test]
    fn rich_v2_saves_with_fingerprint_and_rejects_lossy_downgrade() {
        let backend = Backend::default();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("rich.nsx");
        let blank = dir.path().join("blank.nsx");
        backend
            .save_rich(&blank, "", &nsx_application::rich::Rich::default(), None)
            .unwrap();
        assert!(backend.load(&blank).unwrap().rich.is_some());
        let (text, styles) =
            nsx_formats::decode_document(include_str!("../../nsx-formats/tests/rich-v2.nsx"))
                .unwrap();
        let styles = styles.unwrap();
        let first = backend.save_rich(&path, &text, &styles, None).unwrap();
        let loaded = backend.load(&path).unwrap();
        assert_eq!(loaded.rich.as_deref(), Some(styles.as_ref()));
        assert_eq!(loaded.text, text);
        assert!(
            backend
                .save_rich(&dir.path().join("plain.txt"), &text, &styles, None)
                .is_err()
        );
        let next = backend
            .save_rich(&path, &(text.clone() + "!"), &styles, Some(&first))
            .unwrap();
        assert_ne!(next, first);
        assert!(
            backend
                .save_rich(&path, &text, &styles, Some(&first))
                .is_err()
        );
        assert_eq!(backend.load(&path).unwrap().file, next);
    }
    #[test]
    fn legacy_save_and_save_as_nsx_preserve_the_same_document() {
        let backend = Backend::default();
        let directory = tempfile::tempdir().unwrap();
        let old = directory.path().join("legacy.NsXd");
        let new = directory.path().join("new.nsx");
        fs::write(&old, r##"{"v":1,"blocks":[{"markdown":"# Old"}]}"##).unwrap();
        let doc = backend.load(&old).unwrap();
        assert_eq!(doc.text, "# Old");
        let text = "# Edited 🦀\n\ntext  \n";
        backend.save(&old, text, Some(&doc.file)).unwrap();
        let bytes = fs::read(&old).unwrap();
        backend.save(&new, text, None).unwrap();
        assert_eq!(fs::read(&new).unwrap(), bytes);
        assert_eq!(backend.load(&new).unwrap().text, text);
        let unknown = r#"{"v":2,"blocks":[{"markdown":"test"}]}"#;
        fs::write(&new, unknown).unwrap();
        assert!(backend.load(&new).is_err());
        assert_eq!(fs::read(&old).unwrap(), bytes);
        assert_eq!(fs::read_to_string(&new).unwrap(), unknown);
    }

    #[test]
    fn native_document_stores_source_and_checks_for_external_edits() {
        let backend = Backend::default();
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("example.NSX");
        let source = "## 🍓\r\n- [ ] Add more\r\n";
        let file = backend.save(&path, source, None).unwrap();
        let loaded = backend.load(&path).unwrap();
        assert_eq!(loaded.file, file);
        assert!(!backend.changed(&file).unwrap());
        assert_eq!(loaded.text, source);
        assert_eq!(backend.language(&path), "md");
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            encode_nsxd(source).unwrap()
        );
        fs::write(&path, "external changes").unwrap();
        assert!(backend.changed(&file).unwrap());
        assert!(backend.load(&path).is_err());
        assert!(backend.save(&path, "more", Some(&file)).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "external changes");
    }

    #[test]
    fn same_path_preserves_encoding_and_line_endings_and_export_checks_extension() {
        let backend = Backend::default();
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("example.txt");
        fs::write(&path, b"\xef\xbb\xbfline\r\n").unwrap();
        let loaded = backend.load(&path).unwrap();
        backend
            .save(&path, "updated\n", Some(&loaded.file))
            .unwrap();
        assert!(backend.export(&path, "export").is_err());
        assert_eq!(fs::read(&path).unwrap(), b"\xef\xbb\xbfupdated\r\n");
        let target = directory.path().join("example.html");
        backend.export(&target, "# Title").unwrap();
        assert!(
            fs::read_to_string(target)
                .unwrap()
                .contains("<h1>Title</h1>")
        );
    }
}
