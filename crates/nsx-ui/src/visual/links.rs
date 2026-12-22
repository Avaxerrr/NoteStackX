use super::*;
use crate::design::*;
use iced::{
    Center,
    widget::{column, container, row, text},
};
use std::ops::Range;

#[derive(Clone, Debug)]
pub(crate) struct Link {
    tab: Id,
    revision: u64,
    range: Range<usize>,
    label: String,
    destination: String,
    existing: bool,
    error: bool,
}
#[derive(Clone, Debug)]
pub(crate) enum Input {
    Label(String),
    Destination(String),
    Unlink,
}

impl Link {
    pub(crate) fn view(&self, p: Palette) -> El<'_> {
        let mut actions = row![].align_y(Center).spacing(8);
        if self.existing {
            actions = actions.push(pill(p, "Remove link", Msg::EditLink(Input::Unlink), false));
        }
        actions = actions
            .push(gap())
            .push(pill(p, "Cancel", Msg::Dismiss, false))
            .push(action(p, "Apply", Msg::Confirm, false));
        container(
            column![
                row![
                    icon("link", p.accent, 19.),
                    text(if self.existing {
                        "Edit link"
                    } else {
                        "Insert link"
                    })
                    .font(strong())
                    .size(18)
                    .color(p.ink)
                ]
                .spacing(10)
                .align_y(Center),
                label("Display text", 13, p.dim),
                field(p, "Link text", &self.label)
                    .id("link-label")
                    .on_input(|s| Msg::EditLink(Input::Label(s)))
                    .on_submit(Msg::Confirm),
                label("Destination", 13, p.dim),
                field(p, "URL or relative path", &self.destination)
                    .id("link-target")
                    .on_input(|s| Msg::EditLink(Input::Destination(s)))
                    .on_submit(Msg::Confirm),
                if self.error {
                    label("Enter a valid label and destination.", 13, p.danger)
                } else {
                    label("Only the Markdown in this note will change.", 13, p.dim)
                },
                actions
            ]
            .spacing(11),
        )
        .width(440)
        .padding(22)
        .style(move |_| card(p))
        .into()
    }
}
impl App {
    pub(crate) fn open_link(&mut self) -> Task<Msg> {
        let v = self.visual.as_ref().unwrap();
        let raw = &v.map.raw;
        let mut range = self.tab().selection(raw);
        let mut destination = String::new();
        let mut label = raw[range.clone()].to_owned();
        let mut existing = false;
        if let Some((open, close)) =
            v.map.pairs.iter().find(|(a, b)| {
                &raw[a.clone()] == "[" && a.start <= range.start && range.end <= b.end
            })
        {
            let tail = &raw[close.clone()];
            let Some(target) = tail.strip_prefix("](").and_then(|s| s.strip_suffix(')')) else {
                self.tell("Edit the shared reference destination in Source.");
                return focus_editor();
            };
            label = raw[open.end..close.start].to_string();
            destination = target.to_owned();
            range = open.start..close.end;
            existing = true;
        }
        if label.contains(['\n', '[', ']']) || destination.contains('\n') {
            self.tell("Select a single line without nested brackets for a link.");
            return focus_editor();
        }
        let id = if label.is_empty() {
            "link-label"
        } else {
            "link-target"
        };
        self.prompt = Some(Prompt::Link(Link {
            tab: self.tab().id,
            revision: self.tab().history.revision,
            range,
            label,
            destination,
            existing,
            error: false,
        }));
        operation::focus(id)
    }
    pub(crate) fn link_input(&mut self, input: Input) -> Task<Msg> {
        if let Some(Prompt::Link(form)) = &mut self.prompt {
            form.error = false;
            match input {
                Input::Label(s) => form.label = s,
                Input::Destination(s) => form.destination = s,
                Input::Unlink if form.existing => {
                    let form = form.clone();
                    self.prompt = None;
                    return self.apply_link(form, true);
                }
                _ => {}
            }
        }
        Task::none()
    }
    pub(crate) fn apply_link(&mut self, mut form: Link, remove: bool) -> Task<Msg> {
        let Some(v) = self
            .visual
            .as_ref()
            .filter(|v| v.tab.id == form.tab && v.revision == form.revision)
        else {
            self.tell("The note changed. Select the link again.");
            return focus_editor();
        };
        let mut raw = v.map.raw.clone();
        let dest = form.destination.trim();
        let label = if form.label.trim().is_empty() && !remove {
            dest
        } else {
            &form.label
        };
        let next = if remove {
            label.to_string()
        } else {
            format!("[{label}]({dest})")
        };
        let at = form.range.start;
        raw.replace_range(form.range.clone(), &next);
        // Require a single parsed link spanning the proposed edit. This also
        // catches unbalanced parentheses, escaped closers and malformed titles.
        if !remove
            && (dest.is_empty()
                || label.contains(['[', ']', '\n', '\r'])
                || dest.contains(['\n', '\r'])
                || !pulldown_cmark::Parser::new(&raw)
                    .into_offset_iter()
                    .any(|(e, r)| {
                        matches!(
                            e,
                            pulldown_cmark::Event::Start(pulldown_cmark::Tag::Link { .. })
                        ) && r == (at..at + next.len())
                    }))
        {
            form.error = true;
            self.prompt = Some(Prompt::Link(form));
            return operation::focus("link-target");
        }
        let cursor = at + next.len();
        self.tab_mut().replace(&raw, cursor..cursor);
        self.changed();
        focus_editor()
    }
}
