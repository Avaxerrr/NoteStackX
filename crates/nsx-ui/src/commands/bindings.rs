//! Stable command IDs are the only part persisted in preferences.
use crate::{App, Format, Mode, Msg, Panel, Win};
use iced::keyboard::{Key, Modifiers, key::Named};

pub(super) struct Command {
    pub id: &'static str,
    pub title: &'static str,
    pub key: &'static str,
    pub action: Msg,
}

macro_rules! entries {
    ($($id:literal, $title:literal, $key:literal, $action:expr;)+) => {
        pub(super) const COMMANDS:&[Command]=&[$(Command{id:$id,title:$title,key:$key,action:$action},)+];
    };
}
entries! {
    "new","New note","Ctrl+T",Msg::New(false);
    "markdown","New Markdown note","Ctrl+Shift+N",Msg::New(true);
    "rich-new","New rich note","",Msg::Rich(crate::rich::Action::New);
    "rich-copy","Edit rich text copy","",Msg::Rich(crate::rich::Action::Copy);
    "open","Open files","Ctrl+O",Msg::Open;
    "save","Save","Ctrl+S",Msg::Save(false);
    "save-as","Save as","Ctrl+Shift+S",Msg::Save(true);
    "recent","Recent files and history","Ctrl+Shift+H",Msg::Recent;
    "checkpoint","Save checkpoint","",Msg::Storage(crate::storage::Action::Checkpoint);
    "reopen","Reopen closed tab","Ctrl+Shift+T",Msg::Reopen;
    "close","Close tab","Ctrl+W",Msg::Close(0);
    "next","Next tab","Ctrl+Tab",Msg::NextTab(false);
    "previous","Previous tab","Ctrl+Shift+Tab",Msg::NextTab(true);
    "pin","Pin or unpin tab","",Msg::Pin;
    "duplicate","Duplicate tab","",Msg::Duplicate;
    "switch-pane","Focus other pane or editor","F6",Msg::SwitchPane;
    "live-spell","Toggle live spelling","",Msg::AutoSpell;
    "compare","Toggle side by side","Ctrl+\\",Msg::Compare;
    "outline","Document outline","Ctrl+Shift+O",Msg::Outline;
    "find","Find and replace","Ctrl+F",Msg::Panel(Panel::Find);
    "forward","Find next","F3",Msg::Locate(false);
    "back","Find previous","Shift+F3",Msg::Locate(true);
    "go","Go to line","Ctrl+G",Msg::Panel(Panel::Go);
    "undo","Undo","Ctrl+Z",Msg::Undo(false);
    "redo","Redo","Ctrl+Y",Msg::Undo(true);
    "duplicate-line","Duplicate line or selection","Ctrl+D",Msg::DuplicateLine;
    "spell","Check spelling","F7",Msg::Spell;
    "source","Toggle Markdown source","",Msg::Mode(Mode::Source);
    "split","Split Markdown preview","Ctrl+Shift+M",Msg::Mode(Mode::Split);
    "sync","Toggle linked preview scrolling","",Msg::SyncScroll;
    "visual","Return to formatted Markdown","Ctrl+Alt+M",Msg::Visual;
    "picture","Insert picture","",Msg::Picture(crate::insert_picture::Action::Pick);
    "paste-picture","Paste picture","",Msg::Picture(crate::insert_picture::Action::Clipboard);
    "preview","Toggle Markdown Reading Mode","",Msg::Mode(Mode::Preview);
    "bold","Bold","Ctrl+B",Msg::Format(Format::Bold);
    "italic","Italic","Ctrl+I",Msg::Format(Format::Italic);
    "link","Insert link","Ctrl+K",Msg::Format(Format::Link);
    "task","Toggle task","Ctrl+Enter",Msg::Format(Format::ToggleTask);
    "fold","Toggle code fold","Ctrl+[",Msg::EditorTool(crate::editor_tools::Action::Fold(None));
    "expand","Expand all code folds","Ctrl+]",Msg::EditorTool(crate::editor_tools::Action::Expand);
    "above","Add cursor above","Ctrl+Shift+K",Msg::EditorTool(crate::editor_tools::Action::Above);
    "below","Add cursor below","Ctrl+Shift+J",Msg::EditorTool(crate::editor_tools::Action::Below);
    "single","Remove extra cursors","",Msg::EditorTool(crate::editor_tools::Action::Single);
    "json","Format JSON","",Msg::PrettyJson;
    "sort","Sort lines","",Msg::Format(Format::Sort);
    "trim","Trim trailing spaces","",Msg::Format(Format::Trim);
    "print-text","Print as plain text or Markdown source","",Msg::Desktop(crate::desktop::Action::TextPreview);
    "print","Print preview","Ctrl+P",Msg::Desktop(crate::desktop::Action::Preview);
    "dictionary","Personal dictionary","",Msg::Desktop(crate::desktop::Action::Dictionary);
    "export","Export HTML","",Msg::Export;
    "word-export","Export Word copy (.docx)","",Msg::ExportWord;
    "native","Save as NoteStackX (.nsx)","",Msg::SaveNsxd;
    "theme","Switch light and dark themes","",Msg::Dark;
    "wrap","Toggle word wrap","",Msg::Wrap;
    "numbers","Toggle line numbers","",Msg::LineNumbers;
    "whitespace","Toggle visible whitespace","",Msg::ShowWhitespace;
    "guides","Toggle indentation guides","",Msg::IndentGuides;
    "pairs","Toggle matching pairs","",Msg::AutoPairs;
    "focus","Toggle focus mode","F11",Msg::Focus;
    "top","Toggle always on top","",Msg::Win(Win::Top);
    "in","Zoom in","Ctrl++",Msg::Zoom(1);
    "out","Zoom out","Ctrl+-",Msg::Zoom(-1);
    "reset","Reset zoom","Ctrl+0",Msg::Zoom(0);
    "encoding","Encoding and line endings","",Msg::Menu(crate::Menu::Encoding);
    "updates","About & updates","",Msg::Updates(crate::updates::Action::Show);
    "settings","Toggle settings","Ctrl+,",Msg::Panel(Panel::Settings);
    "shortcuts","Customize keyboard shortcuts","",Msg::Shortcuts;
    "commands","Command palette","Ctrl+Shift+P",Msg::Commands;
    "quit","Close window","Ctrl+Q",Msg::Quit;
}

