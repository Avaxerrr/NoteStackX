use super::*;
use iced::{
    advanced::{graphics::text::Editor, text::editor::Editor as _},
    time::{Duration, Instant},
    window,
};

#[derive(Clone, Copy, Default)]
pub(super) struct Metrics {
    revision: u64,
    line: usize,
    extra_before: f32,
    wrapped: bool,
    max_steps: f32,
    top: f32,
    rows: f32,
    page: f32,
    height: f32,
    width: f32,
    visible: f32,
}
impl Metrics {
    pub fn read(e: &Editor, area: Rectangle, wrap: bool, old: Self, t: &Tab) -> Self {
        let buffer = e.buffer();
        let height = buffer.metrics().line_height;
        let scroll = buffer.scroll();
        // Account for extra visual rows as they become known, without
        // laying out unseen paragraphs or walking the document every frame.
        let revision = t.history.revision;
        let reuse = old.height == height
            && old.visible == area.width
            && old.revision == revision
            && old.wrapped == wrap;
        let extra = |start: usize, end: usize| {
            buffer.lines[start..end]
                .iter()
                .filter(|line| line.measured_rows() > 0)
                .map(|line| line.measured_height(height) / height - 1.)
                .sum::<f32>()
        };
        let extra_before = if !wrap {
            0.
        } else if !reuse || old.line > buffer.lines.len() {
            extra(0, scroll.line)
        } else if old.line <= scroll.line {
            old.extra_before + extra(old.line, scroll.line)
        } else {
            old.extra_before - extra(scroll.line, old.line)
        };
        let mut rows = buffer.lines.len() as f32 + extra_before;
        let mut width = 0f32;
        let mut prev = None;
        // Only measure shaped lines. Offscreen logical lines start at one row.
        for run in buffer.layout_runs() {
            if prev != Some(run.line_i) {
                rows += buffer.lines[run.line_i].measured_height(height) / height - 1.;
                prev = Some(run.line_i);
            }
            if !wrap {
                width = width.max(run.line_w + 2.);
            }
        }
        let page = area.height / height;
        let top = (scroll.line as f32 + extra_before + scroll.vertical / height).max(0.);
        if !wrap && reuse {
            width = width.max(old.width);
        }
        Self {
            revision,
            line: scroll.line,
            extra_before,
            wrapped: wrap,
            max_steps: if wrap {
                let reserved = t
                    .rich
                    .as_ref()
                    .map_or(0, |r| r.positions.len() * usize::from(PICTURE_ROWS));
                (t.chars + buffer.lines.len() + reserved) as f32
            } else {
                rows
            },
            top,
            rows: rows.max(top + page),
            page,
            height,
            width,
            visible: area.width,
        }
    }
}
#[derive(Clone, Copy)]
struct Rail {
    track: Rectangle,
    thumb: Rectangle,
    range: f32,
    vertical: bool,
}
impl Rail {
    fn new(b: Rectangle, vertical: bool, length: f32, page: f32, offset: f32) -> Option<Self> {
        let range = length - page;
        if range < 0.01 || page <= 0. {
            return None;
        }
        let track = if vertical {
            Rectangle {
                x: b.x + b.width - RAIL,
                y: b.y + 3.,
                width: RAIL,
                height: b.height - RAIL - 3.,
            }
        } else {
            Rectangle {
                x: b.x + 3.,
                y: b.y + b.height - RAIL,
                width: b.width - RAIL - 3.,
                height: RAIL,
            }
        };
        let extent = if vertical { track.height } else { track.width };
        if extent < 8. {
            return None;
        }
        let size = (extent * page / length).max(30.).min(extent - 1.);
        let shift = (extent - size) * (offset / range).clamp(0., 1.);
        let thumb = if vertical {
            Rectangle {
                y: track.y + shift,
                height: size,
                ..track
            }
        } else {
            Rectangle {
                x: track.x + shift,
                width: size,
                ..track
            }
        };
        Some(Self {
            track,
            thumb,
            range,
            vertical,
        })
    }
    fn axis(&self, p: Point) -> f32 {
        if self.vertical { p.y } else { p.x }
    }
    fn position(&self, p: Point, grab: f32) -> f32 {
        let travel = if self.vertical {
            self.track.height - self.thumb.height
        } else {
            self.track.width - self.thumb.width
        };
        ((self.axis(p) - self.axis(self.track.position()) - grab) / travel).clamp(0., 1.)
            * self.range
    }
}

