//! A single catalog drives the palette, keyboard editor and accelerator dispatch.
mod bindings;
use super::*;
use crate::design::{self, El};
use bindings::COMMANDS;
use iced::{
    Center, Color, Fill,
    keyboard::{Key, Modifiers, key::Named},
    widget::{button, column, container, mouse_area, opaque, row, scrollable, space, text},
};

const LIST: &str = "commands-list";
const INPUT: &str = "commands-search";
const ROW: f32 = 38.;

#[derive(Clone, Debug)]
pub enum Action {
    Query(String),
    Pick(usize),
    Reset,
    Scrolled(usize),
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Commands,
    Shortcuts,
    Outline,
}

struct Entry {
    label: String,
    hint: String,
    action: Msg,
    level: u8,
    command: Option<&'static str>,
}
pub struct Palette {
    kind: Kind,
    query: String,
    entries: Vec<Entry>,
    matches: Vec<usize>,
    cursor: usize,
    first: usize,
    recording: Option<&'static str>,
    feedback: String,
}
impl Palette {
    fn filter(&mut self) {
        let query = self.query.trim().to_lowercase();
        self.matches = self
            .entries
            .iter()
            .enumerate()
            .filter_map(|(i, e)| {
                let title = e.label.to_lowercase();
                query
                    .split_whitespace()
                    .all(|word| {
                        title.contains(word)
                            || (self.kind != Kind::Outline && e.hint.to_lowercase().contains(word))
                    })
                    .then_some(i)
            })
            .collect();
        // New commands can also contain all terms in an existing command.
        // Prefer an exact name while preserving outline and catalog order.
        if self.kind != Kind::Outline
            && !query.is_empty()
            && let Some(n) = self
                .matches
                .iter()
                .position(|&i| self.entries[i].label.to_lowercase() == query)
        {
            self.matches[..=n].rotate_right(1);
        }
        self.cursor = 0;
        self.first = 0;
    }
    fn selected(&self) -> Option<usize> {
        self.matches.get(self.cursor).copied()
    }
}