pub(super) fn chord(key: Key<&str>, m: Modifiers) -> Option<String> {
    // Preserve the documented return shortcut while leaving other Alt
    // combinations available for keyboard layouts and system shortcuts.
    if m == (Modifiers::CTRL | Modifiers::ALT)
        && matches!(key,Key::Character(c) if c.eq_ignore_ascii_case("m"))
    {
        return Some("Ctrl+Alt+M".into());
    }
    if m.alt() || m.logo() {
        return None;
    }
    let name = match key {
        Key::Named(n)
            if matches!(
                n,
                Named::F1
                    | Named::F2
                    | Named::F3
                    | Named::F4
                    | Named::F5
                    | Named::F6
                    | Named::F7
                    | Named::F8
                    | Named::F9
                    | Named::F10
                    | Named::F11
                    | Named::F12
            ) =>
        {
            format!("{n:?}")
        }
        Key::Named(Named::Tab) if m.command() => "Tab".to_owned(),
        Key::Named(Named::Enter) if m.command() => "Enter".to_owned(),
        Key::Character(s) if m.command() && s.len() == 1 && s.is_ascii() => match s {
            "=" | "+" => "+".into(),
            _ => s.to_ascii_uppercase(),
        },
        _ => return None,
    };
    let shift = m.shift() && name != "+";
    Some(format!(
        "{}{}{}",
        if m.command() { "Ctrl+" } else { "" },
        if shift { "Shift+" } else { "" },
        name
    ))
}
impl App {
    pub(super) fn binding<'a>(&'a self, c: &Command) -> &'a str {
        self.prefs
            .shortcuts
            .get(c.id)
            .map(String::as_str)
            .unwrap_or(c.key)
    }
    pub(crate) fn binding_label(&self, default: &str) -> String {
        if let Some(id) = default.strip_prefix('@') {
            return COMMANDS
                .iter()
                .find(|c| c.id == id)
                .map_or("", |c| self.binding(c))
                .to_owned();
        }
        let default = if default == "Ctrl+−" {
            "Ctrl+-"
        } else {
            default
        };
        COMMANDS
            .iter()
            .find(|c| !default.is_empty() && c.key == default)
            .map_or(default, |c| self.binding(c))
            .to_owned()
    }
    pub(crate) fn shortcut(&self, key: Key<&str>, m: Modifiers) -> Option<Msg> {
        if key == Key::Named(Named::Escape) {
            return Some(Msg::Dismiss);
        }
        let chord = chord(key, m)?;
        match chord.as_str() {
            "Ctrl+N" => return Some(Msg::New(false)),
            "Ctrl+H" => return Some(Msg::Panel(Panel::Find)),
            "Ctrl+Shift+Z" => return Some(Msg::Undo(true)),
            _ => {}
        }
        COMMANDS
            .iter()
            .find(|c| self.binding(c) == chord)
            .map(|c| c.action.clone())
            // Previously assigned number keys keep their user's command.
            .or_else(|| {
                let digit = chord.strip_prefix("Ctrl+")?.parse::<usize>().ok()?;
                let tab = match digit {
                    1..=8 => self.tabs.get(digit - 1),
                    9 => self.tabs.last(),
                    _ => None,
                }?;
                Some(Msg::Select(tab.id))
            })
    }
    pub(super) fn assign(&mut self, id: &str, key: String) -> Result<(), String> {
        if matches!(
            key.as_str(),
            "Ctrl+C"
                | "Ctrl+X"
                | "Ctrl+V"
                | "Ctrl+A"
                | "Ctrl+N"
                | "Ctrl+H"
                | "Ctrl+Shift+Z"
                | "Ctrl+Backspace"
                | "Ctrl+Shift+V"
        ) {
            return Err("That shortcut is reserved for editing.".into());
        }
        let Some(command) = COMMANDS.iter().find(|c| c.id == id) else {
            return Err("Unknown command".into());
        };
        if !key.is_empty()
            && let Some(other) = COMMANDS
                .iter()
                .find(|c| c.id != id && self.binding(c) == key)
        {
            return Err(format!("Already assigned to {}.", other.title));
        }
        if command.key == key {
            self.prefs.shortcuts.remove(id);
        } else {
            self.prefs.shortcuts.insert(id.into(), key);
        }
        self.pending = true;
        Ok(())
    }
}
