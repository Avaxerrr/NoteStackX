//! Minimal in-memory interchange fixtures. No user profile or external resources.
use nsx_application::{ImportKind::*, rich::*};
use nsx_formats::office::*;
use std::io::{Cursor, Write};
use zip::{ZipWriter, write::SimpleFileOptions};

fn archive(parts: &[(&str, &str)]) -> Vec<u8> {
    let mut z = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, src) in parts {
        z.start_file(*name, SimpleFileOptions::default()).unwrap();
        z.write_all(src.as_bytes()).unwrap();
    }
    z.finish().unwrap().into_inner()
}
#[test]
fn docx_reads_direct_styles_and_flattens_table_rows() {
    let bytes = archive(&[(
        "word/document.xml",
        r#"<w:document xmlns:w="urn:word"><w:body>
    <w:p><w:pPr><w:jc w:val="center"/></w:pPr><w:r><w:rPr><w:b/><w:color w:val="11AABB"/></w:rPr><w:t>Résumé</w:t></w:r></w:p>
    <w:tbl><w:tr><w:tc><w:p><w:r><w:t>Name</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>Alice</w:t></w:r></w:p></w:tc></w:tr></w:tbl>
    </w:body></w:document>"#,
    )]);
    let (text, rich) = import(Docx, &bytes).unwrap();
    assert_eq!(text, "Résumé\nName\tAlice");
    let rich = rich.unwrap();
    assert_eq!(rich.alignment_at(0), Alignment::Center);
    assert!(rich.at(1).bold);
    assert_eq!(rich.at(1).color, Some(0x11aabb));
}
#[test]
fn docx_export_preserves_unicode_spaces_tabs_pictures_and_basic_styles() {
    let mut rich = Rich::default();
    let text = "💡 & <text>\n\n Final\tline \n";
    rich.spans.push(Span {
        start: 0,
        end: 4,
        style: Style {
            italic: true,
            face: Face::Serif,
            ..Default::default()
        },
    });
    rich.paragraphs.insert(2, Alignment::Right);
    rich.images.push("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M/wHwAF/gL+Xw7j3QAAAABJRU5ErkJggg==".into());
    rich.positions.insert(0, 2);
    let bytes = docx(text, Some(&rich)).unwrap();
    assert_eq!(import(Docx, &bytes).unwrap(), (text.into(), Some(rich)));
    assert!(docx("invalid\u{1}", None).is_err());
}
#[test]
fn odt_reads_headings_repeated_spaces_and_breaks() {
    let bytes = archive(&[(
        "content.xml",
        r#"<o:document-content xmlns:o="urn:o" xmlns:t="urn:t"><o:body><o:text><t:h>Title</t:h><t:p>Café<t:s t:c="2"/>B<t:line-break/>C<t:tab/>D</t:p></o:text></o:body></o:document-content>"#,
    )]);
    let (text, rich) = import(Odt, &bytes).unwrap();
    assert_eq!(text, "Title\nCafé  B\nC\tD");
    assert!(rich.unwrap().at(0).bold);
}
#[test]
fn rtf_skips_objects_and_preserves_groups_escapes_and_unicode() {
    let (text,rich)=import(Rtf,br"{\rtf1\ansi{\fonttbl{\f0 Test;}}{\b Hello} caf\'e9\par {\*\custom hidden}{\object secret}\u-10179?\u-8704? \{ok\}}").unwrap();
    assert_eq!(text, "Hello café\n😀 {ok}");
    let rich = rich.unwrap();
    assert!(rich.at(1).bold);
    assert!(!rich.at(6).bold);
    assert!(import(Rtf, br"{\rtf1\bin9999 x}").is_err());
}
#[test]
fn xlsx_uses_first_visible_sheet_sparse_columns_and_cached_values() {
    let bytes = archive(&[
        (
            "xl/workbook.xml",
            r#"<workbook xmlns:r="urn:r"><sheets><sheet state="hidden" r:id="hidden"/><sheet r:id="id4"/></sheets></workbook>"#,
        ),
        (
            "xl/_rels/workbook.xml.rels",
            r#"<Relationships><Relationship Id="id4" Target="/xl/worksheets/sheet4.xml"/></Relationships>"#,
        ),
        ("xl/sharedStrings.xml", r#"<sst><si><t>001</t></si></sst>"#),
        (
            "xl/worksheets/sheet4.xml",
            r#"<worksheet><sheetData><row r="1"><c r="A1" t="s"><v>0</v></c><c r="C1" t="inlineStr"><is><t>猫</t></is></c></row><row r="3"><c r="B3"><f>1+1</f><v>2</v></c><c r="C3"><f>UNKNOWN()</f></c></row></sheetData></worksheet>"#,
        ),
    ]);
    assert_eq!(
        import(Xlsx, &bytes).unwrap(),
        ("001\t\t猫\n\n\t2\t[uncalculated]".into(), None)
    );
}
#[test]
fn html_preview_is_passive() {
    let body = nsx_formats::html_preview("<h1>Café</h1><script>secret()</script><p>A &amp; B</p>")
        .unwrap();
    assert!(body.contains("Café") && body.contains("A & B") && !body.contains("secret"));
}
#[test]
fn damaged_imports_and_document_types_are_rejected() {
    for kind in [Rtf, Docx, Odt, Xlsx] {
        assert!(import(kind, b"broken").is_err())
    }
    assert!(
        import(
            Docx,
            &archive(&[(
                "word/document.xml",
                "<!DOCTYPE doc SYSTEM 'https://invalid'><doc/>"
            )])
        )
        .is_err()
    );
}
