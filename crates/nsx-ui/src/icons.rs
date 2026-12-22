//! Small, themeable line icons and the NoteStackX paper stack.
use iced::{Color, Element, widget::svg, window};
use std::sync::LazyLock;

// Each path has one static handle. Rebuilding the view only clones its Arc.
macro_rules! glyph {
    ($path:literal) => {{
        static HANDLE: LazyLock<svg::Handle> = LazyLock::new(|| {
            svg::Handle::from_memory(concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="24" height="24"><path fill="none" stroke="black" stroke-width="1.85" stroke-linecap="round" stroke-linejoin="round" d=""#,
                $path,
                r#""/></svg>"#
            ).as_bytes())
        });
        HANDLE.clone()
    }};
}

pub fn icon<'a, Message: 'a>(name: &str, color: Color, size: f32) -> Element<'a, Message> {
    let handle = match name {
        "display" => glyph!(
            "M4 4h16a1 1 0 0 1 1 1v10a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1ZM12 16v4m-4 0h8"
        ),
        "palette" => glyph!(
            "M12 3a9 9 0 0 0 0 18h1a2 2 0 0 0 1.8-3l-.6-1.2a2 2 0 0 1 1.8-3h2a3 3 0 0 0 3-3C21 6.5 17 3 12 3ZM7 11h.4M10 7.5h.4M15 7.5h.4"
        ),
        "pencil" => {
            glyph!("m15 5 4 4m-16 12 1-5L17 3a1.5 1.5 0 0 1 2 0l2 2a1.5 1.5 0 0 1 0 2L8 20Z")
        }
        "new" => glyph!(
            "M14 2.5H6.5a2 2 0 0 0-2 2v15a2 2 0 0 0 2 2h11a2 2 0 0 0 2-2V8L14 2.5V8h5.5M12 11v7m-3.5-3.5h7"
        ),
        "open" => glyph!(
            "M3 18V6a2 2 0 0 1 2-2h4l2.5 2.5H18a2 2 0 0 1 2 2V10M3 18l2.4-7a1.5 1.5 0 0 1 1.4-1h14a1 1 0 0 1 1 1.3l-2.5 7.2A2.2 2.2 0 0 1 17.2 20H5a2 2 0 0 1-2-2Z"
        ),
        "save" => glyph!(
            "M5 3h11l5 5v11a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2ZM7 3v6h9V3M7 21v-7h10v7"
        ),
        "undo" => glyph!("M9 4 3 10l6 6M3 10h11a7 7 0 0 1 7 7v2"),
        "redo" => glyph!("m15 4 6 6-6 6m6-6H10a7 7 0 0 0-7 7v2"),
        "find" => glyph!("M17 10a7 7 0 1 1-14 0 7 7 0 1 1 14 0Zm-2 5 6 6"),
        "spell" => glyph!("m2 16 5-12 5 12M4 12h6m1 6 3 3 8-9"),
        "settings" => glyph!(
            "M9.5 3 10 2h4l1 3 2 1 3-.5 2 3.5-2 2v2l2 2-2 3.5-3-.5-2 1-1 3h-4l-1-3-2-1-3 .5L2 15l2-2v-2L2 9l2-3.5L7 6l2-1ZM15.5 12a3.5 3.5 0 1 1-7 0 3.5 3.5 0 1 1 7 0Z"
        ),
        "moon" => glyph!("M20.5 15a9 9 0 1 1-11-12 8.5 8.5 0 0 0 11 12Z"),
        "sun" => glyph!(
            "M17 12a5 5 0 1 1-10 0 5 5 0 1 1 10 0ZM12 2v2m0 16v2M2 12h2m16 0h2M5 5l1.5 1.5m11 11L19 19M19 5l-1.5 1.5m-11 11L5 19"
        ),
        "close" => glyph!("M5 5l14 14M19 5 5 19"),
        "max" => glyph!("M5 5h14v14H5Z"),
        "min" => glyph!("M5 12h14"),
        "pin" => glyph!("m14 3 7 7m-8-6-4 5-5 1 10 10 1-5 5-4M9 15l-6 6"),
        "down" => glyph!("m5 9 7 7 7-7"),
        "up" => glyph!("m5 15 7-7 7 7"),
        "left" => glyph!("m15 5-7 7 7 7"),
        "right" => glyph!("m9 5 7 7-7 7"),
        "plus" => glyph!("M4 12h16M12 4v16"),
        "file" => glyph!(
            "M14 2.5H6.5a2 2 0 0 0-2 2v15a2 2 0 0 0 2 2h11a2 2 0 0 0 2-2V8L14 2.5V8h5.5M8 12h8m-8 4h5"
        ),
        "markdown" => glyph!(
            "M3.5 5h17A1.5 1.5 0 0 1 22 6.5v11a1.5 1.5 0 0 1-1.5 1.5h-17A1.5 1.5 0 0 1 2 17.5v-11A1.5 1.5 0 0 1 3.5 5ZM5.5 15V9l3 4 3-4v6M17 9v6m-2-2 2 2 2-2"
        ),
        "code" => glyph!("M7 7l-5 5 5 5M17 7l5 5-5 5M14 4l-4 16"),
        "split" => glyph!(
            "M5 4h14a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2ZM12 4v16"
        ),
        "preview" => {
            glyph!("M2 12Q6 5 12 5t10 7q-4 7-10 7T2 12ZM15 12a3 3 0 1 1-6 0 3 3 0 1 1 6 0Z")
        }
        "source" => {
            glyph!("m4 15 12-12a2 2 0 0 1 3 0l2 2a2 2 0 0 1 0 3L9 20l-6 1ZM14 5l5 5M13 21h8")
        }
        "check" => glyph!("m4 12 5 5L20 6"),
        "list" => glyph!("M4 6h.5M9 6h12M4 12h.5M9 12h12M4 18h.5M9 18h12"),
        "task" => glyph!("m2 6 2 2 4-4m3 2h10M2 16l2 2 4-4m3 2h10"),
        "link" => glyph!(
            "M9 14a5 5 0 0 1 1-6l3-3a5 5 0 0 1 7 7l-2 2M15 10a5 5 0 0 1-1 6l-3 3a5 5 0 0 1-7-7l2-2"
        ),
        "quote" => glyph!("M3 5h7v7q0 5-6 7l-1-2q4-2 4-5H3ZM14 5h7v7q0 5-6 7l-1-2q4-2 4-5h-4Z"),
        "image" => glyph!(
            "M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2ZM3 17l4-4 4 4 6-7 4 5M10 8a1.5 1.5 0 1 1-3 0 1.5 1.5 0 1 1 3 0Z"
        ),
        "bold" => glyph!("M7 4h6a4 4 0 1 1 0 8H7Zm0 8h7a4 4 0 1 1 0 8H7Z"),
        "italic" => glyph!("M10 4h9M5 20h9M14.5 4l-5 16"),
        "strike" => glyph!("M17.5 7C17 2 7 2 7 7q0 2 2 3M3 12h18m-6 2q2 1 2 3c0 5-10 5-11 0"),
        "focus" => glyph!("M3 9V4h5m8 0h5v5m0 6v5h-5m-8 0H3v-5"),
        "wrap" => glyph!("M3 5h18M3 11h14a4 4 0 0 1 0 8h-5m3-3-3 3 3 3M3 18h4"),
        "command" | "commands" => {
            glyph!("M9 9H6a3 3 0 1 1 3-3v12a3 3 0 1 1-3-3h12a3 3 0 1 1-3 3V6a3 3 0 1 1 3 3H9Z")
        }
        "keyboard" => glyph!(
            "M4 5h16a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2ZM6 9h.2M10 9h.2M14 9h.2M18 9h.2M6 12h.2M10 12h.2M14 12h.2M18 12h.2M8 15.5h8"
        ),
        "history" | "restore" => glyph!("M3 4v5h5M3 9a9 9 0 1 1 .3 7M12 7v5l3.5 2"),
        "clock" => glyph!("M21 12A9 9 0 1 1 3 12a9 9 0 0 1 18 0ZM12 7v5l3.5 2"),
        "outline" => glyph!("M3 5h18M6 10h12M6 15h9M3 20h18"),
        "sync" => glyph!("M4 9a8 8 0 0 1 14-2l2 2m0-5v5h-5m5 6a8 8 0 0 1-14 2l-2-2m0 5v-5h5"),
        "compare" => glyph!("M3 4h7v16H3zM14 4h7v16h-7z"),
        "private" => glyph!("M5 10h14v11H5zM8 10V7a4 4 0 1 1 8 0v3m-4 4v3"),
        "alert" => glyph!("M12 3 2 21h20ZM12 9v5m0 3v.2"),
        "cut" => glyph!(
            "M9 6a3 3 0 1 1-6 0 3 3 0 0 1 6 0Zm0 12a3 3 0 1 1-6 0 3 3 0 0 1 6 0ZM8 8l12 12M8 16 20 4"
        ),
        "copy" => glyph!("M9 9h12v12H9zM5 15H3V3h12v2"),
        "paste" => glyph!("M8 5H5v16h14V5h-3m-8-2h8v4H8zM9 11h6m-6 4h4"),
        "exit" => glyph!("M11 3H4v18h7M9 12h12m-5-5 5 5-5 5"),
        "export" => glyph!("M5 14v6h14v-6M12 15V3M7 8l5-5 5 5"),
        "table" => glyph!("M3 4h18v16H3zM3 9h18M3 14h18M10 9v11"),
        "heading" => glyph!("M5 4v16M19 4v16M5 12h14"),
        "select" => glyph!("M3 7V3h4m10 0h4v4M3 17v4h4m10 0h4v-4M8 12l3 3 5-6"),
        "chevron" => glyph!("m9 5 7 7-7 7"),
        "more" => glyph!("M4 12h1m6.5 0h1m6.5 0h1"),
        "menu" => glyph!("M3 6h18M3 12h18M3 18h18"),
        "text" => glyph!("M4 8V4h16v4m-8-4v16m-4 0h8"),
        _ => glyph!("M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0ZM9 9a3 3 0 1 1 5 2l-2 2v1m0 3v.1"),
    };
    svg(handle)
        .width(size)
        .height(size)
        .opacity(color.a)
        .style(move |_, _| svg::Style {
            color: Some(Color { a: 1.0, ..color }),
        })
        .into()
}

pub fn logo<'a, Message: 'a>(size: f32) -> Element<'a, Message> {
    static LOGO: LazyLock<svg::Handle> = LazyLock::new(|| {
        svg::Handle::from_memory(
            br##"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64" viewBox="0 0 64 64">
              <defs><linearGradient id="iris" x1="0%" y1="0%" x2="100%" y2="100%">
                <stop stop-color="#805AF0"/><stop offset="1" stop-color="#442BB2"/>
              </linearGradient></defs>
              <rect x="2" y="14" width="48" height="48" rx="11" fill="#45C8B6"/>
              <rect x="8" y="8" width="48" height="48" rx="11" fill="#B49EFF"/>
              <rect x="14" y="2" width="48" height="48" rx="11" fill="url(#iris)"/>
              <path d="M27 38V14L49 38V14" fill="none" stroke="white" stroke-width="6.5" stroke-linecap="round" stroke-linejoin="round"/>
            </svg>"##.as_slice()
        )
    });
    svg(LOGO.clone()).width(size).height(size).into()
}

#[path = "../../../assets/logo.rs"]
mod pixels;
pub fn app_icon() -> Option<window::Icon> {
    window::icon::from_rgba(pixels::rgba(64), 64, 64).ok()
}
