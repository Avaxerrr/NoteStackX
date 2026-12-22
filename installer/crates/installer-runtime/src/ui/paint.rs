//! GDI drawing for the setup window, including the app's icon from its PE resources.
use super::*;

#[derive(Clone, Copy)]
pub(super) struct Palette {
    pub dark: bool,
    pub ink: u32,
    pub input: u32,
    bg: u32,
    dim: u32,
    panel: u32,
    edge: u32,
    button: u32,
    accent: u32,
    accent_ink: u32,
}
impl Palette {
    pub fn new(accent: u32) -> Self {
        let dark = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
            .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
            .and_then(|k| k.get_value::<u32, _>("AppsUseLightTheme"))
            .unwrap_or(0)
            == 0;
        let [ink, input, bg, dim, panel, edge, button] = if dark {
            [
                0xf2f2fa, 0x141620, 0x1e202b, 0xb9bccf, 0x191b25, 0x414353, 0x30323f,
            ]
        } else {
            [
                0x202437, 0xffffff, 0xf7f8fc, 0x555d75, 0xedeff7, 0xc5cada, 0xffffff,
            ]
        };
        let accent_ink = if ((accent >> 16) * 3 + (accent >> 8 & 255) * 6 + (accent & 255)) > 1400 {
            0x1d1539
        } else {
            0xffffff
        };
        Self {
            dark,
            ink,
            input,
            bg,
            dim,
            panel,
            edge,
            button,
            accent,
            accent_ink,
        }
    }
}
pub(super) fn rgb(n: u32) -> u32 {
    n.swap_bytes() >> 8
}
pub(super) fn font(height: i32, weight: i32) -> HFONT {
    // SAFETY: the returned GDI object is deleted after deselection.
    unsafe {
        CreateFontW(
            -height,
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            1,
            0,
            0,
            CLEARTYPE_QUALITY as u32,
            0,
            wide("Segoe UI").as_ptr(),
        )
    }
}
fn mix(a: u32, b: u32, t: f32) -> u32 {
    let t = t.clamp(0., 1.);
    let mut c = 0;
    for shift in [0, 8, 16] {
        let from = ((a >> shift) & 255) as f32;
        let to = ((b >> shift) & 255) as f32;
        c |= ((from + (to - from) * t) as u32) << shift;
    }
    c
}
fn banner(w: i32, h: i32, accent: u32) -> Vec<u32> {
    let mut pixels = Vec::with_capacity((w * h) as usize);
    for y in 0..h {
        let v = y as f32 / h as f32;
        for x in 0..w {
            let u = x as f32 / w as f32;
            let mut c = mix(0x25243c, accent, 0.23 * u * u);
            if u > 0.43 {
                let z = 5. * u + v * 0.77 + (v * 4. + u * 6.).sin() * 0.065;
                for (edge, col, t) in [
                    (3.38, accent, 0.23),
                    (3.67, accent, 0.55),
                    (3.98, 0x534396, 0.75),
                    (4.38, 0x353461, 0.76),
                    (4.78, 0x52bbae, 0.55),
                    (5.25, 0x272644, 0.91),
                ] {
                    c = mix(
                        c,
                        col,
                        ((z - edge) * 120. + 0.4).clamp(0., 1.)
                            * t
                            * ((u - 0.47) * 3.).clamp(0., 1.),
                    );
                }
                if (z - 3.2).abs() < 0.005 || (z - 4.78).abs() < 0.005 {
                    c = mix(c, 0xffffff, 0.18);
                }
                if ((0.62..0.75).contains(&u) && v < 0.52 || u > 0.91 && v > 0.6)
                    && (u * 50.).fract() < 0.12
                    && (v * 10.).fract() < 0.12
                {
                    c = mix(c, 0xffffff, 0.23);
                }
            }
            pixels.push(c)
        }
    }
    pixels
}

