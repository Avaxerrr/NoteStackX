use super::*;
use iced::{
    Center, Color, Fill, Length,
    mouse::ScrollDelta,
    widget::{button, column, container, mouse_area, row, scrollable, space, text, text_input},
};
use layout::GAP;

fn control(label: &str, action: Message, active: bool) -> Element<'_, Message> {
    button(text(label).size(14))
        .padding([6, 10])
        .on_press(action)
        .style(if active {
            button::primary
        } else {
            button::text
        })
        .into()
}
impl Reader {
    pub(super) fn view(&self) -> Element<'_, Message> {
        let Some(book) = self.book.as_ref() else {
            return container(
                column![
                    text(self.error.as_deref().unwrap_or("Opening PDF…")).size(17),
                    control("Close", Message::Close, true)
                ]
                .spacing(20)
                .align_x(Center)
                .padding(32),
            )
            .center(Fill)
            .into();
        };
        let l = &book.layout;
        let current = (l.current() + 1).to_string();
        let page = text_input(&current, &book.input)
            .on_input(Message::Input)
            .on_submit(Message::Jump)
            .align_x(Center)
            .width(64)
            .padding(6)
            .size(14);
        let scale = format!("{:.0}%", 100. * l.page_width(l.current()) / BASE);
        let toolbar = row![
            page,
            text(format!("/ {}", l.count())).size(14),
            space::horizontal(),
            control("−", Message::Scale(-1), false),
            container(text(scale).size(14)).center_x(54),
            control("+", Message::Scale(1), false),
            control(
                "Fit width",
                Message::Fit(Zoom::Width),
                l.zoom == Zoom::Width
            ),
            control("Fit page", Message::Fit(Zoom::Page), l.zoom == Zoom::Page),
            space::horizontal(),
            control(
                if book.printing {
                    "Printing…"
                } else {
                    "Print"
                },
                Message::Print,
                false
            ),
            control("Close", Message::Close, false),
        ]
        .spacing(6)
        .align_y(Center)
        .padding([0, 14])
        .height(BAR);
        let mut body = column![toolbar];
        if let Some(e) = &book.print_error {
            body = body.push(text(e).size(14));
        }
        body.push(book.track(self.ctrl)).height(Fill).into()
    }
}

impl Book {
    fn track(&self, ctrl: bool) -> Element<'_, Message> {
        let l = &self.layout;
        let range = l.nearby();
        let mut paper = column![space().height(l.top(range.start) + GAP)]
            .align_x(Center)
            .width((l.width + 2. * GAP).max(l.size.width));
        for i in range.clone() {
            let page: Element<'_, Message> = match self.pages.get(&i) {
                Some(Ok(page)) => {
                    let w = l.page_width(i);
                    image(page.handle.clone())
                        .width(w)
                        .height(w * page.ratio)
                        .into()
                }
                other => {
                    let message = match other {
                        Some(Err(e)) => format!("Page {} · {e}", i + 1),
                        _ => format!("Page {}  ·  Loading…", i + 1),
                    };
                    container(text(message).size(15).color(Color::from_rgb8(77, 81, 100)))
                        .center_x(l.width)
                        .center_y(l.height(i))
                        .style(|_| design::surface(Color::WHITE, 2.))
                        .into()
                }
            };
            paper = paper
                .push(container(page).center_x(l.width).center_y(l.height(i)))
                .push(space().height(GAP));
        }
        let mut area = mouse_area(paper.push(space().height(l.top(l.count()) - l.top(range.end))));
        if ctrl {
            area = area.on_scroll(|d| {
                let y = match d {
                    ScrollDelta::Lines { y, .. } | ScrollDelta::Pixels { y, .. } => y,
                };
                Message::Scale(if y > 0. {
                    1
                } else if y < 0. {
                    -1
                } else {
                    0
                })
            });
        }
        let track = scrollable(area)
            .id(TRACK)
            .direction(scrollable::Direction::Both {
                vertical: Default::default(),
                horizontal: Default::default(),
            })
            .on_scroll(|view| {
                let o = view.absolute_offset();
                Message::Scrolled(o.x, o.y)
            })
            .width(Length::Fill)
            .height(Fill);
        container(track)
            .width(Fill)
            .height(Fill)
            .style(|theme: &iced::Theme| {
                let palette = theme.extended_palette();
                design::surface(palette.background.strong.color, 0.)
            })
            .into()
    }
}
