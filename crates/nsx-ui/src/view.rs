mod tab_strip;
use super::*;
use crate::design::*;
use iced::{
    Center, Color, Fill, Length,
    mouse::Interaction as Mouse,
    widget::{button, column, container, mouse_area, opaque, row, scrollable, space, stack, text},
};

impl App {
    pub fn view(&self) -> Element<'_, Msg> {
        let p = app_palette(self.prefs.dark, self.prefs.app_color, self.prefs.accent);
        if let Some(pdf) = &self.desktop.pdf
            && self.prompt.is_none()
        {
            return self.pdf_view(p, pdf);
        }
        let mut layout = column![self.titlebar(p)].width(Fill).height(Fill);
        if let Some(preview) = &self.desktop.preview
            && self.prompt.is_none()
        {
            return self.print_view(p, preview);
        }
        if !self.focus {
            layout = layout.push(self.menubar(p)).push(line(p));
            if self.tab().rich.is_some() {
                layout = layout.push(self.rich_toolbar(p)).push(line(p));
            } else if self.tab().language == "md" && self.workspace.companion.is_none() {
                layout = layout.push(self.formatbar(p)).push(line(p));
            }
        }
        if let Some(bar) = self.format_bar(p) {
            layout = layout.push(bar).push(line(p));
        }
        if let Some(Panel::Find | Panel::Go) = self.panel {
            layout = layout.push(self.search_panel(p)).push(line(p));
        }
        let sidebar = matches!(
            self.panel,
            Some(Panel::Settings | Panel::Spelling | Panel::Files)
        );
        let document = stack![self.editor(p), Element::new(zoom::Gestures)];
        let document = self.with_pictures(p, document.into());
        let mut body = row![document].height(Fill);
        if sidebar {
            body = body
                .push(
                    container(space())
                        .height(Fill)
                        .width(1)
                        .style(move |_| surface(p.line, 0.)),
                )
                .push(self.side_panel(p));
        }
        layout = layout.push(body);
        if !self.focus {
            layout = layout.push(line(p)).push(self.status(p));
        }
        let base = container(layout).style(move |_| surface(p.paper, 0.));
        let mut layers = stack![base, resize_edges()];
        if let Some(menu) = self.menu {
            // The File through Tools row stays live while its popup is open.
            let blocker = opaque(
                mouse_area(space().width(Fill).height(Fill))
                    .on_press(Msg::Dismiss)
                    .on_right_press(Msg::Dismiss),
            );
            let top = if menu.is_heading() { 81 } else { 0 };
            layers = layers
                .push(
                    column![space().height(top), blocker]
                        .width(Fill)
                        .height(Fill),
                )
                .push(self.menu_view(menu, p));
        }
        if let Some(palette) = &self.palette {
            layers = layers.push(self.command_overlay(p, palette));
        }
        if let Some(prompt) = &self.prompt {
            layers = layers.push(opaque(
                container(self.prompt_view(prompt, p))
                    .center(Fill)
                    .style(|_| surface(Color::BLACK.scale_alpha(0.25), 0.)),
            ));
        }
        layers.into()
    }
    fn hint(&self, name: &str, key: &str) -> String {
        format!("{}   {}", name, self.binding_label(key))
    }
    fn titlebar(&self, p: Palette) -> El<'_> {
        let brand = mouse_area(
            container(
                row![
                    logo(28.),
                    text("NoteStackX").font(strong()).color(p.ink).size(14)
                ]
                .spacing(6)
                .align_y(Center),
            )
            .height(44)
            .center_y(44)
            .padding([0, 13]),
        )
        .on_press(Msg::Win(Win::Drag))
        .on_double_click(Msg::Win(Win::Max));
        let titles = self.tab_strip(p);
        let drag = mouse_area(container(space()).width(Fill).height(44))
            .on_press(Msg::Win(Win::Drag))
            .on_double_click(Msg::Win(Win::Max));
        let controls = row![
            window_button(p, "min", Win::Min),
            window_button(p, "max", Win::Max),
            button(
                container(icon("close", p.ink, 16.))
                    .center_x(44)
                    .center_y(42)
            )
            .on_press(Msg::Quit)
            .padding(0)
            .style(move |_, s| button::Style {
                background: Some(
                    if s == button::Status::Hovered {
                        p.danger
                    } else {
                        Color::TRANSPARENT
                    }
                    .into()
                ),
                ..Default::default()
            })
        ];
        let mut bar = row![
            brand,
            titles,
            tool(
                p,
                "plus",
                self.hint("New tab", "Ctrl+T"),
                Msg::New(false),
                false
            ),
            tool(
                p,
                "down",
                "All tabs",
                Msg::Menu(Menu::Tabs),
                self.menu == Some(Menu::Tabs)
            ),
            drag
        ]
        .align_y(Center)
        .spacing(3);
        if self.focus {
            bar = bar.push(tool(
                p,
                "focus",
                self.hint("Exit focus", "F11"),
                Msg::Focus,
                true,
            ));
        }
        container(bar.push(controls))
            .width(Fill)
            .height(44)
            .style(move |_| surface(p.title, 0.))
            .into()
    }
    fn menubar(&self, p: Palette) -> El<'_> {
        let mut bar = row![].spacing(2).align_y(Center);
        for (s, m) in [
            ("File", Menu::File),
            ("Edit", Menu::Edit),
            ("Format", Menu::Format),
            ("View", Menu::View),
            ("Tools", Menu::Tools),
        ] {
            bar = bar.push(
                mouse_area(pill(p, s, Msg::Menu(m), self.menu == Some(m)))
                    .on_enter(Msg::MenuEnter(m))
                    .on_exit(Msg::MenuLeave(m)),
            );
        }
        bar = bar.push(gap());
        if self.width >= 875. {
            bar = bar
                .push(tool(
                    p,
                    "outline",
                    self.hint("Outline", "@outline"),
                    Msg::Outline,
                    false,
                ))
                .push(tool(
                    p,
                    "compare",
                    self.hint("Side by side", "@compare"),
                    Msg::Compare,
                    self.workspace.companion.is_some(),
                ))
                .push(separator(p));
        }
        bar = bar.push(tool(
            p,
            "command",
            self.hint("Commands", "@commands"),
            Msg::Commands,
            self.palette.is_some(),
        ));
        if self.private {
            bar = bar.push(label("Private  ", 12, p.accent));
        }
        bar = bar
            .push(tool(
                p,
                "open",
                self.hint("Open", "Ctrl+O"),
                Msg::Open,
                false,
            ))
            .push(tool(
                p,
                "save",
                self.hint("Save", "Ctrl+S"),
                Msg::Save(false),
                false,
            ))
            .push(separator(p))
            .push(tool(
                p,
                "undo",
                self.hint("Undo", "Ctrl+Z"),
                Msg::Undo(false),
                false,
            ))
            .push(tool(
                p,
                "redo",
                self.hint("Redo", "Ctrl+Y"),
                Msg::Undo(true),
                false,
            ))
            .push(separator(p))
            .push(tool(
                p,
                "find",
                self.hint("Find and replace", "Ctrl+F"),
                Msg::Panel(Panel::Find),
                self.panel == Some(Panel::Find),
            ))
            .push(tool(
                p,
                "spell",
                if self.panel == Some(Panel::Spelling) {
                    "Hide spelling".into()
                } else {
                    self.hint("Check spelling", "F7")
                },
                Msg::Panel(Panel::Spelling),
                self.panel == Some(Panel::Spelling),
            ))
            .push(tool(
                p,
                if self.prefs.dark { "sun" } else { "moon" },
                "Toggle theme",
                Msg::Dark,
                false,
            ))
            .push(tool(
                p,
                "settings",
                self.hint(
                    if self.panel == Some(Panel::Settings) {
                        "Hide settings"
                    } else {
                        "Settings"
                    },
                    "Ctrl+,",
                ),
                Msg::Panel(Panel::Settings),
                self.panel == Some(Panel::Settings),
            ));
        container(bar)
            .width(Fill)
            .center_y(40)
            .padding([0, 10])
            .style(move |_| surface(p.paper, 0.))
            .into()
    }
    fn formatbar(&self, p: Palette) -> El<'_> {
        if self.visual.is_some() && self.selected_picture().is_some() {
            return container(
                row![
                    icon("image", p.accent, 17.),
                    label("Markdown picture", 14, p.ink),
                    gap(),
                    pill(p, "Done", Msg::Rich(rich::Action::DeselectPicture), false),
                    action(
                        p,
                        "Remove reference",
                        Msg::Rich(rich::Action::RemoveSelected),
                        true
                    )
                ]
                .spacing(9)
                .align_y(Center),
            )
            .width(Fill)
            .center_y(40)
            .padding([0, 12])
            .style(move |_| surface(p.bg, 0.))
            .into();
        }
        let active = |action| self.visual.as_ref().is_some_and(|v| v.active(action));
        let mut bar = row![
            pill(
                p,
                "H1",
                Msg::Format(Format::Heading(1)),
                active(Format::Heading(1))
            ),
            pill(
                p,
                "H2",
                Msg::Format(Format::Heading(2)),
                active(Format::Heading(2))
            ),
            separator(p)
        ]
        .spacing(3)
        .align_y(Center);
        for (name, hint, action) in [
            ("bold", "Bold   Ctrl+B", Format::Bold),
            ("italic", "Italic   Ctrl+I", Format::Italic),
            ("strike", "Strikethrough", Format::Strike),
            ("list", "Bullet list", Format::Bullet),
            ("task", "Task", Format::Task),
            ("quote", "Block quote", Format::Quote),
            ("code", "Inline code", Format::Code),
            ("link", "Link   Ctrl+K", Format::Link),
        ] {
            if self.width < 830.
                && matches!(
                    action,
                    Format::Task | Format::Quote | Format::Code | Format::Link
                )
            {
                continue;
            }
            bar = bar.push(tool(
                p,
                name,
                hint.split_once("   ")
                    .map_or_else(|| hint.to_string(), |(title, key)| self.hint(title, key)),
                Msg::Format(action),
                active(action),
            ));
        }
        bar = bar
            .push(tool(
                p,
                "image",
                "Insert picture",
                Msg::Picture(insert_picture::Action::Pick),
                false,
            ))
            .push(gap());
        if self.tab().mode == Mode::Split {
            bar = bar.push(tool(
                p,
                "sync",
                "Link preview scrolling",
                Msg::SyncScroll,
                self.prefs.sync_scroll,
            ));
        }
        for (s, m, hint, key) in [
            ("Source", Mode::Source, "Show Markdown syntax", "@source"),
            ("Split", Mode::Split, "Show source and preview", "@split"),
            (
                "Reading Mode",
                Mode::Preview,
                "Read without editing",
                "@preview",
            ),
        ] {
            let selected = self.tab().mode == m && self.visual.is_none();
            let hint = if selected {
                self.hint("Return to formatted editing", "@visual")
            } else {
                self.hint(hint, key)
            };
            bar = bar.push(hinted(p, pill(p, s, Msg::Mode(m), selected), hint));
        }
        container(bar)
            .width(Fill)
            .center_y(40)
            .padding([0, 10])
            .style(move |_| surface(p.bg, 0.))
            .into()
    }
    fn source<'a>(&'a self, t: &'a Tab, p: Palette, active: bool) -> El<'a> {
        let sz = self.prefs.font_size as f32;
        let visual = self.visual.as_ref().filter(|v| std::ptr::eq(&v.tab, t));
        let markdown = visual.map(|_| markdown_style::style(self.prefs.dark));
        let editor = ed::TextEditor::new(t.display())
            .id(if active { "document" } else { "companion" })
            .size(sz)
            .line_height(if visual.is_some() { text::LineHeight::default() } else { text::LineHeight::Relative(1.5) })
            .font(
                if let Some(style) = markdown {
                    style.font
                } else if t.rich.is_none() && (t.language != "txt" || self.prefs.mono) {
                    mono()
                } else {
                    ui_font()
                },
            )
            .wrapping(if self.prefs.wrap || t.rich.is_some() {
                text::Wrapping::WordOrGlyph
            } else {
                text::Wrapping::None
            })
            .placeholder(if t.rich.as_ref().is_some_and(|r|!r.positions.is_empty()){""} else {"Start typing…"})
            .padding(surface::padding(visual.is_some()))
            .height(Fill)
            .on_action(Msg::Edit)
            .key_binding(move |event| {
                if !active
                    || self.prompt.is_some()
                    || self.palette.is_some()
                    || self.shortcut(event.key.as_ref(), event.modifiers).is_some()
                {
                    return None;
                }
                if matches!(event.status, ed::Status::Focused { .. }) && (t.language=="md" || t.rich.is_some())
                    && matches!(event.key.as_ref(),keyboard::Key::Character(c) if c.eq_ignore_ascii_case("v"))
                    && event.modifiers.command() && !event.modifiers.shift() && !event.modifiers.alt() {
                    return Some(ed::Binding::Custom(Msg::Paste));
                }
                if event.key == keyboard::Key::Named(keyboard::key::Named::Tab)
                    && matches!(event.status, ed::Status::Focused { .. })
                {
                    return Some(ed::Binding::Custom(Msg::Edit(ed::Action::Edit(
                        if event.modifiers.shift() {
                            ed::Edit::Unindent
                        } else {
                            ed::Edit::Indent
                        },
                    ))));
                }
                ed::Binding::from_key_press(event)
            })
            .style(move |_, _| ed::Style {
                background: Color::TRANSPARENT.into(),
                border: Default::default(),
                placeholder: p.dim.scale_alpha(0.65),
                value: p.ink,
                selection: p.accent.scale_alpha(0.22),
            });
        let lang = t.highlight_language();
        let editor = editor.highlight_with::<syntax::Syntax>(
            syntax::Settings {
                id: t.id,
                token: lang.to_owned(),
                rich: t.rich.clone(),
                headings: t.headings.clone(),
                blocks: visual.map(|v| v.decorations.clone()),
                markdown_size: visual.map(|_| self.prefs.font_size),
                dark: self.prefs.dark,
            },
            syntax::format,
        );
        Element::new(surface::Source::new(
            editor,
            visual,
            t,
            &self.prefs,
            p,
            sz,
            (self.panel == Some(Panel::Find)).then_some(&self.search),
        ))
    }
    fn comparison_pane<'a>(&'a self, t: &'a Tab, p: Palette, active: bool) -> El<'a> {
        let id = t.id;
        let ink = if active { p.accent } else { p.dim };
        let name = if self.workspace.disk_copy == Some(id) && t.file.is_none() {
            format!("Disk copy · {}", t.title())
        } else {
            t.title()
        };
        let title = mouse_area(
            container(
                row![
                    icon("file", ink, 14.),
                    container(
                        text(name)
                            .font(strong())
                            .size(13)
                            .color(ink)
                            .width(Fill)
                            .wrapping(text::Wrapping::None)
                    )
                    .width(Fill)
                    .clip(true),
                    label(
                        if t.rich.is_some() {
                            "Rich text"
                        } else {
                            lang_name(&t.language)
                        },
                        12,
                        p.dim
                    ),
                    tool(p, "close", "End side by side", Msg::Compare, false)
                ]
                .spacing(8)
                .align_y(Center),
            )
            .clip(true)
            .padding([0, 12])
            .center_y(36)
            .style(move |_| surface(if active { p.tint } else { p.bg }, 0.)),
        )
        .on_press(Msg::ActivatePane(id))
        .interaction(Mouse::Pointer);
        column![
            title,
            line(p),
            self.source(t, p, active)
                .map(move |msg| Msg::Pane(id, Box::new(msg)))
        ]
        .width(Fill)
        .height(Fill)
        .into()
    }
    fn editor(&self, p: Palette) -> El<'_> {
        let t = self.tab();
        let mut panes = row![].height(Fill).width(Fill);
        if let Some(i) = self.workspace.companion.and_then(|id| self.index(id)) {
            let a = self.comparison_pane(t, p, true);
            let b = self.comparison_pane(&self.tabs[i], p, false);
            let (left, right) = if self.workspace.other_left {
                (b, a)
            } else {
                (a, b)
            };
            return row![
                left,
                container(space())
                    .width(1)
                    .height(Fill)
                    .style(move |_| surface(p.edge, 0.)),
                right
            ]
            .height(Fill)
            .width(Fill)
            .into();
        }
        if let Some(visual) = &self.visual {
            return self.source(&visual.tab, p, true);
        }
        if let Some(view) = self.format_view(p) {
            return view;
        }
        if t.mode != Mode::Preview {
            panes = panes.push(self.source(t, p, true));
        }
        if t.mode == Mode::Split {
            panes = panes.push(
                container(space())
                    .width(1)
                    .height(Fill)
                    .style(move |_| surface(p.line, 0.)),
            );
        }
        if t.mode != Mode::Source {
            let style = markdown_style::settings(self.prefs.font_size, self.prefs.dark);
            let preview =
                iced::widget::markdown::view_with(&t.preview, style, &rich::LocalPictures(t));
            panes = panes.push(
                scrollable(
                    container(preview)
                        .width(Fill)
                        .padding(markdown_style::PADDING)
                        .style(move |_| iced::widget::container::Style {
                            text_color: Some(p.ink),
                            ..Default::default()
                        }),
                )
                .auto_scroll(true)
                .id("reading-pane")
                .on_scroll(move |v| {
                    Msg::PreviewOffset(t.id, v.relative_offset().y, v.absolute_offset().y)
                })
                .style(move |theme, status| scroll(p, theme, status))
                .height(Fill)
                .width(Fill),
            );
        }
        panes.into()
    }
    fn status(&self, p: Palette) -> El<'_> {
        let t = self.tab();
        let display = self.visual.as_ref().map_or(t, |v| &v.tab);
        let pos = display.buffer.cursor().position;
        let col = display
            .with_line(pos.line, |line| {
                line[..line.floor_char_boundary(pos.column.min(line.len()))]
                    .chars()
                    .count()
            })
            .unwrap_or_default();
        let mut bar = row![
            label(format!("Ln {}, Col {}", pos.line + 1, col + 1), 12, p.dim),
            separator(p),
            label(
                format!("{} words   {} chars", display.words, display.chars),
                12,
                p.dim
            ),
        ]
        .spacing(if self.width < 860. { 5 } else { 10 })
        .align_y(Center);
        // Allocate the remaining space to transient messages. Long notices
        // must never push the file controls off the right edge.
        let mut feedback = row![gap()].align_y(Center);
        if !t.extra.is_empty() {
            feedback = feedback.push(pill(
                p,
                format!("{} cursors", t.extra.len() + 1),
                Msg::EditorTool(crate::editor_tools::Action::Single),
                true,
            ));
        } else if let Some(warning) = self.disk_warning() {
            feedback = feedback.push(pill(p, warning, Msg::Panel(Panel::Files), true));
        } else if let Some((_, s)) = &self.notice {
            feedback = feedback.push(
                iced::widget::tooltip(
                    text(s)
                        .color(p.accent)
                        .size(12)
                        .wrapping(text::Wrapping::None),
                    container(text(s).color(p.ink).size(13))
                        .max_width(380)
                        .padding([6, 10])
                        .style(move |_| card(p)),
                    iced::widget::tooltip::Position::Top,
                )
                .delay(Duration::from_millis(420))
                .gap(8),
            );
        } else if self.saving.is_some() {
            feedback = feedback.push(label("Saving…", 12, p.accent));
        } else if !t.spelling.is_empty() {
            feedback = feedback.push(pill(
                p,
                format!("{} spelling", t.spelling.len()),
                Msg::Panel(Panel::Spelling),
                true,
            ));
        } else if t.history.dirty() {
            feedback = feedback.push(label(
                if self.recovery_error {
                    "Recovery failed"
                } else if self.private {
                    "Unsaved"
                } else if self.pending || self.persisting {
                    "Editing…"
                } else {
                    "Draft saved"
                },
                12,
                if self.recovery_error {
                    p.danger
                } else if !self.private && !self.pending && !self.persisting {
                    p.good
                } else {
                    p.accent
                },
            ));
        }
        bar = bar.push(container(feedback).width(Fill).clip(true));
        let encoding = t.file.as_ref().map_or("UTF-8", |f| &f.encoding);
        let crlf = t.rich.is_none() && t.file.as_ref().map_or(cfg!(windows), |f| f.crlf);
        bar = bar
            .push(if t.rich.is_some() {
                label("Rich text", 12, p.dim)
            } else {
                pill(p, lang_name(&t.language), Msg::Menu(Menu::Language), false)
            })
            .push(separator(p))
            .push(if self.can_convert() {
                let ending = if crlf { "CRLF" } else { "LF" };
                let active = self.menu == Some(Menu::Encoding);
                button(
                    row![
                        label(
                            format!("{encoding}  ·  {ending}"),
                            12,
                            if active { p.accent } else { p.ink }
                        ),
                        icon("up", p.dim, 12.)
                    ]
                    .spacing(6)
                    .align_y(Center),
                )
                .on_press(Msg::Menu(Menu::Encoding))
                .padding([5, 7])
                .style(move |_, s| base(p, s, active))
                .into()
            } else {
                label("UTF-8 JSON", 12, p.dim)
            })
            .push(separator(p))
            .push(pill(
                p,
                format!("{}%", self.prefs.font_size as u32 * 100 / 16),
                Msg::Zoom(0),
                false,
            ));
        container(bar)
            .padding([0, 14])
            .center_y(31)
            .width(Fill)
            .style(move |_| surface(p.bg, 0.))
            .into()
    }
}

