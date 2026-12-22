//! Native, system-DPI-aware Windows setup. Controls live on one UI thread.
//! No UI handles cross into the install worker. Only WM_DRAWITEM and
//! WM_PAINT borrow OS-owned drawing contexts for the duration of a callback.
mod paint;
mod types;
use crate::{
    engine::{Action, Engine, Options, receipt},
    local::wide,
    platform,
};
use anyhow::{Result, ensure};
use paint::Palette;
use std::{
    cell::{Cell, OnceCell, RefCell},
    ptr::{null, null_mut},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
};
use types::*;
use windows_sys::Win32::{
    Foundation::*,
    Graphics::{Dwm::*, Gdi::*},
    System::LibraryLoader::GetModuleHandleW,
    UI::{Controls::*, HiDpi::GetDpiForSystem, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

const PATH: i32 = 100;
const BROWSE: i32 = 101;
const START: i32 = 102;
const DESKTOP: i32 = 103;
const TYPES: i32 = 104;
const DEFAULTS: i32 = 105;
const NEXT: i32 = 1;
const CANCEL: i32 = 2;
// Logical pixels at 96 DPI. Keep the user's Windows scaling intact.
const WIDTH: i32 = 604;
const HEIGHT: i32 = 420;
const HEADER: i32 = 108;
const FOOTER: i32 = 356;
const PAD: i32 = 26;
const INNER: i32 = WIDTH - 2 * PAD;
const PATH_BOX: [i32; 4] = [PAD, 154, 452, 34];
const BODY_FONT: i32 = 14;
const SMALL_FONT: i32 = 13;
#[derive(Clone, Copy, PartialEq)]
enum Page {
    Options,
    Types,
    Working,
    Done,
}
type Worker = thread::JoinHandle<(Engine, Result<Vec<String>>)>;
struct Model {
    engine: RefCell<Option<Engine>>,
    action: Action,
    page: Cell<Page>,
    label: String,
    version: String,
    types: installer_core::Associations,
    picker: Picker,
    selectable: bool,
    settings: Cell<bool>,
    mb: u64,
    installed: bool,
    opts: RefCell<Options>,
    palette: Palette,
    scale: f32,
    icon: HICON,
    edit_font: HFONT,
    edit_brush: HBRUSH,
    cancel: Arc<AtomicBool>,
    worker: RefCell<Option<Worker>>,
    tx: mpsc::Sender<(u32, String)>,
    rx: mpsc::Receiver<(u32, String)>,
    message: RefCell<String>,
    pct: Cell<u32>,
    success: Cell<bool>,
}
thread_local! {static UI:OnceCell<Model>=const{OnceCell::new()};}
pub fn error(text: &str) {
    // SAFETY: both strings live for the duration of the modal dialog.
    unsafe {
        MessageBoxW(
            null_mut(),
            wide(text).as_ptr(),
            wide("Setup").as_ptr(),
            MB_OK | MB_ICONERROR,
        );
    }
}
fn get_text(hwnd: HWND) -> String {
    // SAFETY: a local control with an immutable buffer size for this call.
    unsafe {
        let mut s = vec![0; GetWindowTextLengthW(hwnd).max(0) as usize + 1];
        let n = GetWindowTextW(hwnd, s.as_mut_ptr(), s.len() as i32);
        String::from_utf16_lossy(&s[..n.max(0) as usize])
    }
}

impl Model {
    fn px(&self, n: i32) -> i32 {
        (n as f32 * self.scale).round() as i32
    }
    fn removing(&self) -> bool {
        self.action == Action::Uninstall
    }
    fn control(&self, parent: HWND, id: i32, text: &str, rect: [i32; 4]) -> Result<()> {
        let [x, y, w, h] = rect.map(|n| self.px(n));
        let (class, style) = if id == PATH {
            ("EDIT", ES_AUTOHSCROLL)
        } else {
            ("BUTTON", BS_OWNERDRAW)
        };
        // SAFETY: standard Win32 child classes copy text and use numeric IDs.
        unsafe {
            let child = CreateWindowExW(
                0,
                wide(class).as_ptr(),
                wide(text).as_ptr(),
                WS_CHILD | WS_TABSTOP | style as u32,
                x,
                y,
                w,
                h,
                parent,
                id as isize as HMENU,
                GetModuleHandleW(null()),
                null(),
            );
            ensure!(!child.is_null(), "Could not create a setup control");
            SendMessageW(child, WM_SETFONT, self.edit_font as usize, 0);
        }
        Ok(())
    }
    fn create(&self, h: HWND) -> Result<()> {
        let dir = self
            .engine
            .borrow()
            .as_ref()
            .unwrap()
            .dir
            .display()
            .to_string();
        self.control(
            h,
            PATH,
            &dir,
            [PATH_BOX[0] + 10, PATH_BOX[1] + 8, PATH_BOX[2] - 20, 20],
        )?;
        self.control(h, BROWSE, "Browse…", [488, PATH_BOX[1], 90, PATH_BOX[3]])?;
        self.control(h, START, "Start menu shortcut", [PAD, 199, 270, 28])?;
        self.control(h, DESKTOP, "Desktop shortcut", [302, 199, 276, 28])?;
        self.control(
            h,
            TYPES,
            &format!("Add {} to “Open with”", self.label),
            [PAD, 239, 386, 28],
        )?;
        self.create_types(h)?;
        self.control(
            h,
            SETTINGS,
            "Open Windows Settings after setup to choose defaults",
            [PAD, 279, INNER, 28],
        )?;
        self.control(
            h,
            DEFAULTS,
            &format!("Choose defaults for {}  ↗", self.label),
            [PAD, 271, INNER, 34],
        )?;
        self.control(h, CANCEL, "Cancel", [332, FOOTER + 15, 88, 34])?;
        self.control(h, NEXT, "Install", [430, FOOTER + 15, 148, 34])?;
        self.pages(h, Page::Options);
        Ok(())
    }
    fn pages(&self, h: HWND, page: Page) {
        self.page.set(page);
        let options = page == Page::Options && !self.removing();
        let done = page == Page::Done;
        let work = page == Page::Working;
        let next = if page == Page::Types {
            "Apply".into()
        } else if done {
            if self.removing() {
                "Finish".into()
            } else {
                format!("Open {}", self.label)
            }
        } else {
            match self.action {
                Action::Uninstall => "Uninstall",
                Action::Upgrade => "Upgrade",
                Action::Repair => "Repair",
                _ => "Install",
            }
            .to_owned()
        };
        // SAFETY: controls are owned by the UI thread for the window lifetime.
        unsafe {
            for (id, visible) in [
                (PATH, options),
                (BROWSE, options),
                (START, options),
                (DESKTOP, options),
                (TYPES, options && !self.types.extensions.is_empty()),
                (SETTINGS, options && !self.types.extensions.is_empty()),
                (
                    DEFAULTS,
                    done && !self.removing() && self.opts.borrow().associations,
                ),
                (NEXT, !work),
                (CANCEL, !done || !self.removing()),
            ] {
                ShowWindow(GetDlgItem(h, id), if visible { SW_SHOW } else { SW_HIDE });
            }
            self.sync_types(h);
            for id in [PATH, BROWSE] {
                EnableWindow(GetDlgItem(h, id), (!self.installed) as i32);
            }
            SetWindowTextW(GetDlgItem(h, NEXT), wide(next).as_ptr());
            SetWindowTextW(
                GetDlgItem(h, CANCEL),
                wide(if done { "Close" } else { "Cancel" }).as_ptr(),
            );
            SetFocus(GetDlgItem(
                h,
                if work || (self.removing() && !done) {
                    CANCEL
                } else {
                    NEXT
                },
            ));
            InvalidateRect(h, null(), 0);
        }
    }
    fn start(&self, h: HWND) -> Result<()> {
        if self.page.get() == Page::Working {
            return Ok(());
        }
        if self.page.get() == Page::Done {
            if !self.removing() {
                let e = self.engine.borrow();
                let e = e.as_ref().unwrap();
                if !e.host.sandbox {
                    let exe = e.dir.join(&e.app().executable);
                    ensure!(
                        crate::engine::fingerprint(&exe)?.as_ref()
                            == e.pkg.index.entries.get(
                                e.pkg
                                    .index
                                    .config
                                    .payload
                                    .files
                                    .iter()
                                    .position(|p| p == &e.app().executable)
                                    .unwrap()
                            ),
                        "Application changed after setup"
                    );
                    std::process::Command::new(&exe)
                        .current_dir(&e.dir)
                        .spawn()?;
                }
            }
            self.close(h);
            return Ok(());
        }
        let Some(mut engine) = self.engine.borrow_mut().take() else {
            return Ok(());
        };
        engine.options = self.opts.borrow().clone();
        if !engine.options.associations {
            engine.options.selected.clear();
        }
        if !self.installed && !self.removing() {
            engine.dir = get_text(unsafe { GetDlgItem(h, PATH) }).into();
        }
        self.cancel.store(false, Ordering::Relaxed);
        self.pct.set(0);
        self.message.replace("Preparing setup".into());
        self.pages(h, Page::Working);
        let tx = self.tx.clone();
        let stop = self.cancel.clone();
        let action = self.action;
        let worker = thread::spawn(move || {
            let result = engine
                .run(action, &|pct, msg| {
                    ensure!(!stop.load(Ordering::Acquire), "Operation canceled");
                    let _ = tx.send((pct, msg.to_owned()));
                    Ok(())
                })
                .map(|v| {
                    v["warnings"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|s| s.as_str().map(str::to_owned))
                        .collect()
                });
            (engine, result)
        });
        self.worker.replace(Some(worker));
        unsafe {
            SetTimer(h, 1, 30, None);
        }
        Ok(())
    }
    fn tick(&self, h: HWND) {
        let mut changed = false;
        while let Ok((pct, msg)) = self.rx.try_recv() {
            self.pct.set(pct);
            self.message.replace(msg);
            changed = true;
        }
        if changed {
            unsafe {
                InvalidateRect(h, null(), 0);
            }
        }
        if self
            .worker
            .borrow()
            .as_ref()
            .is_none_or(|w| !w.is_finished())
        {
            return;
        }
        unsafe {
            KillTimer(h, 1);
        }
        let Ok((engine, result)) = self.worker.borrow_mut().take().unwrap().join() else {
            error("Setup stopped unexpectedly. Run setup again to check recovery.");
            unsafe {
                DestroyWindow(h);
            }
            return;
        };
        self.engine.replace(Some(engine));
        match result {
            Ok(warnings) => {
                self.success.set(true);
                self.pages(h, Page::Done);
                if self.settings.replace(false)
                    && let Err(err) = self.open_defaults(h)
                {
                    self.alert(h, &err.to_string(), MB_ICONINFORMATION);
                }
                if !warnings.is_empty() {
                    self.alert(h, &warnings.join("\n"), MB_ICONINFORMATION);
                }
            }
            Err(e) => {
                self.pages(h, Page::Options);
                self.alert(h, &format!("{e:#}"), MB_ICONWARNING);
            }
        }
    }
    fn alert(&self, h: HWND, text: &str, kind: u32) {
        unsafe {
            MessageBoxW(
                h,
                wide(text).as_ptr(),
                wide(format!("{} Setup", self.label)).as_ptr(),
                MB_OK | kind,
            );
        }
    }
    fn close(&self, h: HWND) {
        if self.page.get() == Page::Working {
            self.cancel.store(true, Ordering::Release);
            self.message.replace("Canceling setup…".into());
        } else {
            unsafe {
                DestroyWindow(h);
            }
        }
    }
    fn command(&self, h: HWND, id: i32) -> Result<()> {
        if self.page.get() == Page::Types
            || (id == CHOOSE && self.page.get() == Page::Options && !self.removing())
        {
            return self.edit_types(h, id);
        }
        if id == CANCEL {
            self.close(h);
            return Ok(());
        }
        if id == NEXT {
            return self.start(h);
        }
        if id == DEFAULTS && self.page.get() == Page::Done {
            return self.open_defaults(h);
        }
        if self.page.get() != Page::Options || self.removing() {
            return Ok(());
        }
        if id == BROWSE
            && !self.installed
            && let Some(path) = platform::pick_folder(h as isize)?
        {
            unsafe {
                SetWindowTextW(GetDlgItem(h, PATH), wide(path).as_ptr());
            }
        }
        let mut o = self.opts.borrow_mut();
        match id {
            START => o.start_menu = !o.start_menu,
            DESKTOP => o.desktop = !o.desktop,
            TYPES => {
                o.associations = !o.associations;
                if !o.associations {
                    self.settings.set(false);
                }
            }
            SETTINGS if o.associations => self.settings.set(!self.settings.get()),
            _ => return Ok(()),
        }
        drop(o);
        self.sync_types(h);
        unsafe {
            InvalidateRect(GetDlgItem(h, SETTINGS), null(), 0);
        }
        unsafe {
            InvalidateRect(GetDlgItem(h, id), null(), 0);
        }
        Ok(())
    }
}

// SAFETY: Win32 dispatches this callback on the registering thread. Child
// painting borrows the DRAWITEMSTRUCT only for this synchronous message.
unsafe extern "system" fn proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    UI.with(|state| unsafe {
        let Some(ui) = state.get() else {
            return DefWindowProcW(h, msg, w, l);
        };
        match msg {
            WM_CLOSE => ui.close(h),
            WM_DESTROY => PostQuitMessage(0),
            WM_ERASEBKGND => return 1,
            WM_TIMER => ui.tick(h),
            WM_COMMAND if (w >> 16) == 0 => {
                if let Err(e) = ui.command(h, (w & 0xffff) as i32) {
                    ui.alert(h, &format!("{e:#}"), MB_ICONWARNING)
                }
            }
            WM_PAINT => ui.paint(h),
            WM_DRAWITEM if l != 0 => {
                ui.button(&*(l as *const DRAWITEMSTRUCT));
                return 1;
            }
            WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC => {
                SetTextColor(w as HDC, paint::rgb(ui.palette.ink));
                SetBkColor(w as HDC, paint::rgb(ui.palette.input));
                return ui.edit_brush as isize;
            }
            _ => return DefWindowProcW(h, msg, w, l),
        }
        0
    })
}

pub fn run(engine: Engine, mut action: Action) -> Result<bool> {
    ensure!(
        !matches!(action, Action::Verify | Action::Status),
        "Use the command line for status or verification"
    );
    let existing = receipt(&engine.dir, &engine.app().id)?;
    if let Some(r) = &existing
        && action == Action::Install
    {
        action = if r.app().version < engine.app().version || r.index != engine.pkg.index {
            Action::Upgrade
        } else {
            Action::Repair
        };
    }
    let name = engine.app().name.clone();
    let version = engine.app().version.to_string();
    let types = engine.pkg.index.config.associations.clone();
    let selectable =
        engine.pkg.index.config.schema_version >= 2 && (1..=20).contains(&types.extensions.len());
    let color = u32::from_str_radix(&engine.pkg.index.config.appearance.accent[1..], 16)?;
    let palette = Palette::new(color);
    let (tx, rx) = mpsc::channel();
    // SAFETY: the window class, icon, controls, GDI resources and message
    // loop share this UI thread. Handles are released after the last message.
    unsafe {
        let module = GetModuleHandleW(null());
        let mut icon = LoadImageW(module, 1usize as _, IMAGE_ICON, 128, 128, LR_SHARED);
        if icon.is_null() {
            icon = LoadIconW(null_mut(), IDI_APPLICATION);
        }
        let scale = GetDpiForSystem() as f32 / 96.;
        let font = paint::font((BODY_FONT as f32 * scale).round() as i32, 400);
        let brush = CreateSolidBrush(paint::rgb(palette.input));
        let model = Model {
            action,
            label: name.clone(),
            version,
            picker: Picker::new(&types),
            settings: Cell::new(false),
            selectable,
            types,
            installed: existing.is_some(),
            icon,
            scale,
            palette,
            edit_font: font,
            edit_brush: brush,
            cancel: Arc::default(),
            tx,
            rx,
            worker: RefCell::new(None),
            message: RefCell::default(),
            pct: Cell::new(0),
            page: Cell::new(Page::Options),
            success: Cell::new(false),
            opts: RefCell::new(engine.options.clone()),
            mb: (engine.pkg.index.total() + engine.source.metadata()?.len()).div_ceil(1_000_000),
            engine: RefCell::new(Some(engine)),
        };
        let class = wide("RustOfflineSetup");
        let wc = WNDCLASSW {
            lpszClassName: class.as_ptr(),
            lpfnWndProc: Some(proc),
            hInstance: module,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hIcon: icon,
            ..Default::default()
        };
        ensure!(
            RegisterClassW(&wc) != 0,
            "Unable to create the setup window"
        );
        let style = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN;
        let mut bounds = RECT {
            right: model.px(WIDTH),
            bottom: model.px(HEIGHT),
            ..Default::default()
        };
        AdjustWindowRect(&mut bounds, style, 0);
        let (w, ht) = (bounds.right - bounds.left, bounds.bottom - bounds.top);
        UI.with(|state| state.set(model).ok());
        let h = CreateWindowExW(
            0,
            class.as_ptr(),
            wide(format!("{name} Setup")).as_ptr(),
            style,
            (GetSystemMetrics(SM_CXSCREEN) - w) / 2,
            (GetSystemMetrics(SM_CYSCREEN) - ht) / 2,
            w,
            ht,
            null_mut(),
            null_mut(),
            module,
            null(),
        );
        ensure!(!h.is_null(), "Unable to open the setup window");
        let dark = palette.dark as i32;
        DwmSetWindowAttribute(
            h,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            (&raw const dark).cast(),
            4,
        );
        UI.with(|state| state.get().unwrap().create(h))?;
        ShowWindow(h, SW_SHOWNORMAL);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if msg.message == WM_KEYDOWN {
                if msg.wParam == VK_ESCAPE as usize {
                    if UI.with(|s| s.get().unwrap().page.get() == Page::Types) {
                        PostMessageW(h, WM_COMMAND, CANCEL as usize, 0);
                    } else {
                        PostMessageW(h, WM_CLOSE, 0, 0);
                    }
                    continue;
                }
                if msg.wParam == VK_RETURN as usize {
                    let id = GetDlgCtrlID(GetFocus());
                    let id = if [
                        NEXT, CANCEL, BROWSE, DEFAULTS, CHOOSE, START, DESKTOP, SETTINGS, TYPES,
                    ]
                    .contains(&id)
                        || (GROUP..EXT + 20).contains(&id)
                    {
                        id
                    } else {
                        NEXT
                    };
                    PostMessageW(h, WM_COMMAND, id as usize, 0);
                    continue;
                }
            }
            if IsDialogMessageW(h, &msg) == 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        DeleteObject(font);
        DeleteObject(brush);
        Ok(UI.with(|state| state.get().unwrap().success.get()))
    }
}
