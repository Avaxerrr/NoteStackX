//! Source viewport. Keep Iced's authoritative editor, input method, focus,
//! selection and undo path. Only the viewport owns the rails and decorations.
mod highlights;
mod pictures;
pub(crate) const PICTURE_ROWS: u16 = 8;
mod marks;
mod paint;
mod rails;
use super::{Msg, Tab, design::Palette, ed, syntax};
use iced::{
    Color, Event, Fill, Length, Point, Rectangle, Renderer, Size, Theme, Vector,
    advanced::{
        Clipboard, Layout, Shell, Widget, layout, renderer,
        renderer::Renderer as _,
        widget::{self, Tree, tree},
    },
    mouse::{self, Button, Event as Mouse},
};
use nsx_application::{Preferences, Search};
pub(crate) use paint::Paint;
use rails::{Metrics, State};
use std::cell::Cell;

type Input<'a> = ed::TextEditor<'a, syntax::Syntax, Msg, Theme, Paint>;
pub struct Source<'a> {
    inner: Input<'a>,
    visual: Option<&'a crate::visual::Editor>,
    tab: &'a Tab,
    prefs: &'a Preferences,
    search: Option<&'a Search>,
    colors: Palette,
    gutter: f32,
}
// TextEditor::layout recreates the Iced editor handle even when nothing
// changed. That makes the software compositor repaint the entire document
// during sidebar scrolling. A weak handle expires on edits, cursor moves,
// scrolling and replacement without retaining any text or glyph data.
struct LayoutStamp {
    editor: iced::advanced::graphics::text::editor::Weak,
    size: Size,
    font_size: u16,
    wrap: bool,
    mono: bool,
    dark: bool,
    language: String,
    rich: Option<u64>,
}
impl Source<'_> {
    fn wrap(&self) -> bool {
        self.prefs.wrap || self.tab.rich.is_some()
    }
    fn checkbox(&self, state: &State, b: Rectangle, cursor: mouse::Cursor) -> Option<Msg> {
        let visual = self.visual.filter(|v| !v.checks.is_empty())?;
        let area = self.area(b);
        let point = cursor.position_over(area)?;
        let editor = state.last_layout.borrow().as_ref()?.editor.upgrade()?;
        let buffer = editor.buffer();
        let run = buffer.layout_runs().find(|run| {
            (run.line_top..run.line_top + run.line_height).contains(&(point.y - area.y))
        })?;
        let glyph = run
            .glyphs
            .iter()
            .find(|g| (g.x..g.x + g.w).contains(&(point.x - area.x)))?;
        let at = *visual.checks.get(&(run.line_i, glyph.start))?;
        Some(Msg::CheckTask(self.tab.id, visual.revision, at))
    }
    fn can_reuse(&self, stamp: &LayoutStamp, size: Size) -> bool {
        stamp.size == size
            && stamp.font_size == self.prefs.font_size
            && stamp.wrap == self.wrap()
            && stamp.mono == self.prefs.mono
            && stamp.dark == self.prefs.dark
            && stamp.language == self.tab.highlight_language()
            && stamp.rich == self.tab.rich.as_ref().map(|_| self.tab.history.revision)
            && stamp.editor.upgrade().is_some()
    }
}
pub fn padding(markdown: bool) -> [u16; 2] {
    if markdown {
        [crate::markdown_style::PADDING; 2]
    } else {
        [15, 20]
    }
}
const RAIL: f32 = 14.;
impl<'a> Source<'a> {
    pub fn new(
        inner: Input<'a>,
        visual: Option<&'a crate::visual::Editor>,
        tab: &'a Tab,
        prefs: &'a Preferences,
        colors: Palette,
        sz: f32,
        search: Option<&'a Search>,
    ) -> Self {
        let gutter = if !prefs.line_numbers || matches!(tab.language.as_str(), "txt" | "md") {
            0.
        } else {
            (tab.buffer.line_count().max(99).to_string().len() as f32 * sz * 0.62 + 17.).ceil()
        };
        Self {
            inner,
            visual,
            tab,
            prefs,
            search,
            colors,
            gutter,
        }
    }
    fn area(&self, b: Rectangle) -> Rectangle {
        let [pad_y, pad_x] = padding(self.visual.is_some()).map(f32::from);
        Rectangle {
            x: b.x + pad_x + self.gutter,
            y: b.y + pad_y,
            width: (b.width - 2. * pad_x - self.gutter).max(1.),
            height: (b.height - 2. * pad_y).max(1.),
        }
    }
}