fn window_button<'a>(p: Palette, name: &str, a: Win) -> El<'a> {
    button(container(icon(name, p.ink, 15.)).center_x(44).center_y(42))
        .padding(0)
        .on_press(Msg::Win(a))
        .style(move |_, s| base(p, s, false))
        .into()
}
fn edge<'a>(dir: window::Direction, w: Length, h: Length, cursor: Mouse) -> El<'a> {
    mouse_area(space().width(w).height(h))
        .interaction(cursor)
        .on_press(Msg::Win(Win::Resize(dir)))
        .into()
}
fn resize_edges<'a>() -> El<'a> {
    use window::Direction::*;
    let sz = Length::Fixed(RESIZE_EDGE);
    let v = Mouse::ResizingVertically;
    let h = Mouse::ResizingHorizontally;
    let a = Mouse::ResizingDiagonallyDown;
    let b = Mouse::ResizingDiagonallyUp;
    column![
        row![
            edge(NorthWest, 10.into(), sz, a),
            edge(North, Fill, sz, v),
            edge(NorthEast, 10.into(), sz, b)
        ],
        row![edge(West, sz, Fill, h), gap(), edge(East, sz, Fill, h)].height(Fill),
        row![
            edge(SouthWest, 10.into(), sz, b),
            edge(South, Fill, sz, v),
            edge(SouthEast, 10.into(), sz, a)
        ]
    ]
    .into()
}
