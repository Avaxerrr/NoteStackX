//! The full row is clickable. Both position and color indicate the current value.
use super::*;

pub fn toggle<'a>(p: Palette, title: &'static str, on: bool, msg: Msg) -> El<'a> {
    let track = if on { p.solid } else { p.dim.scale_alpha(0.72) };
    let knob = container(space())
        .width(13)
        .height(13)
        .style(|_| surface(Color::WHITE, 7.));
    let switch = container(knob)
        .padding(3)
        .width(34)
        .align_x(if on { iced::Right } else { iced::Left })
        .style(move |_| surface(track, 10.));
    button(
        row![label(title, 14, p.ink), gap(), switch]
            .align_y(Center)
            .spacing(6),
    )
    .padding([5, 6])
    .width(Fill)
    .on_press(msg)
    .style(move |_, s| base(p, s, false))
    .into()
}
