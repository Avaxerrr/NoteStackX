//! Drive the actual widget tree, including stack event routing and clipped
//! software repaints, without opening a desktop window.
use super::*;
use iced::{
    Color, Event, Point, Rectangle, Renderer,
    advanced::{
        Layout, Shell, clipboard,
        graphics::Viewport,
        layout,
        renderer::{self, Renderer as _},
        widget::Tree,
    },
    mouse::{Button, Cursor, Event as Mouse},
};

#[path = "menu_tests/desktop.rs"]
mod desktop_tests;
#[path = "menu_tests/formats.rs"]
mod format_tests;
#[path = "rich/pictures/integration.rs"]
mod media_tests;
#[path = "menu_tests/memory.rs"]
mod memory;
#[path = "menu_tests/picture_input.rs"]
mod picture_input;
#[path = "menu_tests/picture_selection.rs"]
mod picture_selection;
#[cfg(feature = "gpu")]
#[path = "menu_tests/renderers.rs"]
mod renderers;
#[path = "rich/tests.rs"]
mod rich_tests;
#[path = "menu_tests/routine.rs"]
mod routine;
#[path = "menu_tests/editor_tools.rs"]
mod tools;
#[path = "menu_tests/visual.rs"]
mod visual_tests;
#[path = "menu_tests/workloads.rs"]
mod workloads;
#[path = "menu_tests/workspace.rs"]
mod workspace;
const SIZE: Size = Size::new(1080., 720.);

struct Window {
    tree: Tree,
    renderer: Renderer,
}

fn software(renderer: &mut Renderer) -> &mut iced_tiny_skia::Renderer {
    #[cfg(feature = "gpu")]
    {
        let Renderer::Secondary(cpu) = renderer else {
            panic!("Expected the software renderer")
        };
        cpu
    }
    #[cfg(not(feature = "gpu"))]
    {
        renderer
    }
}

fn click(window: &mut Window, app: &mut App, x: f32, y: f32) {
    let point = Point::new(x, y);
    window.pointer(app, point, Mouse::ButtonPressed(Button::Left));
    window.pointer(app, point, Mouse::ButtonReleased(Button::Left));
}
impl Window {
    fn paint(&mut self, app: &App) -> tiny_skia::Pixmap {
        self.paint_scaled(app, SIZE, 1.)
    }
    fn prepare(&mut self, app: &App, size: Size) {
        let bounds = Rectangle::with_size(size);
        let mut element = app.view();
        self.tree.diff(element.as_widget());
        let widget = element.as_widget_mut();
        let node = widget.layout(
            &mut self.tree,
            &self.renderer,
            &layout::Limits::new(Size::ZERO, size),
        );
        self.renderer.reset(bounds);
        widget.draw(
            &self.tree,
            &mut self.renderer,
            &if app.prefs.dark {
                Theme::Dark
            } else {
                Theme::Light
            },
            &renderer::Style::default(),
            Layout::new(&node),
            Cursor::Unavailable,
            &bounds,
        );
    }
    fn paint_scaled(&mut self, app: &App, size: Size, scale: f32) -> tiny_skia::Pixmap {
        let width = (size.width * scale) as u32;
        let height = (size.height * scale) as u32;
        self.prepare(app, size);
        let bounds = Rectangle::with_size(size);
        let mut pix = tiny_skia::Pixmap::new(width, height).unwrap();
        let mut mask = tiny_skia::Mask::new(width, height).unwrap();
        software(&mut self.renderer).draw(
            &mut pix.as_mut(),
            &mut mask,
            &Viewport::with_physical_size(Size::new(width, height), scale),
            &[bounds],
            Color::WHITE,
        );
        // Iced tiny-skia targets a BGRA window surface. Normalize to RGBA for assertions.
        for pixel in pix.data_mut().as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
        }
        pix
    }
}

