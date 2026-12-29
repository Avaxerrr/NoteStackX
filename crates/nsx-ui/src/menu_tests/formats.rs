use super::*;
use crate::formats::{Action, View};

#[test]
#[ignore = "timing sample with generated rows"]
fn table_update_timings() {
    for n in [1000, 10_000, 20_000] {
        let source = (0..n)
            .map(|i| format!("{i:06},\"Example, row {i}\",2026-01-01,123.00,ok\n"))
            .collect::<String>();
        let mut app = opened("bench.csv", &source);
        send(&mut app, Msg::Formats(Action::Table));
        let mut times = Vec::new();
        let mut frames = Vec::new();
        let mut window = Window::new(&app);
        for i in 0..35 {
            let t = app.tab();
            let event = Msg::Formats(Action::Cell(
                t.id,
                t.history.revision,
                n / 2,
                2,
                format!("2026-02-{i:02}"),
            ));
            let now = Instant::now();
            send(&mut app, event);
            let update = now.elapsed();
            window.prepare(&app, Size::new(1280., 800.));
            if i >= 5 {
                times.push(update.as_secs_f64() * 1000.);
                frames.push(now.elapsed().as_secs_f64() * 1000.);
            }
        }
        frames.sort_by(f64::total_cmp);
        println!(
            "{n} rows, update through draw commands median {:.3} ms, p95 {:.3} ms",
            frames[14], frames[28]
        );
        times.sort_by(f64::total_cmp);
        assert_eq!(app.tab().source().matches("2026-02-34").count(), 1);
        println!(
            "{n} rows, cell update median {:.3} ms, p95 {:.3} ms",
            times[14], times[28]
        );
    }
}
fn opened(name: &str, content: &str) -> App {
    let mut app = boot(None, true);
    let rich = matches!(name, "draft.docx" | "draft.rtf" | "draft.odt").then(Default::default);
    send(
        &mut app,
        Msg::Loaded(
            name.into(),
            Ok(Loaded {
                file: file(name),
                text: content.into(),
                rich,
            }),
            None,
        ),
    );
    app
}
#[test]
fn office_imports_have_no_autosave_destination() {
    for name in ["draft.docx", "draft.odt", "draft.rtf", "draft.xlsx"] {
        let app = opened(name, "A\tB\nhello\t001");
        let t = app.tab();
        assert!(t.history.dirty() && t.file.is_none());
        assert_eq!(t.title(), "draft (copy)");
        assert!(t.snapshot().file.is_none());
        assert_eq!(
            matches!(t.extra_view, View::Grid(_)),
            name.ends_with("xlsx")
        );
        let mut w = Window::new(&app);
        w.paint(&app);
    }
}
#[test]
fn table_edits_use_the_editor_history_and_reject_stale_cell_events() {
    for (name, sep) in [("table.csv", ","), ("table.tsv", "\t")] {
        let text = format!("id{sep}text\n001{sep}B\n002{sep}A");
        let mut app = opened(name, &text);
        send(&mut app, Msg::Formats(Action::Table));
        let mut w = Window::new(&app);
        w.paint_scaled(&app, Size::new(720., 420.), 1.);
        let id = app.tab().id;
        let rev = app.tab().history.revision;
        for s in ["003", "stale"] {
            send(
                &mut app,
                Msg::Formats(Action::Cell(id, rev, 1, 0, s.into())),
            );
        }
        assert_eq!(app.tab().source(), text.replace("001", "003"));
        send(&mut app, Msg::Formats(Action::AddColumn));
        send(&mut app, Msg::Formats(Action::AddRow));
        send(&mut app, Msg::Formats(Action::Filter("A".into())));
        w.paint(&app);
        send(&mut app, Msg::Formats(Action::Source));
        for _ in 0..3 {
            send(&mut app, Msg::Undo(false))
        }
        assert_eq!(app.tab().source(), text);
    }
}
#[test]
fn html_preview_is_revision_scoped_and_reversible() {
    for name in ["draft.htm", "draft.html"] {
        let mut app = opened(name, "<b>Hello</b>");
        let (id, rev) = (app.tab().id, app.tab().history.revision);
        send(&mut app, Msg::Formats(Action::Html));
        send(
            &mut app,
            Msg::Formats(Action::HtmlReady(id, rev + 1, Ok("stale".into()))),
        );
        assert!(!matches!(app.tab().extra_view, View::Html(..)));
        send(
            &mut app,
            Msg::Formats(Action::HtmlReady(id, rev, Ok("Hello".into()))),
        );
        assert!(matches!(app.tab().extra_view, View::Html(..)));
        Window::new(&app).paint(&app);
        send(&mut app, Msg::Formats(Action::Source));
        assert_eq!(app.tab().source(), "<b>Hello</b>");
    }
}
#[test]
fn pdf_navigation_never_replaces_a_draft_or_reopens_after_close() {
    let mut app = boot(None, true);
    paste(&mut app, "draft");
    #[derive(Debug)]
    struct TestPdf;
    impl nsx_application::PdfDocument for TestPdf {
        fn count(&self) -> u32 {
            3
        }
        fn render(&self, index: u32) -> Result<Vec<u8>, String> {
            assert_ne!(index, 0, "should reuse the previous page");
            Ok(tiny_skia::Pixmap::new(10, 10)
                .unwrap()
                .encode_png()
                .unwrap())
        }
    }
    let document = Arc::new(TestPdf);
    let weak = Arc::downgrade(&document);
    send(
        &mut app,
        Msg::Formats(Action::PdfReady(
            0,
            "sample.pdf".into(),
            0,
            Ok(crate::formats::RenderedPage {
                document,
                image: iced::widget::image::Handle::from_rgba(1, 1, vec![0; 4]),
            }),
        )),
    );
    Window::new(&app).paint(&app);
    let rt = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let next = workloads::completion(&rt, app.update(Msg::Formats(Action::PdfStep(1))));
    send(&mut app, next);
    for (step, title) in [(-1, "sample.pdf (1/3)"), (1, "sample.pdf (2/3)")] {
        send(&mut app, Msg::Formats(Action::PdfStep(step)));
        assert_eq!(app.desktop.pdf.as_ref().unwrap().title(), title);
    }
    let late = workloads::completion(&rt, app.update(Msg::Formats(Action::PdfStep(1))));
    send(&mut app, Msg::Formats(Action::Close));
    send(&mut app, late);
    assert!(app.desktop.pdf.is_none());
    assert!(weak.upgrade().is_none());
    assert_eq!(app.tab().source(), "draft");
}