impl App {
    pub(super) fn open_palette(&mut self, msg: Msg) -> Task<Msg> {
        let kind = match msg {
            Msg::Outline => Kind::Outline,
            Msg::Shortcuts => Kind::Shortcuts,
            _ => Kind::Commands,
        };
        let mut entries = vec![];
        if kind == Kind::Outline {
            let t = self.tab();
            entries.extend(
                nsx_application::outline(&t.source(), &t.language)
                    .into_iter()
                    .map(|h| Entry {
                        label: h.title,
                        hint: format!("Ln {}", h.line + 1),
                        level: h.level,
                        action: Msg::Jump(t.id, h.line),
                        command: None,
                    }),
            );
        } else {
            entries.extend(COMMANDS.iter().map(|c| Entry {
                label: c.title.into(),
                hint: self.binding(c).into(),
                action: c.action.clone(),
                level: 1,
                command: Some(c.id),
            }));
        }
        let mut palette = Palette {
            kind,
            entries,
            query: String::new(),
            matches: vec![],
            cursor: 0,
            first: 0,
            recording: None,
            feedback: String::new(),
        };
        palette.filter();
        self.palette = Some(palette);
        operation::focus(INPUT)
    }
    pub(super) fn palette_action(&mut self, action: Action) -> Task<Msg> {
        let Some(palette) = self.palette.as_mut() else {
            return Task::none();
        };
        match action {
            Action::Scrolled(row) => {
                palette.first = row.min(palette.matches.len().saturating_sub(1));
                let visible = ((self.height - 218.).clamp(100., 342.) / ROW).floor() as usize;
                if palette.cursor < palette.first || palette.cursor >= palette.first + visible {
                    palette.cursor = palette.first;
                }
            }
            Action::Query(s) => {
                if palette.recording.is_none() {
                    palette.query = s;
                    palette.filter();
                    return operation::snap_to(LIST, operation::RelativeOffset::START);
                }
            }
            Action::Pick(index) => {
                if !palette.matches.contains(&index) {
                    return Task::none();
                }
                let entry = &palette.entries[index];
                if palette.kind == Kind::Shortcuts {
                    palette.feedback.clear();
                    palette.recording = entry.command;
                    palette.cursor = palette
                        .matches
                        .iter()
                        .position(|i| *i == index)
                        .unwrap_or(0);
                } else {
                    let msg = entry.action.clone();
                    self.palette = None;
                    let task = self.update(msg);
                    return if self.palette.is_none()
                        && self.prompt.is_none()
                        && !self.desktop.dictionary
                        && !matches!(self.panel, Some(Panel::Find | Panel::Go))
                    {
                        Task::batch([task, focus_editor()])
                    } else {
                        task
                    };
                }
            }
            Action::Reset => {
                self.prefs.shortcuts.clear();
                self.pending = true;
                return self.open_palette(Msg::Shortcuts);
            }
        }
        Task::none()
    }
    pub(super) fn handle_key(&mut self, key: Key, m: Modifiers) -> Task<Msg> {
        let key = key.as_ref();
        if self.prompt.is_some() {
            if key == Key::Named(Named::Escape) {
                return self.update(Msg::Dismiss);
            }
            if matches!(self.prompt, Some(Prompt::Link(_))) && key == Key::Named(Named::Tab) {
                return if m.shift() {
                    operation::focus("link-label")
                } else {
                    operation::focus("link-target")
                };
            }
            if matches!(self.prompt, Some(Prompt::Close(_)))
                && let Some(save @ Msg::Save(_)) = self.shortcut(key, m)
            {
                return self.update(save);
            }
            return Task::none();
        }
        let Some(palette) = self.palette.as_mut() else {
            if key == Key::Named(Named::Escape)
                && self.menu.is_none()
                && self.selected_picture().is_some()
            {
                return self.update(Msg::Rich(rich::Action::DeselectPicture));
            }
            if key == Key::Named(Named::Escape)
                && self.menu.is_none()
                && self.can_go_back_to_settings()
            {
                return self.update(Msg::BackToSettings);
            }
            if key == Key::Named(Named::Escape)
                && self.menu.is_none()
                && self.panel.is_none()
                && self.tab().mode == Mode::Preview
            {
                return self.update(Msg::Mode(Mode::Preview));
            }
            if let Some(action) = self.shortcut(key, m) {
                return self.update(action);
            }
            return Task::none();
        };
        if let Some(id) = palette.recording {
            if key == Key::Named(Named::Escape) {
                palette.recording = None;
                palette.feedback.clear();
                return operation::focus(INPUT);
            }
            if matches!(
                key,
                Key::Named(Named::Control | Named::Shift | Named::Alt | Named::Meta)
            ) {
                return Task::none();
            }
            let Some(value) = bindings::chord(key, m) else {
                palette.feedback = "Use Ctrl with a letter or number, or F1–F12.".into();
                return Task::none();
            };
            let result = self.assign(id, value.clone());
            if let Some(palette) = &mut self.palette {
                match result {
                    Ok(()) => {
                        if let Some(entry) =
                            palette.entries.iter_mut().find(|e| e.command == Some(id))
                        {
                            entry.hint = value;
                        }
                        palette.feedback.clear();
                        palette.recording = None;
                        return operation::focus(INPUT);
                    }
                    Err(e) => palette.feedback = e,
                }
            }
            return Task::none();
        }
        match key {
            Key::Named(Named::Escape) => self.update(Msg::Dismiss),
            Key::Named(Named::Enter) => {
                if let Some(index) = palette.selected() {
                    self.palette_action(Action::Pick(index))
                } else {
                    Task::none()
                }
            }
            Key::Named(n @ (Named::ArrowDown | Named::ArrowUp)) if !palette.matches.is_empty() => {
                let count = palette.matches.len();
                palette.cursor =
                    (palette.cursor + if n == Named::ArrowDown { 1 } else { count - 1 }) % count;
                let visible = ((self.height - 218.).clamp(100., 342.) / ROW).floor() as usize;
                palette.first = palette.cursor.saturating_sub(2.min(visible - 1));
                operation::scroll_to(
                    LIST,
                    operation::AbsoluteOffset {
                        x: 0.,
                        y: palette.first as f32 * ROW,
                    },
                )
            }
            _ => Task::none(),
        }
    }
    pub(super) fn command_overlay<'a>(&'a self, p: design::Palette, state: &'a Palette) -> El<'a> {
        use design::{base, card, field, gap, icon, keycap, label, line, pill, scroll, strong};
        let (name, glyph, hint) = match state.kind {
            Kind::Commands => ("Commands", "command", "Find a command"),
            Kind::Shortcuts => ("Keyboard shortcuts", "keyboard", "Find an action to rebind"),
            Kind::Outline => ("Document outline", "outline", "Find a heading or symbol"),
        };
        let mut heading = row![
            icon(glyph, p.accent, 18.),
            text(name).font(strong()).size(15).color(p.ink),
            gap()
        ]
        .align_y(Center)
        .spacing(9);
        if state.kind == Kind::Shortcuts {
            heading = heading.push(pill(p, "Reset all", Msg::Palette(Action::Reset), false));
        }
        heading = heading.push(pill(p, "Esc", Msg::Dismiss, false));
        let mut rows = column![].width(Fill);
        if state.matches.is_empty() {
            let label = if state.kind == Kind::Outline && state.entries.is_empty() {
                "No headings or supported code symbols in this tab."
            } else {
                "No matches. Try a shorter search."
            };
            rows = rows.push(container(text(label).size(14).color(p.dim)).padding(18));
        }
        // Reserve the complete height for the thumb, but only lay out
        // nearby rows when a source file has thousands of symbols.
        let start = state.first.saturating_sub(16);
        let end = (state.first + 32).min(state.matches.len());
        if start > 0 {
            rows = rows.push(space().height(start as f32 * ROW));
        }
        for (pos, &i) in state.matches.iter().enumerate().take(end).skip(start) {
            let e = &state.entries[i];
            let active = pos == state.cursor;
            let mut row = row![
                space().width(10. + 12. * f32::from(e.level.saturating_sub(1))),
                container(
                    text(&e.label)
                        .size(14)
                        .color(if active { p.accent } else { p.ink })
                        .wrapping(text::Wrapping::None)
                        .width(Fill)
                )
                .width(Fill)
                .clip(true)
            ]
            .spacing(5)
            .align_y(Center);
            if !e.hint.is_empty() {
                row = row.push(keycap(p, &e.hint));
            } else if state.kind == Kind::Shortcuts {
                row = row.push(label("Assign", 12, p.dim));
            }
            rows = rows.push(
                button(row)
                    .width(Fill)
                    .height(ROW)
                    .padding([7, 9])
                    .style(move |_, s| base(p, s, active))
                    .on_press(Msg::Palette(Action::Pick(i))),
            );
        }
        if end < state.matches.len() {
            rows = rows.push(space().height((state.matches.len() - end) as f32 * ROW));
        }
        let query: El = if let Some(id) = state.recording {
            let name = COMMANDS.iter().find(|c| c.id == id).map_or("", |c| c.title);
            container(label(
                if state.feedback.is_empty() {
                    format!("Press a shortcut for {name} · Esc cancels")
                } else {
                    state.feedback.clone()
                },
                14,
                p.accent,
            ))
            .center_y(36)
            .into()
        } else {
            field(p, hint, &state.query)
                .id(INPUT)
                .on_input(|s| Msg::Palette(Action::Query(s)))
                .into()
        };
        let list_height = ((state.matches.len().max(1) as f32 * ROW).max(60.))
            .min((self.height - 218.).clamp(100., 342.));
        let list = scrollable(rows.padding(iced::Padding::default().right(10)))
            .id(LIST)
            .on_scroll(|v| Msg::Palette(Action::Scrolled((v.absolute_offset().y / ROW) as usize)))
            .height(list_height)
            .width(Fill)
            .style(move |theme, s| scroll(p, theme, s));
        let help = if state.kind == Kind::Shortcuts {
            "Select an action, then press a shortcut"
        } else {
            "↑ ↓   Move       Enter   Select"
        };
        let content = column![
            heading,
            query,
            line(p),
            list,
            line(p),
            row![
                label(help, 12, p.dim),
                gap(),
                label(format!("{} results", state.matches.len()), 12, p.dim)
            ]
            .align_y(Center)
        ]
        .spacing(9);
        let dialog = opaque(
            container(content)
                .padding(15)
                .width(580)
                .style(move |_| card(p)),
        );
        let shade = mouse_area(
            container(space())
                .center(Fill)
                .style(move |_| design::surface(Color::BLACK.scale_alpha(0.24), 0.)),
        )
        .on_press(Msg::Dismiss);
        iced::widget::stack![
            opaque(shade),
            container(dialog)
                .center_x(Fill)
                .padding(iced::Padding::default().top((self.height * 0.12).min(96.)))
        ]
        .into()
    }
}
