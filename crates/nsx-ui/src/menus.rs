//! Pointer routing for headings and editor popups.
use super::*;
use iced::Point;
pub const POPUP_WIDTH: f32 = 292.0;

impl Menu {
    pub fn is_heading(self) -> bool {
        matches!(
            self,
            Self::File | Self::Edit | Self::Format | Self::View | Self::Tools
        )
    }
}

#[derive(Default)]
pub struct Interaction {
    pub generation: u64,
    hovering: Option<Menu>,
    latched: bool,
    in_popup: bool,
    pub origin: Point,
    pub offset: usize,
}

impl Interaction {
    pub fn cancel_hover(&mut self) {
        self.hovering = None;
        self.generation = self.generation.wrapping_add(1);
    }
    fn dismiss_after_crossing(&self) -> Task<Msg> {
        if self.latched || self.in_popup || self.hovering.is_some() {
            return Task::none();
        }
        let generation = self.generation;
        Task::perform(
            async { tokio::time::sleep(Duration::from_millis(240)).await },
            move |()| Msg::MenuExpire(generation),
        )
    }
    pub fn position(&self, width: f32, height: f32, popup_height: f32) -> Point {
        Point::new(
            self.origin.x.clamp(4., (width - POPUP_WIDTH - 5.).max(4.)),
            self.origin
                .y
                .clamp(4., (height - popup_height - 5.).max(4.)),
        )
    }
}

impl App {
    pub fn close_menu(&mut self) {
        self.menus.cancel_hover();
        self.menus.latched = false;
        self.menus.in_popup = false;
        self.menu = None;
    }
    pub fn handle_menu(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::MenuEnter(m) => {
                if self.dragging.is_some()
                    || self.focus
                    || self.menu.is_some_and(|v| !v.is_heading())
                {
                    return Task::none();
                }
                self.menus.cancel_hover();
                self.menus.hovering = Some(m);
                if self.menu.is_some() {
                    self.menu = Some(m);
                } else {
                    // Ignore fast crossings on the way from the tabs to the editor.
                    let generation = self.menus.generation;
                    return Task::perform(
                        async { tokio::time::sleep(Duration::from_millis(170)).await },
                        move |()| Msg::MenuReady(m, generation),
                    );
                }
            }
            Msg::MenuReady(m, g)
                if self.menus.generation == g && self.menus.hovering == Some(m) =>
            {
                self.menu = Some(m);
                self.menus.latched = false;
            }
            Msg::MenuReady(..) => {}
            Msg::MenuLeave(m) => {
                if self.menus.hovering == Some(m) {
                    self.menus.cancel_hover();
                    if self.menu == Some(m) {
                        return self.menus.dismiss_after_crossing();
                    }
                }
            }
            Msg::MenuInside(inside) => {
                self.menus.in_popup = inside;
                self.menus.generation = self.menus.generation.wrapping_add(1);
                if !inside {
                    return self.menus.dismiss_after_crossing();
                }
            }
            Msg::MenuExpire(g) => {
                if g == self.menus.generation
                    && !self.menus.in_popup
                    && !self.menus.latched
                    && self.menu.is_some_and(Menu::is_heading)
                {
                    self.close_menu();
                }
            }
            Msg::Menu(Menu::Encoding) if !self.can_convert() => {
                self.tell("NoteStackX documents use UTF-8 JSON.");
            }
            Msg::Menu(m) => {
                if m == Menu::Encoding {
                    self.file_options.reset_selection();
                }
                if self.menu == Some(m) && self.menus.latched {
                    self.close_menu();
                } else {
                    self.menus.cancel_hover();
                    self.menus.latched = true;
                    self.menu = Some(m);
                }
            }
            Msg::MenuBlur => {
                self.close_menu();
                self.dragging = None;
            }
            Msg::RightClick { window, editor } => return self.context_menu(window, editor),
            _ => unreachable!("unrouted menu message"),
        }
        Task::none()
    }

    fn context_menu(&mut self, window: Point, editor: Point) -> Task<Msg> {
        if self.tab().mode == Mode::Preview {
            return Task::none();
        }
        let t = if let Some(visual) = &mut self.visual {
            &mut visual.tab
        } else {
            &mut self.tabs[self.active]
        };
        let before = t.buffer.cursor();
        t.edit(ed::Action::Click(editor));
        let pos = t.buffer.cursor().position;
        let key = |p: ed::Position| (p.line, p.column);
        if let Some(anchor) = before.selection {
            let (a, b) = (key(anchor), key(before.position));
            if (a.min(b)..a.max(b)).contains(&key(pos)) {
                t.buffer.move_to(before);
            }
        }
        let offset = (0..pos.line)
            .filter_map(|i| t.buffer.line(i))
            .map(|l| l.text.len() + 1)
            .sum::<usize>()
            + pos.column;
        self.menu = Some(Menu::Context);
        self.menus.origin = window;
        self.menus.offset = if let Some(visual) = &mut self.visual {
            visual.sync_selection(&mut self.tabs[self.active]);
            visual.raw_offset(pos)
        } else {
            offset
        };
        self.pending = true;
        Task::batch([focus_editor(), self.check_context()])
    }
    pub fn spelling_at_click(&self) -> Option<(usize, &Spelling)> {
        let at = self.menus.offset;
        self.tab()
            .spelling
            .iter()
            .enumerate()
            .find(|(_, s)| s.range.contains(&at) || s.range.end == at)
    }
}
