use super::*;
use crate::design::*;
use iced::{
    Center, Fill,
    widget::{button, column, row, text},
};

// Wrap long filenames instead of hiding the distinguishing suffix.
fn entry<'a>(p: Palette, name: String, msg: Msg) -> El<'a> {
    button(text(name).size(13).wrapping(text::Wrapping::WordOrGlyph))
        .padding([4, 5])
        .style(move |_, status| base(p, status, false))
        .width(Fill)
        .on_press(msg)
        .into()
}

fn age(when: u64) -> String {
    let seconds = now().saturating_sub(when);
    match seconds {
        0..60 => "just now".into(),
        60..3600 => format!("{} min ago", seconds / 60),
        3600..86400 => format!("{} h ago", seconds / 3600),
        _ => format!("{} d ago", seconds / 86400),
    }
}

impl App {
    pub(crate) fn files_panel(&self, p: Palette) -> El<'_> {
        let mut body = column![].spacing(9);
        if let Some(status) = self.disk_warning() {
            body = body
                .push(label(status, 14, p.danger))
                .push(label(
                    "Your edits are intact. Reload replaces the text after confirmation.",
                    13,
                    p.dim,
                ))
                .push(
                    row![
                        pill(p, "Save as…", Msg::Save(true), true),
                        pill(p, "Reload…", Msg::Reload(self.tab().id), false)
                    ]
                    .spacing(6),
                )
                .push(pill(
                    p,
                    "Compare disk copy",
                    Msg::Storage(Action::Compare),
                    false,
                ))
                .push(label(
                    "Opens a separate draft beside your document.",
                    12,
                    p.dim,
                ))
                .push(line(p));
        }
        if self.private {
            body = body.push(label(
                "Recent files and document history are disabled in private windows.",
                13,
                p.dim,
            ));
        } else {
            let src = &self.storage.archive;
            body = body.push(section(p, "Recent files"));
            if src.recent().is_empty() {
                body = body.push(label("Open or save a file to see it here.", 13, p.dim));
            } else {
                let expanded = self.storage.more_recent;
                let total = src.recent().len();
                let count = if expanded { total } else { total.min(3) };
                for path in &src.recent()[..count] {
                    let name = path.file_name().unwrap_or_default().to_string_lossy();
                    let dir = path
                        .parent()
                        .map(|d| d.display().to_string())
                        .unwrap_or_default();
                    body = body.push(
                        column![
                            entry(p, name.into_owned(), Msg::Paths(vec![path.clone()])),
                            label(dir, 11, p.dim)
                        ]
                        .spacing(1),
                    );
                }
                if total > 3 {
                    let caption = if expanded {
                        "Show fewer".into()
                    } else {
                        format!("Show all {total} files")
                    };
                    body = body.push(pill(p, caption, Msg::Storage(Action::MoreRecent), false));
                }
                body = body.push(pill(
                    p,
                    "Clear recent list",
                    Msg::Storage(Action::ClearRecent),
                    false,
                ));
            }
            if !self.closed.is_empty() {
                body = body.push(line(p)).push(section(p, "Recently closed"));
                for (id, s) in self.closed.iter().rev() {
                    let title = if let Some(file) = &s.file {
                        file.path.display().to_string()
                    } else if s.number <= 1 {
                        "Untitled".into()
                    } else {
                        format!("Untitled {}", s.number)
                    };
                    body = body.push(entry(p, title, Msg::ReopenAt(*id)));
                }
            }
            body = body
                .push(line(p))
                .push(section(p, "Document history"))
                .push(pill(p, "Save checkpoint", Msg::Storage(Action::Checkpoint), true))
                .push(toggle(
                    p,
                    "Keep file versions",
                    src.automatic,
                    Msg::Storage(Action::Automatic),
                ))
                .push(label(
                    "Also keep copies on open and save. Copies use the same local recovery settings and are limited to 256 KiB each.",
                    12,
                    p.dim,
                ));
            if src.copies().is_empty() {
                body = body.push(label("No checkpoints yet.", 13, p.dim));
            } else {
                body = body.push(label("Select a copy to open it in a new draft.", 12, p.dim));
                if self.storage.confirm_clear {
                    body = body
                        .push(label("Remove all stored versions?", 13, p.ink))
                        .push(
                            row![
                                pill(p, "Cancel", Msg::Storage(Action::Cancel), false),
                                pill(p, "Clear all", Msg::Storage(Action::ConfirmClear), true)
                            ]
                            .spacing(5)
                            .align_y(Center),
                        );
                } else {
                    body = body.push(pill(
                        p,
                        "Clear history…",
                        Msg::Storage(Action::ClearHistory),
                        false,
                    ));
                }
                for copy in src.copies() {
                    let (name, dir) = match &copy.document {
                        Document::File(path) => (
                            path.file_name()
                                .unwrap_or_default()
                                .to_string_lossy()
                                .to_string(),
                            path.parent().map(|p| p.display().to_string()),
                        ),
                        Document::Draft(1) => ("Untitled".into(), None),
                        Document::Draft(n) => (format!("Untitled {n}"), None),
                    };
                    let kind = match copy.reason {
                        Reason::Open => "Opened",
                        Reason::Save => "Saved",
                        Reason::Manual => "Manual",
                    };
                    let mut card = column![
                        entry(p, name, Msg::Storage(Action::Restore(copy.id))),
                        label(
                            format!("{kind} · {} · {} B", age(copy.at), copy.text.len()),
                            12,
                            p.dim
                        )
                    ]
                    .spacing(2);
                    if let Some(dir) = dir {
                        card = card.push(label(dir, 11, p.dim))
                    }
                    body = body.push(card);
                }
            }
        }
        sidebar(self, p, "history", "Files and history", body.into())
    }
}
