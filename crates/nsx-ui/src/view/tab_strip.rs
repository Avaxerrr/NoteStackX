//! The drag preview follows the pointer. Slot hit targets stay in the same
//! place as the underlying documents change order.
use super::*;

impl App {
    pub(super) fn tab_strip(&self, p: Palette) -> El<'_> {
        let mut tabs = row![].spacing(4).align_y(Center);
        let room = (self.width - 405.).max(185.);
        let visible = self.tab_window();
        let limit = visible.len();
        let start = visible.start;
        let width = room.min(190. * limit as f32);
        let slot = (width + 4.) / limit as f32;
        let mut preview = None;
        for (i, t) in self.tabs.iter().enumerate().skip(start).take(limit) {
            let on = i == self.active;
            let title = t.title();
            let available =
                (room / limit as f32).min(190.) - if t.history.dirty() { 85. } else { 72. };
            let count = (available / 6.8).floor().max(6.) as usize;
            let short = if title.chars().count() > count {
                format!("{}…", title.chars().take(count - 1).collect::<String>())
            } else {
                title
            };
            let name = if t.pinned {
                "pin"
            } else {
                match t.language.as_str() {
                    "md" => "markdown",
                    "txt" => "file",
                    _ => "code",
                }
            };
            if let Some(drag) = self.dragging
                && drag.id == t.id
                && let Some(x) = drag.x
            {
                // Only inspect adjacent visible slots. Even a restored tab
                // outside its pin group always has its own valid slot.
                let before = self.tabs[start..i]
                    .iter()
                    .rev()
                    .take_while(|other| other.pinned == t.pinned)
                    .count();
                let after = self.tabs[i + 1..visible.end]
                    .iter()
                    .take_while(|other| other.pinned == t.pinned)
                    .count();
                let left = (i - start - before) as f32 * slot;
                let right = (i - start + after) as f32 * slot;
                let w = slot - 16.;
                let badge = container(
                    row![
                        icon(name, Color::WHITE, 15.),
                        container(
                            text(short)
                                .size(13)
                                .font(strong())
                                .color(Color::WHITE)
                                .wrapping(text::Wrapping::None)
                        )
                        .clip(true)
                        .width(Fill),
                        label(format!("{}/{}", i + 1, self.tabs.len()), 11, Color::WHITE)
                    ]
                    .spacing(6)
                    .align_y(Center),
                )
                .padding([0, 9])
                .width(w)
                .center_y(28)
                .style(move |_| surface(p.solid, 7.));
                let x = (x - slot / 2.).clamp(left, right);
                preview = Some(iced::widget::pin(badge).position(iced::Point::new(x + 6., 3.)));
                let target =
                    container(space())
                        .height(34)
                        .width(Fill)
                        .style(move |_| container::Style {
                            border: iced::Border::default()
                                .rounded(8.)
                                .width(2.)
                                .color(p.accent),
                            ..surface(p.tint, 8.)
                        });
                tabs = tabs.push(mouse_area(target).on_enter(Msg::OverTab(t.id)));
                continue;
            }
            let second = self.workspace.companion == Some(t.id);
            let tab_color = if on || second { p.accent } else { p.dim };
            let mut tab = row![
                icon(name, tab_color, 15.),
                container(
                    text(short)
                        .size(13)
                        .wrapping(text::Wrapping::None)
                        .width(Fill)
                        .color(if on { p.ink } else { p.dim })
                )
                .width(Fill)
                .clip(true)
            ]
            .spacing(7)
            .align_y(Center);
            if t.history.dirty() {
                tab = tab.push(
                    container(space())
                        .width(6)
                        .height(6)
                        .style(move |_| surface(p.accent, 3.)),
                );
            }
            let pick = mouse_area(container(tab).clip(true).padding([7, 6]).width(Fill))
                .interaction(Mouse::Pointer)
                .on_press(Msg::StartDrag(t.id));
            let close = button(container(icon("close", p.dim, 13.)).center(22))
                .padding(0)
                .on_press(Msg::Close(t.id))
                .style(move |_, s| base(p, s, false));
            let strip = container(row![pick, close].align_y(Center))
                .padding([0, 5])
                .height(34)
                .center_y(34)
                .style(move |_| container::Style {
                    border: iced::Border::default()
                        .rounded(8.)
                        .width(if on || second { 1. } else { 0. })
                        .color(if on { p.accent } else { p.edge }),
                    ..surface(
                        if on {
                            p.paper
                        } else if second {
                            p.hover
                        } else {
                            p.bg.scale_alpha(0.44)
                        },
                        8.,
                    )
                });
            tabs = tabs.push(
                mouse_area(strip)
                    .on_enter(Msg::OverTab(t.id))
                    .on_middle_press(Msg::Close(t.id)),
            );
        }
        let mut titles = stack![container(tabs).width(width)];
        if let Some(preview) = preview {
            titles = titles.push(preview);
        }
        let area = mouse_area(titles);
        if self.dragging.is_some() {
            area.on_move(|point| Msg::DragAt(point.x))
                .on_release(Msg::ReleaseTab)
                .interaction(Mouse::Grabbing)
                .into()
        } else {
            area.into()
        }
    }
}