struct Canvas<'a>(&'a Model, HDC);
impl Canvas<'_> {
    fn rect(&self, [x, y, w, h]: [i32; 4]) -> RECT {
        let px = |n| self.0.px(n);
        RECT {
            left: px(x),
            top: px(y),
            right: px(x + w),
            bottom: px(y + h),
        }
    }
    fn fill(&self, area: [i32; 4], color: u32, radius: i32) {
        let r = self.rect(area);
        let n = self.0.px(radius * 2);
        // SAFETY: temporary regions and brushes are never retained by the DC.
        unsafe {
            let brush = CreateSolidBrush(rgb(color));
            if radius == 0 {
                FillRect(self.1, &r, brush);
            } else {
                let region = CreateRoundRectRgn(r.left, r.top, r.right + 1, r.bottom + 1, n, n);
                FillRgn(self.1, region, brush);
                DeleteObject(region);
            }
            DeleteObject(brush);
        }
    }
    fn text(&self, area: [i32; 4], s: &str, size: i32, weight: i32, color: u32, center: bool) {
        let mut r = self.rect(area);
        let align = if center { DT_CENTER } else { DT_LEFT };
        // SAFETY: DrawTextW borrows UTF-16 and the stack rectangle synchronously.
        unsafe {
            let f = font(self.0.px(size), weight);
            let old = SelectObject(self.1, f);
            SetBkMode(self.1, TRANSPARENT as i32);
            SetTextColor(self.1, rgb(color));
            DrawTextW(
                self.1,
                wide(s).as_ptr(),
                -1,
                &mut r,
                align | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
            );
            SelectObject(self.1, old);
            DeleteObject(f);
        }
    }
    fn header(&self) {
        let m = self.0;
        let (w, h) = (m.px(WIDTH), m.px(HEADER));
        let pixels = banner(w, h, m.palette.accent);
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        // SAFETY: one 32-bit pixel per top-down DIB cell. The icon is shared.
        unsafe {
            SetDIBitsToDevice(
                self.1,
                0,
                0,
                w as u32,
                h as u32,
                0,
                0,
                0,
                h as u32,
                pixels.as_ptr().cast(),
                &info,
                DIB_RGB_COLORS,
            );
            DrawIconEx(
                self.1,
                m.px(WIDTH - 133),
                m.px((HEADER - 68) / 2),
                m.icon,
                m.px(68),
                m.px(68),
                0,
                null_mut(),
                DI_NORMAL,
            );
        }
        let verb = match (m.page.get(), m.action) {
            (Page::Types, _) => "File associations".to_owned(),
            (Page::Done, Action::Uninstall) => format!("{} removed", m.label),
            (Page::Done, _) => format!("{} is ready", m.label),
            (Page::Working, Action::Uninstall) => format!("Removing {}", m.label),
            (Page::Working, _) => format!("Installing {}", m.label),
            (_, Action::Uninstall) => format!("Uninstall {}", m.label),
            (_, Action::Repair) => format!("Repair {}", m.label),
            (_, Action::Upgrade) => format!("Upgrade {}", m.label),
            _ => format!("Install {}", m.label),
        };
        self.text([PAD, 22, 425, 36], &verb, 25, 600, 0xf6f5ff, false);
        self.text(
            [PAD + 1, 61, 425, 22],
            &if m.page.get() == Page::Types {
                "Select a group or expand it to choose individual types.".into()
            } else {
                format!("Version {}   •   Windows x64   •   {} MB", m.version, m.mb)
            },
            SMALL_FONT,
            400,
            0xdad7ef,
            false,
        );
    }
    fn content(&self) {
        let m = self.0;
        let p = m.palette;
        self.fill([0, HEADER, WIDTH, FOOTER - HEADER], p.bg, 0);
        self.fill([0, FOOTER, WIDTH, HEIGHT - FOOTER], p.panel, 0);
        self.fill([0, FOOTER, WIDTH, 1], p.edge, 0);
        self.text(
            [PAD, FOOTER, 295, HEIGHT - FOOTER],
            if m.page.get() == Page::Types {
                "For the “Open with” menu"
            } else {
                "Current user only"
            },
            SMALL_FONT,
            400,
            p.dim,
            false,
        );
        match m.page.get() {
            Page::Types => {}
            Page::Options if m.removing() => {
                self.text(
                    [PAD, 174, INNER, 30],
                    "Remove this application?",
                    19,
                    600,
                    p.ink,
                    false,
                );
                self.text(
                    [PAD, 215, INNER, 26],
                    "Setup will remove the installed files, shortcuts and registration.",
                    BODY_FONT,
                    400,
                    p.ink,
                    false,
                );
                self.text(
                    [PAD, 244, INNER, 26],
                    "Your documents, drafts and preferences will stay on this PC.",
                    BODY_FONT,
                    400,
                    p.dim,
                    false,
                );
            }
            Page::Options => {
                self.text(
                    [PAD, 124, INNER, 22],
                    "Install location",
                    BODY_FONT,
                    600,
                    p.ink,
                    false,
                );
                self.fill(PATH_BOX, p.edge, 5);
                let [x, y, w, h] = PATH_BOX;
                self.fill([x + 1, y + 1, w - 2, h - 2], p.input, 4);
                if !m.types.extensions.is_empty() {
                    self.text(
                        [PAD + 26, 306, INNER - 26, 22],
                        "Your defaults stay the same until you confirm them in Windows.",
                        SMALL_FONT,
                        400,
                        p.dim,
                        false,
                    );
                }
            }
            Page::Working => {
                let pct = m.pct.get();
                self.text(
                    [PAD, 165, INNER, 32],
                    &m.message.borrow(),
                    19,
                    600,
                    p.ink,
                    false,
                );
                self.fill([PAD, 224, INNER, 6], p.edge, 4);
                self.fill(
                    [PAD, 224, (pct * INNER as u32 / 100).max(5) as i32, 6],
                    p.accent,
                    4,
                );
                self.text(
                    [PAD, 242, INNER - 60, 23],
                    if pct < 65 {
                        "Checking files"
                    } else {
                        "Applying changes"
                    },
                    BODY_FONT,
                    400,
                    p.dim,
                    false,
                );
                self.text(
                    [WIDTH - PAD - 50, 242, 50, 23],
                    &format!("{pct}%"),
                    BODY_FONT,
                    600,
                    p.ink,
                    true,
                );
            }
            Page::Done => {
                self.fill([PAD, 169, 24, 24], 0x65dfbb, 12);
                self.text([PAD, 168, 24, 24], "✓", 16, 700, 0x12352d, true);
                self.text(
                    [PAD + 34, 165, INNER - 34, 32],
                    if m.removing() {
                        "Uninstall complete"
                    } else {
                        "Installation complete"
                    },
                    19,
                    600,
                    p.ink,
                    false,
                );
                let text = if m.removing() {
                    "Your documents, drafts and preferences were preserved."
                } else {
                    "The application is installed for your Windows account."
                };
                self.text([PAD, 208, INNER, 24], text, BODY_FONT, 400, p.ink, false);
                if !m.removing() && m.opts.borrow().associations {
                    self.text(
                        [PAD, 233, INNER, 24],
                        "Choose your preferred file types in Windows Settings.",
                        BODY_FONT,
                        400,
                        p.dim,
                        false,
                    );
                }
            }
        }
        self.header();
    }
}
impl Model {
    pub(super) fn paint(&self, window: HWND) {
        // SAFETY: each BeginPaint is paired with EndPaint. All painting is
        // buffered and the original bitmap is restored before deletion.
        unsafe {
            let mut ps = PAINTSTRUCT::default();
            let out = BeginPaint(window, &mut ps);
            let dc = CreateCompatibleDC(out);
            let (w, h) = (self.px(WIDTH), self.px(HEIGHT));
            let bitmap = CreateCompatibleBitmap(out, w, h);
            let old = SelectObject(dc, bitmap);
            Canvas(self, dc).content();
            BitBlt(out, 0, 0, w, h, dc, 0, 0, SRCCOPY);
            SelectObject(dc, old);
            DeleteObject(bitmap);
            DeleteDC(dc);
            EndPaint(window, &ps);
        }
    }
    pub(super) fn button(&self, b: &DRAWITEMSTRUCT) {
        let id = b.CtlID as i32;
        let c = Canvas(self, b.hDC);
        let p = self.palette;
        let (w, h) = (
            (b.rcItem.right as f32 / self.scale).round() as i32,
            (b.rcItem.bottom as f32 / self.scale).round() as i32,
        );
        let text = get_text(b.hwndItem);
        c.fill(
            [0, 0, w, h],
            if matches!(id, NEXT | CANCEL) {
                p.panel
            } else {
                p.bg
            },
            0,
        );
        let focus = b.itemState & ODS_FOCUS != 0 && b.itemState & ODS_NOFOCUSRECT == 0;
        if (EXPAND..EXPAND + 4).contains(&id) {
            let i = (id - EXPAND) as usize;
            let active = self.picker.active.get() == Some(i);
            if active {
                c.fill([0, 0, w, h], p.panel, 6);
            }
            c.text([8, 0, w - 144, h], &text, BODY_FONT, 600, p.ink, false);
            let total = self.picker.groups[i].extensions.len();
            c.text(
                [w - 144, 0, 105, h],
                &format!("{} of {total}", self.picker.count(i)),
                SMALL_FONT,
                400,
                p.dim,
                true,
            );
            c.text(
                [w - 36, 0, 30, h],
                if active { "−" } else { "+" },
                18,
                400,
                p.ink,
                true,
            );
        } else if matches!(id, START | DESKTOP | TYPES | SETTINGS)
            || (GROUP..GROUP + 4).contains(&id)
            || (EXT..EXT + 20).contains(&id)
        {
            let opt = self.opts.borrow();
            let mark = match id {
                START => Some(opt.start_menu),
                DESKTOP => Some(opt.desktop),
                TYPES => Some(opt.associations),
                SETTINGS => Some(self.settings.get()),
                _ => self.picker.mark(id),
            };
            let fg = if b.itemState & ODS_DISABLED != 0 {
                p.dim
            } else {
                p.ink
            };
            let on = mark != Some(false);
            let top = (h - 18) / 2;
            c.fill([0, top, 18, 18], if on { p.accent } else { p.dim }, 4);
            if on {
                c.text(
                    [0, top - 1, 18, 18],
                    if mark.is_none() { "−" } else { "✓" },
                    BODY_FONT,
                    700,
                    p.accent_ink,
                    true,
                );
            } else {
                c.fill([1, top + 1, 16, 16], p.bg, 3);
            }
            if w > 36 {
                c.text(
                    [26, 0, w - 28, h],
                    &text,
                    if id >= EXT { SMALL_FONT } else { BODY_FONT },
                    400,
                    fg,
                    false,
                );
            }
        } else if id == DEFAULTS {
            c.text(
                [0, 0, w, h],
                &text,
                BODY_FONT,
                600,
                if p.dark { 0xc6b9ff } else { 0x5532bb },
                false,
            );
        } else {
            let primary = id == NEXT;
            let mut color = if primary { p.accent } else { p.button };
            if b.itemState & ODS_SELECTED != 0 {
                color = mix(color, p.bg, 0.22)
            }
            let fg = if b.itemState & ODS_DISABLED != 0 {
                p.dim
            } else if primary {
                p.accent_ink
            } else {
                p.ink
            };
            c.fill([0, 0, w, h], if primary { color } else { p.edge }, 6);
            c.fill([1, 1, w - 2, h - 2], color, 5);
            c.text([6, 0, w - 12, h], &text, BODY_FONT, 600, fg, true);
        }
        if focus {
            unsafe {
                DrawFocusRect(b.hDC, &c.rect([2, 2, w - 4, h - 4]));
            }
        }
    }
}