#[test]
fn middle_scroll_distance_tracks_elapsed_time_across_refresh_rates() {
    let mut distances = Vec::new();
    for hz in [30, 60, 75, 120, 144, 165, 180, 240, 360] {
        let mut app = boot(None, true);
        let text = "Sample line\n".repeat(500);
        paste(&mut app, &text);
        app.tab_mut().locate(&text, 0, 0);
        let mut w = Window::new(&app);
        w.prepare(&app, SIZE);
        let origin = Point::new(400., 200.);
        let cursor = Point::new(400., 360.);
        w.pointer(&mut app, origin, Mouse::ButtonPressed(Button::Middle));
        // Establish the same time origin before moving out of the dead zone.
        let start = Instant::now();
        let redraw = |frame: u32| {
            let elapsed = Duration::from_secs_f64(f64::from(frame) / f64::from(hz));
            Event::Window(window::Event::RedrawRequested(start + elapsed))
        };
        w.event(&mut app, origin, redraw(0));
        w.hover(&mut app, cursor.x, cursor.y);
        for i in 1..=hz {
            w.event(&mut app, cursor, redraw(i));
        }
        let distance = app.tab().scroll;
        assert!(distance > 0, "No movement at {hz} Hz");
        w.pointer(&mut app, cursor, Mouse::ButtonReleased(Button::Middle));
        w.event(&mut app, cursor, redraw(hz + 1));
        assert_eq!(app.tab().scroll, distance);
        distances.push(distance);
    }
    assert!(
        distances.iter().max().unwrap() - distances.iter().min().unwrap() <= 1,
        "{distances:?}"
    );
}

#[test]
fn middle_click_latches_and_held_drag_stops_on_release() {
    for held in [false, true] {
        let mut app = boot(None, false);
        let text = "A new row\n".repeat(200);
        paste(&mut app, &text);
        app.tab_mut().locate(&text, 0, 0);
        let mut w = Window::new(&app);
        w.paint(&app);
        let start = Point::new(400., 225.);
        let end = Point::new(400., 510.);
        w.pointer(&mut app, start, Mouse::ButtonPressed(Button::Middle));
        if !held {
            w.pointer(&mut app, start, Mouse::ButtonReleased(Button::Middle));
        }
        w.hover(&mut app, end.x, end.y);
        let frame = |ms| {
            Event::Window(window::Event::RedrawRequested(
                Instant::now() + Duration::from_millis(ms),
            ))
        };
        w.event(&mut app, end, frame(50));
        let position = app.tab().scroll;
        assert!(position >= 3);
        w.pointer(
            &mut app,
            end,
            if held {
                Mouse::ButtonReleased(Button::Middle)
            } else {
                Mouse::ButtonPressed(Button::Middle)
            },
        );
        w.event(&mut app, end, frame(100));
        assert_eq!(position, app.tab().scroll);
        assert_eq!(app.tab().buffer.cursor().position.line, 0);
    }
}

