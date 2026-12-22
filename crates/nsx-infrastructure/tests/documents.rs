use nsx_infrastructure::{Encoding, Ending, Stamp, changed, load, save};
use std::fs;
use tempfile::tempdir;

#[test]
fn roundtrips_bom_unicode_legacy_and_newlines() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("資料.txt");
    for encoding in [
        Encoding::Utf8,
        Encoding::Utf8Bom,
        Encoding::Utf16Le,
        Encoding::Utf16Be,
        Encoding::Windows1252,
    ] {
        let text = if encoding == Encoding::Windows1252 {
            "café\n€"
        } else {
            "資料\n📝"
        };
        for ending in [Ending::Lf, Ending::Crlf] {
            let stamp = save(&path, text, encoding, ending, None).unwrap();
            assert!(!changed(&path, &stamp));
            let loaded = load(&path).unwrap();
            assert_eq!(loaded.stamp, stamp);
            assert_eq!(loaded.text, text);
            assert_eq!(loaded.encoding, encoding);
            assert_eq!(loaded.ending, ending);
            assert_eq!(encoding.to_string().parse::<Encoding>().unwrap(), encoding);
            assert_eq!(stamp.to_string().parse::<Stamp>().unwrap(), stamp);
        }
    }
}

#[test]
fn conflicting_edits_and_deletions_are_detected() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("doc");
    let stamp = save(&path, "first", Encoding::Utf8, Ending::Lf, None).unwrap();
    let write = || save(&path, "hello", Encoding::Utf8, Ending::Lf, Some(&stamp));
    fs::write(&path, "other").unwrap();
    assert!(changed(&path, &stamp));
    assert!(write().is_err());
    assert_eq!(fs::read(&path).unwrap(), b"other");
    fs::remove_file(&path).unwrap();
    assert!(write().is_err());
    assert!(dir.path().read_dir().unwrap().next().is_none());
}

#[test]
fn refuses_lossy_saving_and_damaged_input() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("doc");
    fs::write(&path, b"\xe9\r\n").unwrap();
    let loaded = load(&path).unwrap();
    assert_eq!(loaded.text, "é\n");
    assert!(
        save(
            &path,
            "☃",
            loaded.encoding,
            loaded.ending,
            Some(&loaded.stamp)
        )
        .is_err()
    );
    assert_eq!(fs::read(&path).unwrap(), b"\xe9\r\n");
    for bad in [
        &b"\xff\xfeA"[..],
        b"\xfe\xff\xd8\x00",
        b"\xef\xbb\xbf\xff",
        b"x\0y",
    ] {
        fs::write(&path, bad).unwrap();
        assert!(load(&path).is_err());
    }
}

#[test]
fn normalizes_crlf_exactly_once_and_preserves_final_newline() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("doc");
    fs::write(&path, b"a\r\nb\nc\rd").unwrap();
    let loaded = load(&path).unwrap();
    assert_eq!(loaded.text, "a\nb\nc\nd");
    save(
        &path,
        "a\r\nb\nc\rd",
        Encoding::Utf8,
        loaded.ending,
        Some(&loaded.stamp),
    )
    .unwrap();
    assert_eq!(fs::read(path).unwrap(), b"a\r\nb\r\nc\r\nd");
}
