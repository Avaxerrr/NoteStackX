//! Selection is provisional until the user accepts the file types page.
//! Windows defaults are always confirmed in Settings, outside setup.
use super::*;
use installer_core::{Associations, ExtensionGroup};

const GROUP_HEIGHT: i32 = 30;
const ROW_HEIGHT: i32 = 28;
const GRID_LEFT: i32 = PAD + 32;
const CELL_WIDTH: i32 = (INNER - 32) / 5;

pub(super) const CHOOSE: i32 = 106;
pub(super) const SETTINGS: i32 = 107;
pub(super) const GROUP: i32 = 200;
pub(super) const EXPAND: i32 = 210;
pub(super) const EXT: i32 = 220;

pub(super) struct Picker {
    pub groups: Vec<ExtensionGroup>,
    pub active: Cell<Option<usize>>,
    draft: RefCell<Vec<String>>,
}
impl Picker {
    pub fn new(types: &Associations) -> Self {
        let mut groups = vec![ExtensionGroup {
            name: "Documents".into(),
            extensions: types.extensions.clone(),
        }];
        groups.extend(types.groups.iter().cloned());
        Self {
            groups,
            active: Cell::new(Some(0)),
            draft: RefCell::default(),
        }
    }
    pub fn count(&self, index: usize) -> usize {
        self.groups[index]
            .extensions
            .iter()
            .filter(|e| self.draft.borrow().contains(e))
            .count()
    }
    pub fn mark(&self, id: i32) -> Option<bool> {
        if (GROUP..GROUP + 4).contains(&id) {
            let index = (id - GROUP) as usize;
            let n = self.count(index);
            return if n == 0 {
                Some(false)
            } else if n == self.groups[index].extensions.len() {
                Some(true)
            } else {
                None
            };
        }
        let ext = self
            .active
            .get()
            .and_then(|i| self.groups[i].extensions.get((id - EXT) as usize));
        Some(ext.is_some_and(|e| self.draft.borrow().contains(e)))
    }
    fn toggle(&self, entries: &[String]) {
        let mut selected = self.draft.borrow_mut();
        let remove = entries.iter().all(|e| selected.contains(e));
        selected.retain(|e| !entries.contains(e));
        if !remove {
            selected.extend_from_slice(entries);
        }
    }
}
impl Model {
    pub(super) fn create_types(&self, h: HWND) -> Result<()> {
        if !self.selectable {
            return Ok(());
        }
        self.control(h, CHOOSE, "File types…", [424, 236, 154, 34])?;
        for (i, group) in self.picker.groups.iter().enumerate() {
            self.control(
                h,
                GROUP + i as i32,
                &format!("Select all {}", group.name),
                [PAD, HEADER + 8, 26, ROW_HEIGHT],
            )?;
            self.control(
                h,
                EXPAND + i as i32,
                &group.name,
                [PAD + 26, HEADER + 8, INNER - 26, ROW_HEIGHT],
            )?;
        }
        for i in 0..20 {
            self.control(h, EXT + i, "", [0, 0, CELL_WIDTH - 2, ROW_HEIGHT])?;
        }
        Ok(())
    }
    pub(super) fn sync_types(&self, h: HWND) {
        let options = self.page.get() == Page::Options && !self.removing();
        let types = self.page.get() == Page::Types;
        let opts = self.opts.borrow();
        let count = opts.extensions(&self.types).len();
        // SAFETY: each handle is an owned child of this window. Labels are
        // copied synchronously, and no mutable state is held during painting.
        unsafe {
            EnableWindow(GetDlgItem(h, SETTINGS), i32::from(count > 0));
            if !self.selectable {
                return;
            }
            let choose = GetDlgItem(h, CHOOSE);
            ShowWindow(choose, if options { SW_SHOW } else { SW_HIDE });
            let label = format!("File types ({count})…");
            SetWindowTextW(choose, wide(label).as_ptr());
            let mut y = HEADER + 8;
            let mut items_y = 0;
            let active = self.picker.active.get();
            for (idx, g) in self.picker.groups.iter().enumerate() {
                for base in [GROUP, EXPAND] {
                    let item = GetDlgItem(h, base + idx as i32);
                    let x = if base == GROUP { PAD } else { PAD + 26 };
                    SetWindowPos(
                        item,
                        null_mut(),
                        self.px(x),
                        self.px(y),
                        0,
                        0,
                        SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                    ShowWindow(item, if types { SW_SHOW } else { SW_HIDE });
                    InvalidateRect(item, null(), 0);
                }
                y += GROUP_HEIGHT;
                if active == Some(idx) {
                    items_y = y;
                    y += ROW_HEIGHT * g.extensions.len().div_ceil(5) as i32;
                }
            }
            for i in 0..20 {
                let item = GetDlgItem(h, EXT + i);
                if types
                    && let Some(e) =
                        active.and_then(|idx| self.picker.groups[idx].extensions.get(i as usize))
                {
                    SetWindowTextW(item, wide(format!(".{e}")).as_ptr());
                    SetWindowPos(
                        item,
                        null_mut(),
                        self.px(GRID_LEFT + CELL_WIDTH * (i % 5)),
                        self.px(items_y + ROW_HEIGHT * (i / 5)),
                        0,
                        0,
                        SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                    ShowWindow(item, SW_SHOW);
                    InvalidateRect(item, null(), 0);
                } else {
                    ShowWindow(item, SW_HIDE);
                }
            }
        }
    }
    pub(super) fn edit_types(&self, h: HWND, id: i32) -> Result<()> {
        let picker = &self.picker;
        if id == CHOOSE && self.selectable && self.page.get() == Page::Options {
            picker
                .draft
                .replace(self.opts.borrow().extensions(&self.types).to_vec());
            picker.active.set(Some(0));
            self.pages(h, Page::Types);
        } else if self.page.get() == Page::Types {
            match id {
                NEXT | CANCEL => {
                    if id == NEXT {
                        self.opts
                            .borrow_mut()
                            .select(&self.types, &picker.draft.borrow())?;
                        if !self.opts.borrow().associations {
                            self.settings.set(false);
                        }
                    }
                    self.pages(h, Page::Options);
                    // SAFETY: return keyboard focus to the button that opened the picker.
                    unsafe {
                        SetFocus(GetDlgItem(h, CHOOSE));
                    }
                    return Ok(());
                }
                GROUP..=203 => {
                    if let Some(g) = picker.groups.get((id - GROUP) as usize) {
                        picker.toggle(&g.extensions)
                    }
                }
                EXPAND..=213 => {
                    let i = (id - EXPAND) as usize;
                    if i < picker.groups.len() {
                        picker
                            .active
                            .set((picker.active.get() != Some(i)).then_some(i));
                    }
                }
                EXT..=239 => {
                    if let Some(e) = picker
                        .active
                        .get()
                        .and_then(|i| picker.groups[i].extensions.get((id - EXT) as usize))
                    {
                        picker.toggle(std::slice::from_ref(e))
                    }
                }
                _ => return Ok(()),
            }
            self.sync_types(h);
            unsafe {
                InvalidateRect(h, null(), 0);
            }
        }
        Ok(())
    }

    pub(super) fn open_defaults(&self, h: HWND) -> Result<()> {
        let engine = self.engine.borrow();
        let Some(engine) = engine.as_ref() else {
            return Ok(());
        };
        if engine.host.sandbox || self.removing() || !self.opts.borrow().associations {
            return Ok(());
        }
        // The validated product ID only contains ASCII letters, digits, dots and hyphens.
        let uri = format!(
            "ms-settings:defaultapps?registeredAppUser={}",
            engine.app().id
        );
        for target in [uri.as_str(), "ms-settings:defaultapps"] {
            // SAFETY: ShellExecute copies the system Settings URI during this call.
            let result = unsafe {
                windows_sys::Win32::UI::Shell::ShellExecuteW(
                    h,
                    null(),
                    wide(target).as_ptr(),
                    null(),
                    null(),
                    SW_SHOW,
                )
            } as usize;
            if result > 32 {
                return Ok(());
            }
        }
        anyhow::bail!(
            "Open Settings → Apps → Default apps and select {}.",
            self.label
        )
    }
}