#[test]
fn wrapped_scroll_endpoints_work_in_both_directions() {
    let mut app = boot(None, false);
    let text = "one wrapped paragraph ".repeat(33);
    let text = (0..70)
        .map(|_| text.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    paste(&mut app, &text);
    app.tab_mut().locate(&text, 0, 0);
    send(&mut app, Msg::Tick);
    let mut w = Window::new(&app);
    let first = w.paint(&app);
    for (y, line) in [(663., 69), (91., 0)] {
        let p = Point::new(1072., y);
        w.pointer(&mut app, p, Mouse::ButtonPressed(Button::Left));
        w.pointer(&mut app, p, Mouse::ButtonReleased(Button::Left));
        let screen = w.paint(&app);
        assert_eq!(first.pixel(1072, 100) == screen.pixel(1072, 100), line == 0);
        let hit = Point::new(70., if line == 0 { 112. } else { 664. });
        w.pointer(&mut app, hit, Mouse::ButtonPressed(Button::Left));
        w.pointer(&mut app, hit, Mouse::ButtonReleased(Button::Left));
        assert_eq!(app.tab().buffer.cursor().position.line, line);
    }
}

#[test]
fn actual_source_scrollbar_moves_document_without_moving_caret() {
    let mut app = boot(None, false);
    let text = (0..160)
        .map(|i| format!("Line #{i} with several words\n"))
        .collect::<String>();
    paste(&mut app, &text);
    app.tab_mut().locate(&text, 0, 0);
    let mut w = Window::new(&app);
    let first = w.paint(&app);
    assert_ne!(first.pixel(1073, 110), first.pixel(1073, 450));
    let caret = app.tab().buffer.cursor();
    w.pointer(
        &mut app,
        Point::new(1073., 112.),
        Mouse::ButtonPressed(Button::Left),
    );
    w.hover(&mut app, 1073., 680.);
    w.pointer(
        &mut app,
        Point::new(1073., 680.),
        Mouse::ButtonReleased(Button::Left),
    );
    let last = w.paint(&app);
    assert!(app.tab().scroll > 100);
    assert_ne!(first.pixel(1073, 110), last.pixel(1073, 110));
    assert_ne!(first.pixel(1073, 650), last.pixel(1073, 650));
    assert_eq!(caret, app.tab().buffer.cursor());
    assert_eq!(text, app.tab().source());
}

#[test]
fn actual_spelling_wave_tracks_wrapped_glyphs_and_clears_on_edit() {
    for dark in [false, true] {
        let mut app = boot(None, false);
        app.prefs.dark = dark;
        app.prefs.auto_spell = true;
        let text = format!("café 🦀\n{}wrngly end", "with a long line ".repeat(13));
        paste(&mut app, &text);
        let t = app.tab();
        let start = text.find("wrngly").unwrap();
        let msg = Msg::Checked(
            t.id,
            t.history.revision,
            app.prefs.spell_language.clone(),
            Ok(vec![Spelling {
                range: start..start + 6,
                word: "wrngly".into(),
                suggestions: vec![],
            }]),
        );
        send(&mut app, msg);
        let mut w = Window::new(&app);
        let painted = w.paint(&app);
        let red = |pix: &tiny_skia::Pixmap| {
            pix.pixels()
                .iter()
                .skip(1080 * 140)
                .take(1080 * 400)
                .filter(|c| c.red() > 180 && c.green() < 145 && c.blue() < 155)
                .count()
        };
        assert!(red(&painted) > 20, "wave missing in dark={dark}");
        edit(&mut app, ed::Edit::Insert('a'));
        assert_eq!(red(&w.paint(&app)), 0);
    }
}

#[test]
fn source_highlights_untitled_and_resets_after_override() {
    let mut app = boot(None, false);
    let text = "fn main() {\n    let price = 42;\n    println!(\"Hello, world!\");\n}";
    paste(&mut app, text);
    send(&mut app, Msg::Tick);
    assert_eq!(app.tab().language, "rs");
    let mut w = Window::new(&app);
    let code = w.paint(&app);
    let purple = |p: &tiny_skia::Pixmap| {
        p.pixels()
            .iter()
            .skip(1080 * 90)
            .take(1080 * 130)
            .filter(|c| c.blue() > 150 && c.red() < 150 && c.green() < 110)
            .count()
    };
    assert!(purple(&code) > 0);
    send(&mut app, Msg::Language("txt"));
    assert_eq!(app.tab().language, "txt");
    assert_eq!(purple(&w.paint(&app)), 0);
    send(&mut app, Msg::Language("auto"));
    assert_eq!(app.tab().language, "rs");
    assert_eq!(app.tab().source(), text);
}

#[test]
fn unwrapped_horizontal_track_shifts_hit_testing() {
    let mut app = boot(None, false);
    app.prefs.wrap = false;
    let text = "abcdefghij".repeat(40);
    paste(&mut app, &text);
    app.tab_mut().locate(&text, 0, 0);
    let mut w = Window::new(&app);
    let first = w.paint(&app);
    w.pointer(
        &mut app,
        Point::new(1030., 681.),
        Mouse::ButtonPressed(Button::Left),
    );
    w.pointer(
        &mut app,
        Point::new(1030., 681.),
        Mouse::ButtonReleased(Button::Left),
    );
    let last = w.paint(&app);
    assert_ne!(first.pixel(33, 681), last.pixel(33, 681));
    w.pointer(
        &mut app,
        Point::new(60., 106.),
        Mouse::ButtonPressed(Button::Right),
    );
    assert!(app.tab().buffer.cursor().position.column > 150);
}
impl Window {
    fn new(app: &App) -> Self {
        let renderer = iced_tiny_skia::Renderer::new(design::ui_font(), iced::Pixels(16.0));
        #[cfg(feature = "gpu")]
        let renderer = Renderer::Secondary(renderer);
        Self {
            tree: Tree::new(app.view().as_widget()),
            renderer,
        }
    }
    fn pointer(&mut self, app: &mut App, point: Point, event: Mouse) {
        self.event(app, point, Event::Mouse(event))
    }
    fn event(&mut self, app: &mut App, point: Point, event: Event) {
        self.event_sized(app, point, event, SIZE);
    }
    fn event_sized(&mut self, app: &mut App, point: Point, event: Event, size: Size) {
        for msg in self.route(app, point, event, size) {
            send(app, msg);
        }
    }
    fn route(&mut self, app: &App, point: Point, event: Event, size: Size) -> Vec<Msg> {
        let mut messages = Vec::new();
        {
            let mut element = app.view();
            self.tree.diff(element.as_widget());
            let widget = element.as_widget_mut();
            let node = widget.layout(
                &mut self.tree,
                &self.renderer,
                &layout::Limits::new(Size::ZERO, size),
            );
            widget.update(
                &mut self.tree,
                &event,
                Layout::new(&node),
                Cursor::Available(point),
                &self.renderer,
                &mut clipboard::Null,
                &mut Shell::new(&mut messages),
                &Rectangle::with_size(size),
            );
        }
        messages
    }
    fn hover(&mut self, app: &mut App, x: f32, y: f32) {
        let position = Point::new(x, y);
        self.pointer(app, position, Mouse::CursorMoved { position });
    }
}

#[test]
fn headings_cancel_short_crossings_and_switch_over_an_open_popup() {
    let mut app = boot(None, false);
    let mut window = Window::new(&app);
    window.hover(&mut app, 25., 64.);
    let old = app.menus.generation;
    window.hover(&mut app, 500., 250.);
    send(&mut app, Msg::MenuReady(Menu::File, old));
    assert_eq!(app.menu, None);
    window.hover(&mut app, 25., 64.);
    let current = app.menus.generation;
    send(&mut app, Msg::MenuReady(Menu::File, current));
    assert_eq!(app.menu, Some(Menu::File));
    window.hover(&mut app, 68., 64.);
    assert_eq!(app.menu, Some(Menu::Edit));
    window.hover(&mut app, 117., 64.);
    assert_eq!(app.menu, Some(Menu::Format));
    window.hover(&mut app, 180., 160.);
    assert_eq!(app.menu, Some(Menu::Format));
    window.hover(&mut app, 800., 600.);
    let expired = app.menus.generation;
    window.hover(&mut app, 180., 160.);
    send(&mut app, Msg::MenuExpire(expired));
    assert_eq!(app.menu, Some(Menu::Format));
    window.hover(&mut app, 800., 600.);
    let latest = app.menus.generation;
    send(&mut app, Msg::MenuExpire(latest));
    assert_eq!(app.menu, None);
    send(&mut app, Msg::Menu(Menu::File));
    window.hover(&mut app, 117., 64.);
    assert_eq!(app.menu, Some(Menu::Format));
    window.pointer(
        &mut app,
        Point::new(800., 600.),
        Mouse::ButtonPressed(Button::Left),
    );
    assert_eq!(app.menu, None);
}

#[test]
fn clipped_hover_repaints_leave_other_rows_identical() {
    for dark in [true, false] {
        let mut app = boot(None, false);
        app.prefs.dark = dark;
        send(&mut app, Msg::Menu(Menu::Format));
        let mut window = Window::new(&app);
        let mut element = app.view();
        let widget = element.as_widget_mut();
        let bounds = Rectangle::with_size(SIZE);
        let node = widget.layout(
            &mut window.tree,
            &window.renderer,
            &layout::Limits::new(Size::ZERO, SIZE),
        );
        let viewport = Viewport::with_physical_size(Size::new(1080, 720), 1.);
        let mut pixels = tiny_skia::Pixmap::new(1080, 720).unwrap();
        let mut mask = tiny_skia::Mask::new(1080, 720).unwrap();
        let mut paint = |y, area| {
            window.renderer.reset(bounds);
            widget.draw(
                &window.tree,
                &mut window.renderer,
                &if dark { Theme::Dark } else { Theme::Light },
                &renderer::Style::default(),
                Layout::new(&node),
                Cursor::Available(Point::new(200., y)),
                &bounds,
            );
            software(&mut window.renderer).draw(
                &mut pixels.as_mut(),
                &mut mask,
                &viewport,
                &[area],
                Color::WHITE,
            );
            pixels.pixel(210, 260).unwrap()
        };
        let original = paint(100., bounds);
        for y in [130., 100., 130., 100.] {
            let after = paint(
                y,
                Rectangle::new(Point::new(90., 82.), Size::new(280., 80.)),
            );
            assert_eq!(after, original);
        }
    }
}

#[test]
fn right_click_preserves_selection_and_offers_an_undoable_spelling_fix() {
    let mut app = boot(None, false);
    let source = "caf\u{e9}\nmisspeled";
    paste(&mut app, source);
    send(&mut app, Msg::Edit(ed::Action::SelectAll));
    let mut window = Window::new(&app);
    window.pointer(
        &mut app,
        Point::new(49., 136.),
        Mouse::ButtonPressed(Button::Right),
    );
    assert_eq!(app.menu, Some(Menu::Context));
    assert_eq!(app.tab().selection(source), 0..source.len());
    let tab = app.tab();
    let result = Msg::ContextChecked(
        tab.id,
        tab.history.revision,
        app.prefs.spell_language.clone(),
        Ok(vec![Spelling {
            word: "misspeled".into(),
            range: 6..15,
            suggestions: vec!["misspelled".into()],
        }]),
    );
    send(&mut app, result);
    assert_eq!(app.menu, Some(Menu::Context));
    assert_eq!(app.panel, None);
    app.spelling_at_click().expect("hit the second line");
    // Choose the first suggestion directly through the popup.
    let point = Point::new(113., 381.);
    window.pointer(&mut app, point, Mouse::ButtonPressed(Button::Left));
    window.pointer(&mut app, point, Mouse::ButtonReleased(Button::Left));
    assert_eq!(app.tab().source(), "caf\u{e9}\nmisspelled");
    assert_eq!(app.menu, None);
    send(&mut app, Msg::Undo(false));
    assert_eq!(app.tab().source(), source);
}

#[test]
fn stale_spelling_results_cannot_change_the_menu_for_a_newer_revision() {
    let mut app = boot(None, false);
    let mut window = Window::new(&app);
    paste(&mut app, "mistke");
    let id = app.tab().id;
    let old = app.tab().history.revision;
    let lang = app.prefs.spell_language.clone();
    let right = Mouse::ButtonPressed(Button::Right);
    window.pointer(&mut app, Point::new(37., 111.), right);
    assert_eq!(app.checking, Some(id));
    edit(&mut app, ed::Edit::Insert('x'));
    assert_eq!(app.menu, None);
    window.pointer(&mut app, Point::new(37., 111.), right);
    send(
        &mut app,
        Msg::ContextChecked(
            id,
            old,
            lang.clone(),
            Ok(vec![Spelling {
                range: 0..6,
                word: "mistke".into(),
                suggestions: vec!["mistake".into()],
            }]),
        ),
    );
    assert!(app.spelling_at_click().is_none());
    assert_eq!(app.checking, Some(id));
    let current = app.tab().history.revision;
    send(
        &mut app,
        Msg::ContextChecked(id, current, lang, Err("no dictionary".into())),
    );
    assert!(app.prompt.is_none());
    assert_eq!(app.menu, Some(Menu::Context));
    assert_eq!(app.checking, None);
    send(&mut app, Msg::MenuBlur);
    assert_eq!(app.menu, None);
}

#[test]
fn right_click_near_window_edge_keeps_edit_commands_in_view() {
    let mut app = boot(None, false);
    paste(&mut app, "a note");
    let mut window = Window::new(&app);
    window.pointer(
        &mut app,
        Point::new(1070., 680.),
        Mouse::ButtonPressed(Button::Right),
    );
    assert_eq!(app.menu, Some(Menu::Context));
    // Select all in the sixth row of the lower-right aligned menu.
    let point = Point::new(895., 662.);
    window.pointer(&mut app, point, Mouse::ButtonPressed(Button::Left));
    window.pointer(&mut app, point, Mouse::ButtonReleased(Button::Left));
    assert_eq!(app.menu, None);
    assert_eq!(app.tab().selection("a note"), 0..6);
}

#[path = "menu_tests/appearance.rs"]
mod appearance;

#[path = "menu_tests/panel_scroll.rs"]
mod panel_scroll;