/// A fresh wheel tick starts immediately. Settle each notch in at most a few
/// redraws without queuing input behind a reversal, click, or tab switch.
#[derive(Default)]
struct Wheel {
    pending: f32,
}
impl Wheel {
    fn push(&mut self, delta: f32) {
        if self.pending.signum() != delta.signum() {
            self.pending = 0.;
        }
        self.pending += delta;
    }
    fn take(&mut self) -> i32 {
        let amount = self.pending.trunc();
        let step = (amount.abs() * 0.4).ceil() * amount.signum();
        self.pending -= step;
        step as i32
    }
}
#[test]
fn wheel_drains_exactly_and_cancels_reverse_tail() {
    let mut w = Wheel::default();
    w.push(4.);
    assert_eq!(w.take(), 2);
    assert_eq!(w.take(), 1);
    assert_eq!(w.take(), 1);
    assert_eq!(w.take(), 0);
    w.push(-8.);
    assert!(w.take() < 0);
    w.push(1.);
    assert_eq!(w.take(), 1);
    assert_eq!(w.take(), 0);
}

struct Auto {
    origin: Point,
    held: bool,
    moved: bool,
    last: Instant,
    fraction: f32,
}
pub(super) struct State {
    pub id: u64,
    pub alt: bool,
    pub collapsed: bool,
    pub(super) picture_hits: std::cell::RefCell<super::pictures::Hits>,
    pub(super) last_layout: std::cell::RefCell<Option<LayoutStamp>>,
    pub x: Cell<f32>,
    pub(super) metrics: Cell<Metrics>,
    caret: Cell<Option<ed::Position>>,
    drag: Option<(bool, f32)>,
    auto: Option<Auto>,
    hover: bool,
    pub(super) highlights: std::cell::RefCell<super::highlights::Matches>,
    wheel: Wheel,
}

