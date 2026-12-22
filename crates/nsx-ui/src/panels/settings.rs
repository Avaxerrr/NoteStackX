//! User preferences and correction list. Controls dispatch the same messages
//! as toolbar actions and menu commands.
use super::*;
use desktop::Group;
use iced::widget::column;

fn link<'a>(p: Palette, glyph: &str, title: &'static str, msg: Msg) -> El<'a> {
    button(
        row![
            icon(glyph, p.accent, 16.),
            label(title, 14, p.ink),
            gap(),
            icon("chevron", p.dim, 14.)
        ]
        .spacing(8)
        .align_y(Center),
    )
    .padding([7, 6])
    .width(Fill)
    .on_press(msg)
    .style(move |_, s| base(p, s, false))
    .into()
}

fn theme_button<'a>(p: Palette, value: Option<bool>, current: Option<bool>) -> El<'a> {
    let selected = value == current;
    let (name, glyph, msg) = match value {
        Some(true) => ("Dark", "moon", Msg::SetDark(true)),
        Some(false) => ("Light", "sun", Msg::SetDark(false)),
        None => ("System", "display", Msg::Desktop(desktop::Action::Follow)),
    };
    let color = if selected { p.accent } else { p.ink };
    button(
        container(
            row![
                icon(glyph, color, 14.),
                text(name).color(color).size(13).font(strong())
            ]
            .spacing(5)
            .align_y(Center),
        )
        .center_x(Fill),
    )
    .width(Fill)
    .padding([9, 1])
    .on_press_maybe((!selected).then_some(msg))
    .style(move |_, s| button::Style {
        border: iced::Border::default()
            .rounded(7)
            .width(1)
            .color(if selected { p.accent } else { p.line }),
        ..base(p, s, selected)
    })
    .into()
}

fn stepper<'a>(
    p: Palette,
    title: &'static str,
    value: String,
    minus: Option<Msg>,
    plus: Option<Msg>,
) -> El<'a> {
    let change = move |glyph: &'static str, msg: Option<Msg>| {
        let ink = if msg.is_some() {
            p.ink
        } else {
            p.dim.scale_alpha(0.5)
        };
        button(container(icon(glyph, ink, 14.)).center(28))
            .padding(0)
            .on_press_maybe(msg)
            .style(move |_, s| base(p, s, false))
    };
    let color = if minus.is_none() && plus.is_none() {
        p.dim
    } else {
        p.ink
    };
    row![
        label(title, 14, color),
        gap(),
        container(
            row![
                change("min", minus),
                container(label(value, 13, color)).center_x(53),
                change("plus", plus)
            ]
            .align_y(Center)
        )
        .padding(2)
        .style(move |_| card(p))
    ]
    .align_y(Center)
    .padding([0, 6])
    .into()
}

