//! Iced hides the layout in Content. Capture only this widget's paint commands
//! and replay them in the same draw, so decorations use the actual shaped glyphs.
//! Never retain a strong editor reference across an edit.
use iced::{
    Background, Color, Font, Pixels, Point, Rectangle, Renderer, Transformation,
    advanced::{
        graphics::text::{Editor, Paragraph, editor},
        image, renderer, text,
    },
};
use renderer::Renderer as _;
use text::Renderer as _;

enum Draw {
    Quad(renderer::Quad, Background),
    Source(editor::Weak, Point, Color, Rectangle),
    Hint(text::Text<String>, Point, Color, Rectangle),
    Paragraph(Paragraph, Point, Color, Rectangle),
    Clip(Rectangle),
    EndClip,
    Transform(Transformation),
    EndTransform,
}

#[derive(Default)]
pub(crate) struct Paint(Vec<Draw>);

impl Paint {
    /// Iced updates font metrics before it sets bounds. Doing that to a
    /// populated, unbounded buffer shapes every line on the first layout.
    /// Give a new editor a finite viewport while it's still empty. The source
    /// widget supplies its real bounds and preferences normally on first use.
    pub(crate) fn bounded_content() -> super::ed::Content<Self> {
        use iced::{
            Size, Theme,
            advanced::{Widget, layout, widget::Tree},
        };
        let content = super::ed::Content::new();
        {
            let mut editor: super::ed::TextEditor<'_, _, (), Theme, Self> =
                super::ed::TextEditor::new(&content).height(iced::Fill);
            let mut tree = Tree {
                tag: editor.tag(),
                state: editor.state(),
                children: editor.children(),
            };
            let limits = layout::Limits::new(Size::ZERO, Size::new(1024., 32.));
            let _ = editor.layout(&mut tree, &Self::default(), &limits);
        }
        content
    }

    pub fn source(&self) -> Option<Editor> {
        self.0.iter().find_map(|item| match item {
            Draw::Source(w, ..) => w.upgrade(),
            _ => None,
        })
    }

    /// Iced computes selection rectangles from advance widths relative to
    /// x=0. Shift only the caret/selection quads to the actual paragraph
    /// origin. The background quad precedes Draw::Source and must not move.
    pub fn align_selection(&mut self, editor: &Editor, area: Rectangle) {
        use iced::advanced::graphics::text::cosmic_text::Align;
        let mut runs = editor.buffer().layout_runs().peekable();
        for item in self
            .0
            .iter_mut()
            .skip_while(|item| !matches!(item, Draw::Source(..)))
        {
            let Draw::Quad(q, _) = item else {
                continue;
            };
            let y = q.bounds.y - area.y;
            while runs
                .peek()
                .is_some_and(|run| run.line_top + run.line_height <= y)
            {
                runs.next();
            }
            let Some(run) = runs.peek() else {
                break;
            };
            // The widget supplies a fixed caret height. Use the same
            // shaped row height as its selection, hit testing and scrolling.
            if (run.line_top - y).abs() < 0.01 {
                q.bounds.height = run.line_height;
            }
            let align = editor.buffer().lines[run.line_i].align();
            if matches!(align, Some(Align::Right | Align::Center)) {
                let offset = run.glyphs.first().map_or_else(
                    || {
                        if align == Some(Align::Center) {
                            area.width / 2.
                        } else {
                            area.width
                        }
                    },
                    |g| g.x,
                );
                q.bounds.x = (q.bounds.x + offset).min(area.x + area.width - 1.);
            }
        }
    }

    pub fn replay(self, renderer: &mut Renderer, clip: Rectangle) {
        for item in self.0 {
            match item {
                Draw::Quad(q, b) => renderer.fill_quad(q, b),
                Draw::Source(w, p, c, b) => {
                    if let Some(e) = w.upgrade()
                        && let Some(bounds) = b.intersection(&clip)
                    {
                        // Tiny-skia elides its clip mask when the nominal editor
                        // fits exactly. A partial last line still draws below
                        // those bounds and leaves stale pixels after scrolling.
                        let clip = Rectangle {
                            height: (bounds.height - 0.25).max(0.),
                            ..bounds
                        };
                        renderer.fill_editor(&e, p, c, clip)
                    }
                }
                Draw::Hint(t, p, c, b) => renderer.fill_text(t, p, c, b),
                Draw::Paragraph(t, p, c, b) => renderer.fill_paragraph(&t, p, c, b),
                Draw::Clip(b) => renderer.start_layer(b),
                Draw::EndClip => renderer.end_layer(),
                Draw::Transform(t) => renderer.start_transformation(t),
                Draw::EndTransform => renderer.end_transformation(),
            }
        }
    }
}

impl renderer::Renderer for Paint {
    fn start_layer(&mut self, b: Rectangle) {
        self.0.push(Draw::Clip(b))
    }
    fn end_layer(&mut self) {
        self.0.push(Draw::EndClip)
    }
    fn start_transformation(&mut self, t: Transformation) {
        self.0.push(Draw::Transform(t))
    }
    fn end_transformation(&mut self) {
        self.0.push(Draw::EndTransform)
    }
    fn fill_quad(&mut self, q: renderer::Quad, b: impl Into<Background>) {
        self.0.push(Draw::Quad(q, b.into()))
    }
    fn reset(&mut self, _: Rectangle) {
        self.0.clear()
    }
    fn allocate_image(
        &mut self,
        _: &image::Handle,
        callback: impl FnOnce(Result<image::Allocation, image::Error>) + Send + 'static,
    ) {
        callback(Err(image::Error::Unsupported))
    }
}
impl text::Renderer for Paint {
    type Font = Font;
    type Editor = Editor;
    type Paragraph = Paragraph;
    const ICON_FONT: Font = Renderer::ICON_FONT;
    const CHECKMARK_ICON: char = Renderer::CHECKMARK_ICON;
    const ARROW_DOWN_ICON: char = Renderer::ARROW_DOWN_ICON;
    const SCROLL_UP_ICON: char = Renderer::SCROLL_UP_ICON;
    const SCROLL_DOWN_ICON: char = Renderer::SCROLL_DOWN_ICON;
    const SCROLL_LEFT_ICON: char = Renderer::SCROLL_LEFT_ICON;
    const SCROLL_RIGHT_ICON: char = Renderer::SCROLL_RIGHT_ICON;
    const ICED_LOGO: char = Renderer::ICED_LOGO;
    fn default_font(&self) -> Font {
        crate::design::ui_font()
    }
    fn default_size(&self) -> Pixels {
        Pixels(16.)
    }
    fn fill_paragraph(&mut self, t: &Paragraph, p: Point, c: Color, b: Rectangle) {
        self.0.push(Draw::Paragraph(t.clone(), p, c, b))
    }
    fn fill_editor(&mut self, e: &Editor, p: Point, c: Color, b: Rectangle) {
        self.0.push(Draw::Source(e.downgrade(), p, c, b))
    }
    fn fill_text(&mut self, t: text::Text<String>, p: Point, c: Color, b: Rectangle) {
        self.0.push(Draw::Hint(t, p, c, b))
    }
}