impl State {
    pub fn new(id: u64) -> Self {
        Self {
            id,
            alt: false,
            collapsed: false,
            picture_hits: Default::default(),
            last_layout: Default::default(),
            x: Cell::default(),
            metrics: Cell::default(),
            caret: Cell::default(),
            drag: None,
            auto: None,
            hover: false,
            highlights: Default::default(),
            wheel: Wheel::default(),
        }
    }
    pub fn observe(&self, m: Metrics, t: &Tab, e: Option<&Editor>, area: Rectangle) {
        let pos = t.display().cursor().position;
        let old = self.metrics.get();
        let saved = t
            .source_offset
            .get()
            .filter(|_| self.caret.get().is_none() || t.restore_scroll);
        let mut x = self.x.get();
        if (self.caret.replace(Some(pos)) != Some(pos)
            || old.height != m.height
            || old.visible != m.visible
            || old.wrapped != m.wrapped)
            && let Some(e) = e
            && let ed::Selection::Caret(pt) = e.selection()
        {
            x = x.clamp((pt.x - area.width.max(2.) + 2.).max(0.), pt.x.max(0.));
        }
        if let Some(offset) = saved {
            x = offset.horizontal.max(0.);
        }
        self.x.set(x.min((m.width - m.visible).max(0.)));
        if !t.restore_scroll
            && let Some(editor) = e
        {
            let scroll = editor.buffer().scroll();
            t.source_offset.set(Some(nsx_application::SourceOffset {
                line: t.original_line(scroll.line),
                vertical: scroll.vertical,
                horizontal: self.x.get(),
            }));
        }
        self.metrics.set(m);
        t.viewport.set(if m.rows > m.page {
            (m.top / (m.rows - m.page)).clamp(0., 1.)
        } else {
            0.
        });
        t.page_rows.set(m.page.max(1.));
        t.scroll_range.set((m.rows - m.page).max(0.));
    }
    fn rails(&self, b: Rectangle) -> impl Iterator<Item = Rail> {
        let m = self.metrics.get();
        [
            Rail::new(b, true, m.rows, m.page, m.top),
            Rail::new(b, false, m.width, m.visible, self.x.get()),
        ]
        .into_iter()
        .flatten()
    }
    fn hit(&self, b: Rectangle, cursor: mouse::Cursor) -> Option<Rail> {
        self.rails(b).find(|r| cursor.is_over(r.track))
    }
    pub fn interaction(&self, b: Rectangle, c: mouse::Cursor) -> mouse::Interaction {
        if self.auto.is_some() {
            mouse::Interaction::AllScroll
        } else if self.drag.is_some() {
            mouse::Interaction::Grabbing
        } else if self.hit(b, c).is_some() {
            mouse::Interaction::Pointer
        } else if c.is_over(b) {
            mouse::Interaction::Text
        } else {
            mouse::Interaction::None
        }
    }
    fn scroll(&self, dx: f32, dy: i32, shell: &mut Shell<'_, Msg>) {
        let m = self.metrics.get();
        if dy != 0 && (dy < 0 && m.top > 0. || dy > 0 && m.top + m.page < m.rows) {
            shell.publish(Msg::Edit(ed::Action::Scroll { lines: dy }));
        }
        if dx != 0. && m.width > m.visible {
            self.x
                .set((self.x.get() + dx).clamp(0., (m.width - m.visible).max(0.)));
            shell.request_redraw()
        }
    }
    pub fn input(
        &mut self,
        event: &Event,
        b: Rectangle,
        c: mouse::Cursor,
        shell: &mut Shell<'_, Msg>,
    ) -> bool {
        let hit = self.hit(b, c);
        if self.hover != hit.is_some() {
            self.hover = hit.is_some();
            shell.request_redraw();
        }
        if matches!(
            event,
            Event::Keyboard(_)
                | Event::Mouse(Mouse::ButtonPressed(_) | Mouse::CursorLeft)
                | Event::Window(window::Event::Unfocused)
        ) {
            self.wheel.pending = 0.;
        }
        match event {
            Event::Mouse(Mouse::WheelScrolled { delta }) if self.auto.is_none() && c.is_over(b) => {
                let (x, lines) = match *delta {
                    mouse::ScrollDelta::Lines { x, y } => (-x * 48., -4. * y),
                    mouse::ScrollDelta::Pixels { x, y } => {
                        (-x, -y / self.metrics.get().height.max(1.))
                    }
                };
                let m = self.metrics.get();
                if lines < 0. && m.top > 0. || lines > 0. && m.top + m.page < m.rows {
                    self.wheel.push(lines);
                } else {
                    self.wheel.pending = 0.;
                }
                let step = self.wheel.take();
                self.scroll(x, step, shell);
            }
            Event::Window(window::Event::RedrawRequested(now))
                if self.wheel.pending.abs() >= 1. =>
            {
                let step = self.wheel.take();
                self.scroll(0., step, shell);
                if self.wheel.pending.abs() >= 1. {
                    shell.request_redraw_at(*now + Duration::from_millis(12));
                }
                return false;
            }
            Event::Window(window::Event::Unfocused) | Event::Mouse(Mouse::CursorLeft) => {
                self.drag = None;
                self.auto = None;
                shell.request_redraw();
                return false;
            }
            Event::Mouse(Mouse::ButtonPressed(_) | Mouse::WheelScrolled { .. })
                if self.auto.is_some() =>
            {
                self.auto = None;
            }
            Event::Keyboard(iced::keyboard::Event::KeyPressed { key, .. })
                if self.auto.is_some() || self.drag.is_some() =>
            {
                self.auto = None;
                self.drag = None;
                shell.request_redraw();
                if *key != iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape) {
                    return false;
                }
            }
            Event::Mouse(Mouse::ButtonPressed(Button::Middle)) if c.is_over(b) => {
                self.drag = None;
                self.auto = Some(Auto {
                    origin: c.position().unwrap(),
                    held: true,
                    moved: false,
                    last: Instant::now(),
                    fraction: 0.,
                });
            }
            Event::Mouse(Mouse::ButtonReleased(Button::Middle)) if self.auto.is_some() => {
                let a = self.auto.as_mut().unwrap();
                if a.moved {
                    self.auto = None
                } else {
                    a.held = false
                }
            }
            Event::Mouse(Mouse::CursorMoved { position }) if self.auto.is_some() => {
                let a = self.auto.as_mut().unwrap();
                if a.held && a.origin.distance(*position) > 6. {
                    a.moved = true;
                }
            }
            Event::Window(window::Event::RedrawRequested(now)) if self.auto.is_some() => {
                let a = self.auto.as_mut().unwrap();
                let delta = c.position().unwrap_or(a.origin) - a.origin;
                let dt = now
                    .saturating_duration_since(a.last)
                    .as_secs_f32()
                    .min(0.06);
                a.last = *now;
                let pixels =
                    |v: f32| v.signum() * ((v.abs() - 6.).max(0.).powf(1.45) * 1.6).min(5000.) * dt;
                let lines = pixels(delta.y) / self.metrics.get().height.max(1.) + a.fraction;
                a.fraction = lines.fract();
                self.scroll(pixels(delta.x), lines.trunc() as i32, shell);
                let m = self.metrics.get();
                let can_pan = delta.x < -6. && self.x.get() > 0.
                    || delta.x > 6. && self.x.get() + m.visible < m.width;
                let can_scroll =
                    delta.y < -6. && m.top > 0. || delta.y > 6. && m.top + m.page < m.rows;
                if can_pan || can_scroll {
                    shell.request_redraw_at(*now + Duration::from_millis(16));
                }
                return false;
            }
            Event::Mouse(Mouse::ButtonPressed(Button::Left)) if hit.is_some() => {
                let rail = hit.unwrap();
                let pos = c.position().unwrap();
                let grab = if rail.thumb.contains(pos) {
                    rail.axis(pos) - rail.axis(rail.thumb.position())
                } else {
                    rail.axis(rail.thumb.center()) - rail.axis(rail.thumb.position())
                };
                self.drag = Some((rail.vertical, grab));
                self.jump(rail, pos, grab, shell);
            }
            Event::Mouse(Mouse::CursorMoved { position }) if self.drag.is_some() => {
                let (vertical, grab) = self.drag.unwrap();
                if let Some(rail) = self.rails(b).find(|r| r.vertical == vertical) {
                    self.jump(rail, *position, grab, shell);
                }
            }
            Event::Mouse(Mouse::ButtonReleased(Button::Left)) if self.drag.is_some() => {
                self.drag = None
            }
            _ => return false,
        }
        shell.request_redraw();
        shell.capture_event();
        true
    }
    fn jump(&self, rail: Rail, p: Point, grab: f32, shell: &mut Shell<'_, Msg>) {
        let target = rail.position(p, grab);
        let m = self.metrics.get();
        if rail.vertical {
            let dy = target - m.top;
            let steps = if target == 0. {
                -m.max_steps
            } else if target >= rail.range {
                m.max_steps
            } else {
                dy.round()
            };
            self.scroll(0., steps as i32, shell)
        } else {
            self.x.set(target);
        }
    }
    pub fn draw(&self, r: &mut Renderer, b: Rectangle, c: mouse::Cursor, p: Palette) {
        for rail in self.rails(b) {
            let active =
                c.is_over(rail.track) || self.drag.is_some_and(|(v, _)| v == rail.vertical);
            let pad = if active { 2. } else { 3. };
            let thumb = rail
                .thumb
                .shrink(if rail.vertical { [0., pad] } else { [pad, 0.] });
            quad(
                r,
                thumb,
                if active {
                    p.accent
                } else {
                    p.dim.scale_alpha(0.58)
                },
                5.,
            );
        }
        if let Some(a) = &self.auto {
            let dot = |r: &mut Renderer, w: f32, color: Color| {
                quad(
                    r,
                    Rectangle {
                        x: a.origin.x - w / 2.,
                        y: a.origin.y - w / 2.,
                        width: w,
                        height: w,
                    },
                    color,
                    w / 2.,
                )
            };
            dot(r, 30., p.accent);
            dot(r, 27., p.paper);
            dot(r, 5., p.accent);
            for sign in [-1., 1.] {
                for i in 0..4 {
                    let w = 1. + 2. * i as f32;
                    quad(
                        r,
                        Rectangle {
                            x: a.origin.x - w / 2.,
                            y: a.origin.y + sign * (10. - i as f32),
                            width: w,
                            height: 1.5,
                        },
                        p.accent,
                        0.,
                    );
                }
            }
        }
    }
}
