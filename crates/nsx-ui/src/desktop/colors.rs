use super::*;
use iced::widget::column;
use iced::{Border, Color, widget::space};

fn swatch<'a>(p: Palette, color: Color, selected: bool, action: Action) -> El<'a> {
    let round = matches!(action, Action::Accent(_));
    let mark: El = if selected {
        icon("check", Color::WHITE, 16.)
    } else {
        space().into()
    };
    let tile = button(container(mark).center(28))
        .padding(0)
        .on_press(Msg::Desktop(action))
        .style(move |_, state| button::Style {
            background: Some(color.into()),
            border: Border::default()
                .rounded(if round { 14. } else { 7. })
                .width(if state == button::Status::Hovered {
                    2.
                } else {
                    0.
                })
                .color(p.ink),
            ..base(p, state, false)
        });
    tile.into()
}

impl App {
    pub(crate) fn color_settings(&self, p: Palette) -> El<'_> {
        let mut surfaces = row![label("App", 14, p.ink), gap()]
            .spacing(6)
            .align_y(Center);
        for (i, &(color, ..)) in BASES.iter().enumerate() {
            surfaces = surfaces.push(swatch(
                p,
                rgb(color),
                i == self.prefs.app_color as usize,
                Action::AppColor(i as u8),
            ));
        }
        let mut accents = row![label("Accent", 14, p.ink), gap()]
            .spacing(6)
            .align_y(Center);
        for (i, _) in ACCENTS.iter().enumerate() {
            let color = app_palette(self.prefs.dark, 0, i as u8).solid;
            accents = accents.push(swatch(
                p,
                color,
                i == self.prefs.accent as usize,
                Action::Accent(i as u8),
            ));
        }
        column![surfaces, accents]
            .spacing(12)
            .padding([4, 3])
            .into()
    }
}