impl Widget<Msg, Theme, Renderer> for Source<'_> {
    fn size(&self) -> Size<Length> {
        Size::new(Fill, Fill)
    }
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }
    fn state(&self) -> tree::State {
        tree::State::new(State::new(self.tab.id))
    }
    fn children(&self) -> Vec<Tree> {
        vec![Tree {
            tag: self.inner.tag(),
            state: self.inner.state(),
            children: self.inner.children(),
        }]
    }
    fn diff(&self, tree: &mut Tree) {
        let state = tree.state.downcast_mut::<State>();
        if state.id != self.tab.id {
            *state = State::new(self.tab.id);
        }
        if state.collapsed != self.tab.collapsed() {
            *state = State::new(self.tab.id);
            state.collapsed = self.tab.collapsed();
        }
        self.inner.diff(&mut tree.children[0]);
    }
    fn layout(&mut self, tree: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        let size = limits.max();
        let mut width = (size.width - self.gutter).max(1.);
        // Keep the unwrapped line's origin stable. The outer clip handles horizontal
        // motion, including mouse hit testing, independently of the insertion caret.
        if !self.wrap() {
            width = width.max(4_194_304.)
        }
        let bounds = Size::new(width, size.height);
        let stamp = tree.state.downcast_mut::<State>().last_layout.get_mut();
        let child = if stamp.as_ref().is_some_and(|s| self.can_reuse(s, bounds)) {
            // The inner editor has fixed Fill dimensions and no child nodes.
            layout::Node::new(bounds)
        } else {
            *stamp = None;
            let mut layout = || {
                self.inner.layout(
                    &mut tree.children[0],
                    &Paint::default(),
                    &layout::Limits::new(Size::ZERO, bounds),
                )
            };
            if let Some(offset) = self.tab.initial_scroll.take() {
                use iced::advanced::graphics::text::cosmic_text::{Scroll, with_initial_scroll};
                with_initial_scroll(Scroll::new(offset.line, offset.vertical, 0.), layout)
            } else {
                layout()
            }
        };
        layout::Node::with_children(size, vec![child])
    }
    fn operate(
        &mut self,
        tree: &mut Tree,
        l: Layout<'_>,
        _: &Renderer,
        op: &mut dyn widget::Operation,
    ) {
        self.inner
            .operate(&mut tree.children[0], l, &Paint::default(), op);
    }
    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        l: Layout<'_>,
        cursor: mouse::Cursor,
        _: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Msg>,
        viewport: &Rectangle,
    ) {
        let s = tree.state.downcast_mut::<State>();
        let b = l.bounds();
        match event {
            Event::Keyboard(iced::keyboard::Event::ModifiersChanged(m)) => s.alt = m.alt(),
            Event::Window(iced::window::Event::Unfocused) => s.alt = false,
            _ => {}
        }
        if s.input(event, b, cursor, shell) {
            return;
        }
        if let Event::Mouse(Mouse::ButtonPressed(button @ (Button::Left | Button::Right))) = event
            && let Some(window) = cursor.position_over(b)
            && let Some(index) = s.picture_hits.borrow().at(self.tab, self.area(b), window)
        {
            shell.publish(Msg::Rich(crate::rich::Action::SelectPicture {
                tab: self.tab.id,
                revision: self.tab.history.revision,
                index,
                menu: (*button == Button::Right).then_some(window),
            }));
            shell.capture_event();
            return;
        }
        if matches!(event, Event::Mouse(Mouse::ButtonPressed(Button::Left)))
            && let Some(action) = self.checkbox(s, b, cursor)
        {
            shell.publish(action);
            shell.capture_event();
            return;
        }
        let offset = if self.wrap() { 0. } else { s.x.get() };
        if matches!(event, Event::Mouse(Mouse::ButtonPressed(Button::Left)))
            && let Some(window) = cursor.position_over(b)
            && let Some(editor) = s
                .last_layout
                .borrow()
                .as_ref()
                .and_then(|l| l.editor.upgrade())
        {
            let area = self.area(b);
            let point = window - Vector::new(area.x - offset, area.y);
            let gutter = self.gutter > 0. && window.x < area.x && window.x >= b.x;
            if (gutter || (s.alt && area.contains(window)))
                && let Some(hit) = editor.buffer().hit(point.x.max(0.), point.y)
            {
                let line = self.tab.original_line(hit.line);
                let tool = if gutter {
                    crate::editor_tools::Action::Fold(Some(line))
                } else {
                    crate::editor_tools::Action::Toggle(ed::Position {
                        line,
                        column: hit.index,
                    })
                };
                shell.publish(Msg::EditorTool(tool));
                shell.capture_event();
                return;
            }
        }
        if matches!(event, Event::Mouse(Mouse::ButtonPressed(Button::Right)))
            && let Some(window) = cursor.position_over(b)
        {
            let area = self.area(b);
            let editor = window - Vector::new(area.x - offset, area.y);
            shell.publish(Msg::RightClick { window, editor });
            shell.capture_event();
            return;
        }
        let node = l_node(l);
        let layout = Layout::with_offset(Vector::new(b.x + self.gutter - offset, b.y), &node);
        let cursor =
            if cursor.is_over(b) || matches!(event, Event::Mouse(Mouse::CursorMoved { .. })) {
                cursor
            } else {
                mouse::Cursor::Unavailable
            };
        self.inner.update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            &Paint::default(),
            clipboard,
            shell,
            viewport,
        )
    }
    fn draw(
        &self,
        tree: &Tree,
        r: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        l: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<State>();
        let b = l.bounds();
        state
            .picture_hits
            .borrow_mut()
            .begin(self.tab.history.revision, self.area(b));
        let Some(clip) = b.intersection(viewport) else {
            return;
        };
        let area = self.area(b);
        let mut pass = Paint::default();
        let node = l_node(l);
        let mut draw = || {
            self.inner.draw(
                &tree.children[0],
                &mut pass,
                theme,
                style,
                Layout::with_offset(Vector::new(b.x + self.gutter, b.y), &node),
                cursor,
                viewport,
            )
        };
        if self.tab.rich.is_some() {
            iced::advanced::graphics::text::cosmic_text::with_editor_paragraphs(draw);
        } else {
            draw()
        }
        let source = pass.source();
        if let Some(editor) = &source {
            if self.tab.rich.is_some() {
                pass.align_selection(editor, area);
            }
            let mut stamp = state.last_layout.borrow_mut();
            if stamp.is_none() {
                // Never use the folded view as the source for saves or recovery.
                *self.tab.rendered.borrow_mut() =
                    (!self.tab.collapsed()).then(|| editor.downgrade());
                *stamp = Some(LayoutStamp {
                    editor: editor.downgrade(),
                    size: node.size(),
                    font_size: self.prefs.font_size,
                    wrap: self.wrap(),
                    mono: self.prefs.mono,
                    dark: self.prefs.dark,
                    language: self.tab.highlight_language().to_owned(),
                    rich: self.tab.rich.as_ref().map(|_| self.tab.history.revision),
                });
            }
        }
        let metrics = source.as_ref().map_or_else(Metrics::default, |e| {
            Metrics::read(e, area, self.wrap(), state.metrics.get(), self.tab)
        });
        state.observe(metrics, self.tab, source.as_ref(), area);
        let x = state.x.get();
        r.with_layer(clip, |r| {
            quad(r, b, self.colors.paper, 0.);
            if let Some(ref editor) = source {
                self.background(r, area, editor);
            }
            if let Some(visible) = area.intersection(&clip) {
                r.with_layer(visible, |r| {
                    if let Some(ref editor) = source {
                        self.highlights(r, area, editor, state, x);
                    }
                    r.with_translation(Vector::new(-x, 0.), |r| {
                        pass.replay(r, area + Vector::new(x, 0.));
                    });
                    if let Some(rich) = &self.tab.rich
                        && !rich.positions.is_empty()
                    {
                        self.inline_pictures(
                            r,
                            area,
                            visible,
                            source.as_ref(),
                            rich,
                            &mut state.picture_hits.borrow_mut(),
                        );
                    }
                    if let Some(ref editor) = source {
                        self.squiggles(r, area, editor, x);
                        self.carets(r, area, editor, x);
                    }
                });
            }
            state.draw(r, b, cursor, self.colors);
        });
    }
    fn mouse_interaction(
        &self,
        tree: &Tree,
        l: Layout<'_>,
        cursor: mouse::Cursor,
        _: &Rectangle,
        _: &Renderer,
    ) -> mouse::Interaction {
        let state = tree.state.downcast_ref::<State>();
        let interaction = state.interaction(l.bounds(), cursor);
        if interaction == mouse::Interaction::Text
            && self.checkbox(state, l.bounds(), cursor).is_some()
        {
            return mouse::Interaction::Pointer;
        }
        if interaction == mouse::Interaction::Text
            && let Some(point) = cursor.position()
            && state
                .picture_hits
                .borrow()
                .at(self.tab, self.area(l.bounds()), point)
                .is_some()
        {
            return mouse::Interaction::Pointer;
        }
        interaction
    }
}

fn l_node(l: Layout<'_>) -> layout::Node {
    layout::Node::new(l.children().next().expect("source editor").bounds().size())
}
fn quad(r: &mut Renderer, bounds: Rectangle, color: Color, radius: f32) {
    r.fill_quad(
        renderer::Quad {
            bounds,
            border: iced::Border::default().rounded(radius),
            ..Default::default()
        },
        color,
    )
}
