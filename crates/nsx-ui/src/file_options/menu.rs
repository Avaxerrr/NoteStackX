//! The status bar shows the file on disk. Choices here apply only to Save As.
use super::*;
use crate::design::{base, card, gap, icon, line, scroll};
use iced::widget::column;
use iced::{
    Center, Fill, Padding,
    widget::{button, container, opaque, row, scrollable},
};

impl App {
    pub(crate) fn encoding_menu(&self, p: Palette) -> El<'_> {
        let choice = |name, selected, action| {
            let mut r = row![
                label(name, 14, if selected { p.accent } else { p.ink }),
                gap()
            ]
            .align_y(Center);
            if selected {
                r = r.push(icon("check", p.accent, 15.));
            }
            button(r)
                .width(Fill)
                .padding([6, 9])
                .on_press(Msg::Files(action))
                .style(move |_, s| base(p, s, selected))
        };
        let current = self.conversion();
        let mut encodings = column![].spacing(2);
        for name in ENCODINGS {
            encodings = encodings.push(choice(
                name,
                current.encoding == name,
                Action::Encoding(name),
            ));
        }
        let options = column![
            section(p, "Encoding"),
            encodings,
            line(p),
            section(p, "Line endings"),
            row![
                choice("CRLF", current.crlf, Action::Ending(true)),
                choice("LF", !current.crlf, Action::Ending(false))
            ]
            .spacing(6),
            line(p),
            row![gap(), primary(p, "Save as…", Msg::Files(Action::Convert))]
        ]
        .spacing(10)
        .padding(12);
        let popup = opaque(
            container(scrollable(options).style(move |theme, status| scroll(p, theme, status)))
                .width(232)
                .max_height((self.height - 48.).max(1.))
                .style(move |_| card(p)),
        );
        container(popup)
            .align_right(Fill)
            .align_bottom(Fill)
            .padding(Padding::default().right(66).bottom(36))
            .into()
    }
}
