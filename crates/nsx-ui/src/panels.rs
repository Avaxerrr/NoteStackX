mod glyph;
mod settings;
use super::*;
use crate::design::*;
use iced::{
    Center, Fill,
    widget::{button, column, container, mouse_area, opaque, row, scrollable, text},
};

impl App {
    pub fn search_panel(&self, p: Palette) -> El<'_> {
        let close = tool(p, "close", "Close   Esc", Msg::Dismiss, false);
        let body: El = if self.panel == Some(Panel::Go) {
            row![
                label("Go to line", 13, p.dim),
                field(p, "Line number", &self.goto)
                    .id("goto")
                    .size(14)
                    .on_input(Msg::Goto)
                    .on_submit(Msg::Go)
                    .width(160),
                primary(p, "Go", Msg::Go),
                gap(),
                close
            ]
            .align_y(Center)
            .spacing(6)
            .into()
        } else {
            column![
                row![
                    field(
                        p,
                        if self.all_tabs {
                            "Find across tabs"
                        } else {
                            "Find in this tab"
                        },
                        &self.search.query
                    )
                    .id("search")
                    .size(14)
                    .on_input(Msg::Find)
                    .on_submit(Msg::Locate(false)),
                    pill(p, "Aa", Msg::MatchCase, self.search.case_sensitive),
                    pill(p, "Whole word", Msg::Whole, self.search.whole_word),
                    pill(p, "Regex", Msg::Regex, self.search.regex),
                    pill(p, "All tabs", Msg::AllTabs, self.all_tabs),
                    tool(
                        p,
                        "up",
                        format!("Previous   {}", self.binding_label("@back")),
                        Msg::Locate(true),
                        false
                    ),
                    tool(
                        p,
                        "down",
                        format!("Next   {}", self.binding_label("@forward")),
                        Msg::Locate(false),
                        false
                    ),
                    close
                ]
                .align_y(Center)
                .spacing(5),
                row![
                    field(p, "Replace with", &self.replacement)
                        .on_input(Msg::Replacement)
                        .on_submit(Msg::Replace(false))
                        .size(14)
                        .width(300),
                    pill(p, "Replace", Msg::Replace(false), false),
                    pill(p, "Replace all in tab", Msg::Replace(true), false),
                    text(self.find_status.lines().last().unwrap_or(""))
                        .color(p.dim)
                        .size(12)
                ]
                .align_y(Center)
                .spacing(6)
            ]
            .spacing(6)
            .into()
        };
        container(body)
            .width(Fill)
            .padding([8, 14])
            .style(move |_| surface(p.bg, 0.))
            .into()
    }
    pub fn menu_view(&self, m: Menu, p: Palette) -> El<'_> {
        const ROW: f32 = 30.;
        const GAP: f32 = 2.;
        const PAD: f32 = 6.;
        let mut rows = 0;
        let mut items = column![].spacing(GAP);
        let mut add = |title: &str, key: &str, action: Msg| {
            rows += 1;
            let key = self.binding_label(key);
            let selected = match &action {
                Msg::Language("auto") => !self.tab().manual_language,
                Msg::Language(lang) => self.tab().manual_language && *lang == self.tab().language,
                Msg::Select(id) => *id == self.tab().id,
                Msg::Mode(mode) => {
                    self.visual.is_none()
                        && *mode == self.tab().mode
                        && self.workspace.companion.is_none()
                }
                Msg::SyncScroll => self.prefs.sync_scroll,
                Msg::AutoSpell => self.prefs.auto_spell,
                Msg::Wrap => self.prefs.wrap,
                Msg::Mono => self.prefs.mono,
                Msg::Win(Win::Top) => self.top,
                _ => false,
            };
            let color = if selected { p.accent } else { p.dim };
            let mut option = row![].align_y(Center).spacing(8);
            if let Some(name) = glyph::name(&action) {
                option = option.push(icon(name, color, 16.));
            }
            option = option.push(
                container(
                    text(title.to_owned())
                        .size(13)
                        .color(if selected { p.accent } else { p.ink })
                        .wrapping(text::Wrapping::None),
                )
                .width(Fill)
                .clip(true),
            );
            if selected {
                option = option.push(icon("check", p.accent, 15.));
            }
            if !key.is_empty() {
                option = option.push(keycap(p, key));
            }
            items = std::mem::replace(&mut items, column![]).push(
                button(option)
                    .height(ROW)
                    .width(Fill)
                    .clip(true)
                    .padding([5, 9])
                    .on_press(action)
                    .style(move |_, s| base(p, s, false)),
            );
        };
        match m {
            Menu::File => {
                add("New tab", "@new", Msg::New(false));
                add("New rich note", "@rich-new", Msg::Rich(rich::Action::New));
                add("New Markdown", "@markdown", Msg::New(true));
                add("Open…", "@open", Msg::Open);
                add("Files and history", "@recent", Msg::Panel(Panel::Files));
                add("Save", "@save", Msg::Save(false));
                add("Save as…", "@save-as", Msg::Save(true));
                add("Save as NoteStackX (.nsx)…", "@native", Msg::SaveNsxd);
                add("Export HTML…", "@export", Msg::Export);
                add("Export Word copy…", "@word-export", Msg::ExportWord);
                add(
                    "Print preview…",
                    "@print",
                    Msg::Desktop(desktop::Action::Preview),
                );
                add("Reload from disk", "", Msg::Reload(self.tab().id));
                add("Close tab", "@close", Msg::Close(0));
                add("Reopen closed tab", "@reopen", Msg::Reopen);
                add("Exit", "@quit", Msg::Quit);
            }
            Menu::Edit => {
                add("Undo", "@undo", Msg::Undo(false));
                add("Redo", "@redo", Msg::Undo(true));
                add("Cut", "Ctrl+X", Msg::Cut);
                add("Copy", "Ctrl+C", Msg::Copy);
                add("Paste", "Ctrl+V", Msg::Paste);
                if self.tab().rich.is_some() || self.tab().language == "md" {
                    add(
                        "Paste picture",
                        "@paste-picture",
                        Msg::Picture(insert_picture::Action::Clipboard),
                    );
                }
                add(
                    "Duplicate line or selection",
                    "@duplicate-line",
                    Msg::DuplicateLine,
                );
                add("Select all", "Ctrl+A", Msg::Edit(ed::Action::SelectAll));
                add("Find and replace", "@find", Msg::Panel(Panel::Find));
                add("Go to line", "@go", Msg::Panel(Panel::Go));
            }
            Menu::Format if self.tab().rich.is_some() => {
                add("Bold", "@bold", Msg::Format(Format::Bold));
                add("Italic", "@italic", Msg::Format(Format::Italic));
                add(
                    "Clear styling",
                    "",
                    Msg::Rich(rich::Action::Style(rich::Ink::Clear)),
                );
                add("Embed picture…", "", Msg::Rich(rich::Action::Embed));
                add("Show pictures", "", Msg::Rich(rich::Action::View));
                add("Plain text copy", "", Msg::Rich(rich::Action::Plain));
            }
            Menu::Format => {
                add(
                    "Edit rich text copy",
                    "@rich-copy",
                    Msg::Rich(rich::Action::Copy),
                );
                if self.tab().language == "md" {
                    add(
                        "Insert picture…",
                        "@picture",
                        Msg::Picture(insert_picture::Action::Pick),
                    );
                    if !self.tab().media.gallery
                        && ((self.tab().mode == Mode::Source && self.visual.is_none())
                            || self.tab().pictures.is_empty())
                    {
                        add("Show pictures", "", Msg::Rich(rich::Action::View));
                    } else {
                        add("Hide pictures", "", Msg::Rich(rich::Action::Hide));
                    }
                }
                for (name, key, f) in [
                    ("Bold", "@bold", Format::Bold),
                    ("Italic", "@italic", Format::Italic),
                    ("Strikethrough", "", Format::Strike),
                    ("Insert link", "@link", Format::Link),
                    ("Heading 1", "", Format::Heading(1)),
                    ("Heading 2", "", Format::Heading(2)),
                    ("Heading 3", "", Format::Heading(3)),
                    ("Heading 4", "", Format::Heading(4)),
                    ("Heading 5", "", Format::Heading(5)),
                    ("Heading 6", "", Format::Heading(6)),
                    ("Insert table", "", Format::Table),
                    ("Horizontal rule", "", Format::Divider),
                    ("Bullet list", "", Format::Bullet),
                    ("Numbered list", "", Format::Numbered),
                    ("Task list", "", Format::Task),
                    ("Toggle task", "@task", Format::ToggleTask),
                    ("Block quote", "", Format::Quote),
                    ("Inline code", "", Format::Code),
                    ("Code block", "", Format::Fence),
                ] {
                    add(name, key, Msg::Format(f));
                }
            }
            Menu::View => {
                add("Source", "@source", Msg::Mode(Mode::Source));
                add("Markdown split", "@split", Msg::Mode(Mode::Split));
                add("Reading Mode", "@preview", Msg::Mode(Mode::Preview));
                add("Document outline", "@outline", Msg::Outline);
                add(
                    if self.workspace.companion.is_some() {
                        "Close comparison"
                    } else {
                        "Compare tabs"
                    },
                    "@compare",
                    Msg::Compare,
                );
                if self.workspace.companion.is_some() {
                    add("Focus other pane", "@switch-pane", Msg::SwitchPane);
                } else if self.tab().mode == Mode::Split {
                    add("Sync Markdown scrolling", "@sync", Msg::SyncScroll);
                }
                add("Word wrap", "@wrap", Msg::Wrap);
                add("Monospace notes", "", Msg::Mono);
                add("Zoom in", "@in", Msg::Zoom(1));
                add("Zoom out", "@out", Msg::Zoom(-1));
                add("Reset zoom", "@reset", Msg::Zoom(0));
                add("Focus mode", "@focus", Msg::Focus);
                add("Always on top", "@top", Msg::Win(Win::Top));
                add("Settings", "@settings", Msg::Panel(Panel::Settings));
                add(
                    "About & updates",
                    "@updates",
                    Msg::Updates(updates::Action::Show),
                );
            }
            Menu::Tools => {
                add("Command palette", "@commands", Msg::Commands);
                add("Keyboard shortcuts", "@shortcuts", Msg::Shortcuts);
                use crate::editor_tools::Action as Tool;
                add(
                    "Toggle code fold",
                    "@fold",
                    Msg::EditorTool(Tool::Fold(None)),
                );
                add("Expand all folds", "@expand", Msg::EditorTool(Tool::Expand));
                add("Add cursor above", "@above", Msg::EditorTool(Tool::Above));
                add("Add cursor below", "@below", Msg::EditorTool(Tool::Below));
                add(
                    "Remove extra cursors",
                    "@single",
                    Msg::EditorTool(Tool::Single),
                );
                add("Format JSON", "@json", Msg::PrettyJson);
                add("Check spelling", "@spell", Msg::Spell);
                add("Check while typing", "@live-spell", Msg::AutoSpell);
                for (name, f) in [
                    ("UPPERCASE", Format::Upper),
                    ("lowercase", Format::Lower),
                    ("Sort lines", Format::Sort),
                    ("Remove duplicate lines", Format::Unique),
                    ("Trim line endings", Format::Trim),
                    ("Toggle // comment", Format::Comment),
                ] {
                    let key = match f {
                        Format::Sort => "@sort",
                        Format::Trim => "@trim",
                        _ => "",
                    };
                    add(name, key, Msg::Format(f));
                }
            }
            Menu::Tabs => {
                add(
                    if self.tab().pinned {
                        "Unpin tab"
                    } else {
                        "Pin tab"
                    },
                    "@pin",
                    Msg::Pin,
                );
                add("Duplicate tab", "@duplicate", Msg::Duplicate);
                add("Move left", "", Msg::Shift(false));
                add("Move right", "", Msg::Shift(true));
                for t in &self.tabs {
                    add(&t.title(), "", Msg::Select(t.id));
                }
            }
            Menu::Context if self.selected_picture().is_some() => {
                add(
                    "Remove picture",
                    "Delete",
                    Msg::Rich(rich::Action::RemoveSelected),
                );
                if self.visual.is_some() {
                    add("Show Markdown source", "@source", Msg::Mode(Mode::Source));
                } else if self.tab().media.gallery {
                    add("Hide gallery", "", Msg::Rich(rich::Action::Hide));
                } else {
                    add("Show gallery", "", Msg::Rich(rich::Action::View));
                }
                add(
                    "Deselect picture",
                    "",
                    Msg::Rich(rich::Action::DeselectPicture),
                );
            }
            Menu::Context => {
                add("Undo", "@undo", Msg::Undo(false));
                add("Redo", "@redo", Msg::Undo(true));
                add("Cut", "Ctrl+X", Msg::Cut);
                add("Copy", "Ctrl+C", Msg::Copy);
                add("Paste", "Ctrl+V", Msg::Paste);
                if self.tab().rich.is_some() || self.tab().language == "md" {
                    add(
                        "Paste picture",
                        "@paste-picture",
                        Msg::Picture(insert_picture::Action::Clipboard),
                    );
                }
                add("Select all", "Ctrl+A", Msg::Edit(ed::Action::SelectAll));
                add("Check spelling", "@spell", Msg::Spell);
                if let Some((i, issue)) = self.spelling_at_click() {
                    for choice in issue.suggestions.iter().take(3) {
                        add(
                            &format!("→   {choice}"),
                            "",
                            Msg::Suggestion(i, choice.clone()),
                        );
                    }
                    add(&format!("Ignore “{}”", issue.word), "", Msg::Skip(i));
                }
            }
            Menu::Encoding => return self.encoding_menu(p),
            Menu::Language => {
                add("Auto detect", "", Msg::Language("auto"));
                for &(k, s) in LANGS {
                    add(s, k, Msg::Language(k));
                }
            }
        }
        let left = match m {
            Menu::File => 10,
            Menu::Edit => 50,
            Menu::Format => 91,
            Menu::View => 152,
            Menu::Tools => 199,
            Menu::Tabs => tabs::TAB_LEFT,
            Menu::Language | Menu::Encoding | Menu::Context => 0,
        };
        let (top, bottom) = match m {
            Menu::Tabs => (43., 10.),
            Menu::Language => (12., 34.),
            Menu::Context => (4., 5.),
            _ => (81., 10.),
        };
        // Avoid showing half of the next command at the bottom of a long menu.
        let room = self.height - top - bottom - 2. * PAD + GAP;
        let visible = (room / (ROW + GAP)).floor().clamp(1., rows as f32);
        let popup_height = 2. * PAD + visible * (ROW + GAP) - GAP;
        let popup = opaque(
            container(
                scrollable(items.padding(iced::Padding::default().right(7)))
                    .style(move |theme, status| scroll(p, theme, status))
                    .direction(scrollable::Direction::Vertical(
                        scrollable::Scrollbar::new().width(7).scroller_width(5),
                    )),
            )
            .padding(PAD)
            .width(menus::POPUP_WIDTH)
            .max_height(popup_height)
            .style(move |_| card(p)),
        );
        let popup: El = if m.is_heading() {
            mouse_area(popup)
                .on_enter(Msg::MenuInside(true))
                .on_exit(Msg::MenuInside(false))
                .into()
        } else {
            popup
        };
        if m == Menu::Context {
            iced::widget::pin(popup)
                .position(self.menus.position(self.width, self.height, popup_height))
                .into()
        } else if m == Menu::Language {
            container(popup)
                .align_right(Fill)
                .align_bottom(Fill)
                .padding(iced::Padding::default().right(62).bottom(bottom).top(top))
                .into()
        } else {
            container(popup)
                .padding(
                    iced::Padding::default()
                        .left(left as f32)
                        .top(top)
                        .bottom(bottom),
                )
                .into()
        }
    }
    pub fn prompt_view<'a>(&self, prompt: &'a Prompt, p: Palette) -> El<'a> {
        let (title, info, confirm) = match prompt {
            Prompt::Link(form) => return form.view(p),
            Prompt::Problem(message) => ("NoteStackX", message.clone(), "OK"),
            Prompt::Close(_) => (
                "Save changes?",
                format!("Save your changes to “{}” before closing the tab?", self.tab().title()),
                "Save",
            ),
            Prompt::Convert(_) => (
                "Create a Markdown copy?",
                "Formatting will be applied in a new tab. Your original file will stay open and unchanged.".into(),
                "Create copy",
            ),
            Prompt::Reload(_) => (
                "Reload from disk?",
                "Any unsaved changes in this tab will be discarded.".into(),
                "Reload",
            ),
            Prompt::Clear => (
                "Clear local recovery?",
                "This removes recovery copies and local history. Open tabs stay available, but this window will be private until you restart NoteStackX.".into(),
                "Clear recovery",
            ),
            Prompt::LeavePrivate => (
                "Close private window?",
                "Unsaved changes in every tab will be discarded. Cancel and save the notes you want to keep.".into(),
                "Discard and exit",
            ),
        };
        let destructive = matches!(
            prompt,
            Prompt::LeavePrivate | Prompt::Clear | Prompt::Reload(_)
        );
        let (symbol, color) = match prompt {
            Prompt::Convert(_) => ("markdown", p.accent),
            Prompt::Close(_) => ("save", p.accent),
            Prompt::Clear => ("private", p.danger),
            _ => ("alert", p.danger),
        };
        let heading = row![
            container(icon(symbol, color, 18.))
                .center(34)
                .style(move |_| surface(color.scale_alpha(0.12), 9.)),
            text(title).font(strong()).size(19).color(p.ink)
        ]
        .align_y(Center)
        .spacing(11);
        let mut actions = row![].spacing(8).align_y(Center);
        if let Prompt::Close(id) = prompt {
            actions = actions.push(
                button(text("Discard").size(13).color(p.danger))
                    .padding([8, 10])
                    .style(move |_, s| base(p, s, false))
                    .on_press(Msg::Discard(*id)),
            );
        }
        actions = actions.push(gap());
        if !matches!(prompt, Prompt::Problem(_)) {
            actions = actions.push(pill(p, "Cancel", Msg::Dismiss, false));
        }
        let message = if matches!(prompt, Prompt::Close(_)) {
            Msg::Save(false)
        } else {
            Msg::Confirm
        };
        actions = actions.push(action(p, confirm, message, destructive));
        let details = scrollable(
            container(
                text(info)
                    .size(14)
                    .color(p.dim)
                    .wrapping(text::Wrapping::WordOrGlyph),
            )
            .width(Fill)
            .padding(iced::Padding::default().right(12)),
        )
        .style(move |theme, status| scroll(p, theme, status));
        container(
            column![
                heading,
                container(details).max_height((self.height - 190.).clamp(70., 240.)),
                actions
            ]
            .spacing(17),
        )
        .padding(24)
        .width(455)
        .style(move |_| card(p))
        .into()
    }
}