impl App {
    pub fn side_panel(&self, p: Palette) -> El<'_> {
        match self.panel {
            Some(Panel::Files) => self.files_panel(p),
            Some(Panel::Settings) if self.desktop.dictionary => self.dictionary_view(p),
            Some(Panel::Settings) => self.settings(p),
            _ => self.corrections(p),
        }
    }

    fn group<'a>(&self, p: Palette, id: Group, body: El<'a>) -> El<'a> {
        let (name, glyph) = match id {
            Group::Appearance => ("Appearance", "palette"),
            Group::Editor => ("Editor", "pencil"),
            Group::Code => ("Code editing", "code"),
            Group::Spelling => ("Spelling", "spell"),
            Group::Windows => ("Windows", "display"),
            Group::Saving => ("Saving", "save"),
            Group::Recovery => ("Local recovery", "history"),
        };
        let collapsed = self.desktop.collapsed.contains(&id);
        let heading = button(
            row![
                icon(glyph, p.accent, 18.),
                text(name).size(15).font(strong()).color(p.ink),
                gap(),
                icon(if collapsed { "chevron" } else { "down" }, p.dim, 15.)
            ]
            .spacing(9)
            .align_y(Center),
        )
        .width(Fill)
        .padding([11, 10])
        .on_press(Msg::Desktop(desktop::Action::ToggleGroup(id)))
        .style(move |_, s| base(p, s, false));
        let mut contents = column![heading];
        if !collapsed {
            contents = contents
                .push(line(p))
                .push(container(body).padding([11, 6]));
        }
        container(contents)
            .padding(2)
            .width(Fill)
            .style(move |_| {
                let mut style = card(p);
                style.border.color = p.line;
                style
            })
            .into()
    }

    fn settings(&self, p: Palette) -> El<'_> {
        let prefs = &self.prefs;
        let size = prefs.font_size;
        let width = prefs.tab_width;
        let mode = (!prefs.follow_system).then_some(prefs.dark);
        let appearance = column![
            row![
                theme_button(p, None, mode),
                theme_button(p, Some(false), mode),
                theme_button(p, Some(true), mode),
            ]
            .spacing(5),
            self.color_settings(p),
            line(p),
            stepper(
                p,
                "Text size",
                format!("{size} px"),
                (size > 10).then_some(Msg::Zoom(-1)),
                (size < 40).then_some(Msg::Zoom(1))
            ),
            toggle(p, "Monospace notes", prefs.mono, Msg::Mono),
            toggle(p, "Always on top", self.top, Msg::Win(Win::Top))
        ]
        .spacing(9);
        let writing = column![
            toggle(p, "Word wrap", prefs.wrap, Msg::Wrap),
            toggle(
                p,
                "Show whitespace",
                prefs.show_whitespace,
                Msg::ShowWhitespace
            ),
            toggle(
                p,
                "Indent with spaces",
                prefs.insert_spaces,
                Msg::InsertSpaces
            ),
            stepper(
                p,
                "Spaces per indent",
                width.to_string(),
                (prefs.insert_spaces && width > 1).then(|| Msg::TabWidth(width - 1)),
                (prefs.insert_spaces && width < 8).then(|| Msg::TabWidth(width + 1))
            ),
            toggle(
                p,
                "Sync Markdown scrolling",
                prefs.sync_scroll,
                Msg::SyncScroll
            ),
            link(p, "keyboard", "Keyboard shortcuts", Msg::Shortcuts)
        ]
        .spacing(9);
        let code = column![
            toggle(p, "Line numbers", prefs.line_numbers, Msg::LineNumbers),
            toggle(p, "Indent guides", prefs.indent_guides, Msg::IndentGuides),
            toggle(
                p,
                "Close brackets and quotes",
                prefs.auto_pairs,
                Msg::AutoPairs
            )
        ]
        .spacing(9);
        let spelling = column![
            toggle(p, "Check while typing", prefs.auto_spell, Msg::AutoSpell),
            label("Spelling language", 13, p.dim),
            field(p, "en-US", &prefs.spell_language)
                .on_input(Msg::Lang)
                .on_submit(Msg::Spell),
            label("en-US includes an offline fallback.", 12, p.dim),
            link(
                p,
                "spell",
                "Personal dictionary",
                Msg::Desktop(desktop::Action::Dictionary)
            )
        ]
        .spacing(9);
        let mut recovery = column![].spacing(9);
        if self.private {
            recovery = recovery.push(label(
                "Private window. Save your notes before closing.",
                13,
                p.dim,
            ));
        } else {
            recovery = recovery
                .push(label("Drafts are saved separately on this PC.", 13, p.dim))
                .push(link(
                    p,
                    "history",
                    "Files and history",
                    Msg::Panel(Panel::Files),
                ))
                .push(link(
                    p,
                    "private",
                    "Clear recovery and go private",
                    Msg::Clear,
                ));
        }
        let mut groups = column![
            self.group(p, Group::Appearance, appearance.into()),
            self.group(p, Group::Editor, writing.into()),
            self.group(p, Group::Code, code.into()),
            self.group(p, Group::Spelling, spelling.into()),
        ]
        .spacing(14);
        if cfg!(windows) {
            groups = groups.push(self.group(p, Group::Windows, self.desktop_settings(p)));
        }
        if !self.private {
            groups = groups.push(self.group(p, Group::Saving, self.save_settings(p)));
        }
        let content = groups
            .push(self.group(p, Group::Recovery, recovery.into()))
            .push(
                container(
                    row![
                        logo(20.),
                        label(
                            concat!("NoteStackX   ·   ", env!("CARGO_PKG_VERSION")),
                            12,
                            p.dim
                        )
                    ]
                    .spacing(7)
                    .align_y(Center),
                )
                .center_x(Fill)
                .padding(6),
            );
        sidebar(self, p, "settings", "Settings", content.into())
    }
    fn corrections(&self, p: Palette) -> El<'_> {
        let t = self.tab();
        let mut content = column![].spacing(10);
        if self.checking.is_some() {
            content = content.push(label("Checking spelling…", 14, p.dim));
        } else if t.spelling.is_empty() {
            let done = t.inspected.is_some();
            content = content.push(
                row![
                    icon(
                        if done { "check" } else { "spell" },
                        if done { p.good } else { p.dim },
                        17.
                    ),
                    label(
                        if done {
                            "No spelling issues found."
                        } else {
                            "Run a check to see suggestions."
                        },
                        14,
                        p.ink
                    )
                ]
                .align_y(Center)
                .spacing(7),
            );
        } else {
            let count = t.spelling.len();
            content = content.push(section(p, "Suggestions")).push(label(
                match count {
                    1 => "1 possible misspelling".to_owned(),
                    n if n > 30 => format!("First 30 of {n} possible misspellings"),
                    n => format!("{n} possible misspellings"),
                },
                13,
                p.dim,
            ));
            for (i, issue) in t.spelling.iter().take(30).enumerate() {
                let word = button(
                    text(&issue.word)
                        .size(14)
                        .color(p.danger)
                        .font(strong())
                        .wrapping(text::Wrapping::Glyph),
                )
                .style(move |_, state| base(p, state, false))
                .on_press(Msg::Pick(i))
                .padding([5, 7])
                .width(Fill);
                let mut choices =
                    column![row![word, pill(p, "Ignore", Msg::Skip(i), false)].align_y(Center),]
                        .spacing(3);
                for item in issue.suggestions.iter().take(3) {
                    choices = choices.push(
                        button(
                            row![
                                icon("right", p.good, 14.),
                                text(item)
                                    .size(14)
                                    .color(p.ink)
                                    .wrapping(text::Wrapping::Glyph)
                            ]
                            .spacing(8)
                            .align_y(Center),
                        )
                        .on_press(Msg::Suggestion(i, item.clone()))
                        .padding([5, 7])
                        .width(Fill)
                        .style(move |_, s| base(p, s, false)),
                    );
                }
                content = content.push(container(choices).padding(6).style(move |_| card(p)));
            }
        }
        content = content.push(primary(p, "Check again", Msg::Spell));
        sidebar(self, p, "spell", "Spelling", content.into())
    }
}
