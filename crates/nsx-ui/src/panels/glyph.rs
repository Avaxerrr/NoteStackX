use super::*;

/// Reuse the same visual vocabulary as the toolbar.
pub(super) fn name(action: &Msg) -> Option<&'static str> {
    use Msg::*;
    Some(match action {
        New(false) => "new",
        New(true) => "markdown",
        Open => "open",
        Save(_) | SaveNsxd => "save",
        Export | ExportWord => "export",
        Reload(_) => "sync",
        Close(_) => "close",
        Reopen | Panel(crate::Panel::Files) => "history",
        Quit => "exit",
        Undo(false) => "undo",
        Undo(true) => "redo",
        Cut => "cut",
        Copy | Duplicate | DuplicateLine => "copy",
        Paste => "paste",
        Rich(rich::Action::RemoveSelected | rich::Action::DeselectPicture) => "close",
        Rich(rich::Action::View | rich::Action::Hide) => "image",
        Edit(ed::Action::SelectAll) => "select",
        Panel(crate::Panel::Find) => "find",
        Panel(crate::Panel::Go) => "right",
        Panel(crate::Panel::Settings) => "settings",
        Spell | AutoSpell => "spell",
        SwitchPane => "right",
        SyncScroll => "sync",
        Mode(crate::Mode::Source) => "source",
        Mode(crate::Mode::Split) => "split",
        Mode(crate::Mode::Preview) => "preview",
        Outline => "outline",
        Compare => "compare",
        Wrap => "wrap",
        Mono => "text",
        Zoom(1) => "plus",
        Zoom(-1) => "min",
        Zoom(_) => "restore",
        Focus => "focus",
        Pin | Win(crate::Win::Top) => "pin",
        Commands => "command",
        Shortcuts => "keyboard",
        PrettyJson => "code",
        Shift(false) => "left",
        Shift(true) => "right",
        Select(_) => "file",
        Format(kind) => {
            use crate::Format::*;
            match kind {
                Bold => "bold",
                Italic => "italic",
                Strike => "strike",
                Link => "link",
                Heading(_) => "heading",
                Table => "table",
                Divider => "min",
                Bullet | Numbered => "list",
                Task | ToggleTask => "task",
                Quote => "quote",
                Code | Fence | Comment => "code",
                Upper | Lower => "text",
                Sort | Unique | Trim => "outline",
                Underline => return None,
            }
        }
        _ => return None,
    })
}