#[test]
fn table_splices_quoted_ragged_and_multiline_rows_and_undoes_them() {
    let text = "a,b,c,d,e,f,g,h,i\n\"first\n二\",é,003\né\n";
    let mut app = opened("sheet.csv", text);
    send(&mut app, Msg::Formats(Action::Table));
    for (r, c, value) in [
        (1, 1, "猫,\"3\""),
        (1, 2, "🐈"),
        (2, 8, "lead"),
        (2, 5, "📝"),
        (2, 8, ""),
    ] {
        send(&mut app, Msg::Formats(Action::Columns(c / 8 * 8)));
        let t = app.tab();
        let message = Msg::Formats(Action::Cell(t.id, t.history.revision, r, c, value.into()));
        send(&mut app, message);
        Window::new(&app).paint_scaled(&app, Size::new(720., 420.), 1.);
    }
    assert_eq!(
        app.tab().source(),
        "a,b,c,d,e,f,g,h,i\n\"first\n二\",\"猫,\"\"3\"\"\",🐈\né,,,,,📝,,,\"\"\n"
    );
    send(&mut app, Msg::Formats(Action::Source));
    for _ in 0..5 {
        send(&mut app, Msg::Undo(false))
    }
    assert_eq!(app.tab().source(), text);
}

#[test]
fn table_sort_and_filter_respect_newer_requests_and_edits() {
    let rt = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let mut app = opened("sheet.csv", "name,id\nZulu,1\nAlpha,2");
    send(&mut app, Msg::Formats(Action::Table));
    let work = |app: &mut App, a| workloads::completion(&rt, app.update(Msg::Formats(a)));
    let early = work(&mut app, Action::Sort(false));
    let filter = work(&mut app, Action::Filter("alpha".into()));
    send(&mut app, filter);
    send(&mut app, early);
    Window::new(&app).paint(&app);
    assert_eq!(app.tab().source(), "name,id\nZulu,1\nAlpha,2");
    let late = work(&mut app, Action::Sort(false));
    let t = app.tab();
    let edit = Msg::Formats(Action::Cell(t.id, t.history.revision, 2, 1, "4".into()));
    send(&mut app, edit);
    send(&mut app, late);
    assert_eq!(app.tab().source(), "name,id\nZulu,1\nAlpha,4");
    let valid = work(&mut app, Action::Sort(false));
    send(&mut app, valid);
    assert_eq!(app.tab().source(), "name,id\nAlpha,4\nZulu,1");
    let stale = work(&mut app, Action::Sort(true));
    let original = app.tab().id;
    send(&mut app, Msg::New(false));
    assert_ne!(app.tab().id, original);
    send(&mut app, Msg::Select(original));
    send(&mut app, stale);
    assert_eq!(app.tab().source(), "name,id\nAlpha,4\nZulu,1");
    send(&mut app, Msg::Formats(Action::Source));
    send(&mut app, Msg::Undo(false));
    assert_eq!(app.tab().source(), "name,id\nZulu,1\nAlpha,4");
}
