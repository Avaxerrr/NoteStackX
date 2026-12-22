//! Intercept zoom before the source or preview can also scroll. Keeping the
//! layer inside the document area leaves the sidebar and menus independent.
use super::*;
use iced::{
    Event, Fill, Length, Rectangle, Renderer,
    advanced::{
        Clipboard, Layout, Shell, Widget, layout, renderer,
        widget::{Tree, tree},
    },
    mouse::{self, Button, ScrollDelta},
};

pub struct Gestures;

#[derive(Default)]
struct State {
    ctrl: bool,
    steps: f32,
}

impl Widget<Msg, Theme, Renderer> for Gestures {
    fn size(&self) -> Size<Length> {
        Size::new(Fill, Fill)
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(limits.max())
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &Renderer,
        _: &mut dyn Clipboard,
        shell: &mut Shell<'_, Msg>,
        _: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<State>();
        match event {
            Event::Window(window::Event::Unfocused) => *state = State::default(),
            Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers)) => {
                state.ctrl = modifiers.control() || modifiers.command();
                state.steps = 0.;
            }
            Event::Mouse(event) if state.ctrl && cursor.is_over(layout.bounds()) => {
                match event {
                    mouse::Event::WheelScrolled { delta } => {
                        // Accumulate precision wheel and trackpad fractions. Zoom(0)
                        // means reset, so never publish it for a partial step.
                        let steps = match *delta {
                            ScrollDelta::Lines { y, .. } => y,
                            ScrollDelta::Pixels { y, .. } => y / 48.,
                        };
                        if steps == 0. || !steps.is_finite() {
                            return;
                        }
                        if steps * state.steps < 0. {
                            state.steps = 0.;
                        }
                        state.steps += steps;
                        let whole = state.steps.trunc();
                        state.steps -= whole;
                        if whole != 0. {
                            shell.publish(Msg::Zoom(whole.clamp(-30., 30.) as i16));
                        }
                    }
                    mouse::Event::ButtonPressed(Button::Middle) => {
                        state.steps = 0.;
                        shell.publish(Msg::Zoom(0));
                    }
                    _ => return,
                }
                shell.capture_event();
            }
            _ => {}
        }
    }

    fn draw(
        &self,
        _: &Tree,
        _: &mut Renderer,
        _: &Theme,
        _: &renderer::Style,
        _: Layout<'_>,
        _: mouse::Cursor,
        _: &Rectangle,
    ) {
    }
}
