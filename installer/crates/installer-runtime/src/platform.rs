//! All Windows writes are per-user. Smoke tests substitute a private registry
//! hive and temporary known folders before calling the same integration code.
use crate::engine::Receipt;
use anyhow::{Context, Result, bail, ensure};
use std::{
    fs, io,
    path::{Path, PathBuf},
};
use windows::{
    Win32::{System::Com::*, UI::Shell::*},
    core::{GUID, HSTRING, Interface},
};
use winreg::{
    RegKey, RegValue,
    enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_NONE},
};

pub struct Host {
    root: RegKey,
    pub local: PathBuf,
    pub sandbox: bool,
    programs: PathBuf,
    desktop: PathBuf,
}

pub fn pick_folder(owner: isize) -> Result<Option<String>> {
    let _apartment = Apartment::enter()?;
    // SAFETY: modal on the owner thread. Free the shell string after copying.
    unsafe {
        let picker: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        picker.SetOptions(
            picker.GetOptions()? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_DONTADDTORECENT,
        )?;
        if let Err(e) = picker.Show(Some(windows::Win32::Foundation::HWND(owner as *mut _))) {
            if e.code().0 as u32 == 0x800704c7 {
                return Ok(None);
            }
            return Err(e.into());
        }
        let p = picker.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
        let path = p.to_string();
        CoTaskMemFree(Some(p.as_ptr().cast()));
        Ok(Some(path?))
    }
}

fn known(id: &GUID) -> Result<PathBuf> {
    // SAFETY: copy the shell-allocated UTF-16 path before freeing it.
    unsafe {
        let ptr = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None)?;
        let s = ptr.to_string();
        CoTaskMemFree(Some(ptr.as_ptr().cast()));
        Ok(s?.into())
    }
}
struct Apartment;
impl Apartment {
    fn enter() -> Result<Self> {
        // SAFETY: COM lifetime is scoped to the calling thread and all shell
        // interfaces are dropped before the apartment guard.
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()? };
        Ok(Self)
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}
fn link(file: &Path, exe: &Path, enable: bool, check: bool) -> Result<bool> {
    let _com = Apartment::enter()?;
    // SAFETY: ShellLink is created and used in this apartment. The output
    // buffer and borrowed HSTRINGs live for their respective COM calls.
    unsafe {
        let shell: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        let persist: IPersistFile = shell.cast()?;
        let dest = HSTRING::from(file);
        if file.try_exists()? {
            let mut path = [0u16; 32768];
            persist.Load(&dest, STGM_READ)?;
            shell.GetPath(&mut path, std::ptr::null_mut(), 0)?;
            let end = path.iter().position(|&c| c == 0).unwrap_or(path.len());
            let owned =
                String::from_utf16(&path[..end])?.eq_ignore_ascii_case(&exe.to_string_lossy());
            if !owned {
                ensure!(
                    !enable,
                    "A shortcut with the same name belongs to another application"
                );
                return Ok(true);
            }
            if !enable && !check {
                drop(persist);
                drop(shell);
                fs::remove_file(file)?;
            }
            return Ok(enable);
        }
        if enable && !check {
            fs::create_dir_all(file.parent().unwrap())?;
            shell.SetPath(&HSTRING::from(exe))?;
            shell.SetWorkingDirectory(&HSTRING::from(exe.parent().unwrap()))?;
            persist.Save(&dest, true)?;
        }
        Ok(!enable)
    }
}
fn optional<T>(value: io::Result<T>) -> io::Result<Option<T>> {
    match value {
        Ok(v) => Ok(Some(v)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}
fn uninstall_key(id: &str) -> String {
    format!(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{id}")
}
fn class(r: &Receipt, ext: &str) -> String {
    let base = format!("{}.Document", r.app().name);
    match r.index.config.associations.icons.get(ext) {
        Some(id) => format!("{base}.{id}"),
        None => base,
    }
}
fn command(r: &Receipt) -> String {
    let separator = if r.index.config.associations.argument_separator {
        " --"
    } else {
        ""
    };
    format!("\"{}\"{separator} \"%1\"", r.exe().display())
}

impl Host {
    pub fn new(sandbox: Option<&Path>) -> Result<Self> {
        if let Some(dir) = sandbox {
            ensure!(
                dir.is_absolute() && dir.is_dir(),
                "Use an existing absolute sandbox directory"
            );
            crate::engine::safe_dir(dir)?;
            return Ok(Self {
                root: RegKey::load_app_key(dir.join("registry.dat"), true)?,
                local: dir.join("LocalAppData"),
                programs: dir.join("Programs"),
                desktop: dir.join("Desktop"),
                sandbox: true,
            });
        }
        Ok(Self {
            root: RegKey::predef(HKEY_CURRENT_USER),
            local: known(&FOLDERID_LocalAppData)?,
            programs: known(&FOLDERID_Programs)?,
            desktop: known(&FOLDERID_Desktop)?,
            sandbox: false,
        })
    }

    fn get(&self, key: &str, name: &str) -> Result<Option<String>> {
        let Some(k) = optional(self.root.open_subkey(key))? else {
            return Ok(None);
        };
        Ok(optional(k.get_value(name))?)
    }
    fn erase(&self, key: &str, name: &str) -> Result<()> {
        if let Some(k) = optional(self.root.open_subkey_with_flags(key, KEY_READ | KEY_WRITE))? {
            optional(k.delete_value(name))?;
            let info = k.query_info()?;
            if info.values == 0 && info.sub_keys == 0 {
                drop(k);
                optional(self.root.delete_subkey(key))?;
            }
        }
        Ok(())
    }
    pub fn location(&self, id: &str) -> Result<Option<PathBuf>> {
        Ok(self
            .get(&uninstall_key(id), "InstallLocation")?
            .map(Into::into))
    }
    pub fn links(&self, r: &Receipt, enable: bool, check: bool) -> Result<bool> {
        let mut ok = true;
        for (folder, on) in [
            (&self.programs, r.options.start_menu),
            (&self.desktop, r.options.desktop),
        ] {
            if on {
                ok &= link(
                    &folder.join(format!("{}.lnk", r.app().name)),
                    &r.exe(),
                    enable,
                    check,
                )?;
            }
        }
        Ok(ok)
    }

    fn file_types(&self, r: &Receipt, enable: bool, check: bool) -> Result<bool> {
        if !r.options.associations {
            return Ok(true);
        }
        let types = &r.index.config.associations;
        let selected = r.options.extensions(types);
        let cap = format!(r"Software\{}\Capabilities", r.app().id);
        let register = r"Software\RegisteredApplications";
        let cmd = command(r);
        let classes: std::collections::BTreeMap<_, _> = selected
            .iter()
            .map(|ext| {
                (
                    class(r, ext),
                    types.icons.get(ext).copied().or(types.default_icon),
                )
            })
            .collect();
        let mut ok = self.get(register, &r.app().id)?.is_some();
        for name in classes.keys() {
            let existing = self.get(&format!(r"Software\Classes\{name}\shell\open\command"), "")?;
            if existing.as_ref().is_some_and(|v| v != &cmd) {
                if enable {
                    bail!(
                        "Another copy owns the Open with entry. Remove it there or turn off file registration."
                    )
                }
                return Ok(true);
            }
            ok &= existing.is_some();
        }
        if self.get(register, &r.app().id)?.is_some_and(|v| v != cap) {
            if enable {
                bail!("Another application owns this registration")
            }
            return Ok(true);
        }
        for (name, icon) in classes {
            let key = format!(r"Software\Classes\{name}");
            let open = format!(r"{key}\shell\open\command");
            if let Some(id) = icon {
                let location = format!("\"{}\",-{id}", r.exe().display());
                let icon_key = format!(r"{key}\DefaultIcon");
                if check {
                    ok &= self.get(&icon_key, "")?.as_deref() == Some(&location);
                } else if enable {
                    self.root
                        .create_subkey(&icon_key)?
                        .0
                        .set_value("", &location)?;
                } else if self.get(&icon_key, "")?.as_deref() == Some(&location) {
                    self.erase(&icon_key, "")?;
                }
            }
            if !check && enable {
                self.root.create_subkey(&open)?.0.set_value("", &cmd)?;
                self.root
                    .create_subkey(&key)?
                    .0
                    .set_value("", &format!("{} document", r.app().name))?;
            } else if !check {
                for suffix in [r"\shell\open\command", r"\shell\open", r"\shell", ""] {
                    self.erase(&format!("{key}{suffix}"), "")?;
                }
            }
        }
        if !check && enable {
            self.root
                .create_subkey(&cap)?
                .0
                .set_value("ApplicationName", &r.app().name)?;
            self.root.create_subkey(&cap)?.0.set_value(
                "ApplicationDescription",
                &format!("Open files with {}", r.app().name),
            )?;
            self.root
                .create_subkey(register)?
                .0
                .set_value(&r.app().id, &cap)?;
        }
        let mapping = format!(r"{cap}\FileAssociations");
        for ext in selected {
            let class = class(r, ext);
            let ext = format!(".{ext}");
            let list = format!(r"Software\Classes\{ext}\OpenWithProgids");
            if check {
                ok &= self.get(&mapping, &ext)?.as_deref() == Some(&class)
                    && optional(self.root.open_subkey(&list))?
                        .is_some_and(|k| k.get_raw_value(&class).is_ok());
            } else if enable {
                self.root.create_subkey(&list)?.0.set_raw_value(
                    &class,
                    &RegValue {
                        bytes: vec![].into(),
                        vtype: REG_NONE,
                    },
                )?;
                self.root
                    .create_subkey(&mapping)?
                    .0
                    .set_value(&ext, &class)?;
            } else {
                self.erase(&list, &class)?;
                self.erase(&mapping, &ext)?;
            }
        }
        if !check && !enable {
            self.erase(register, &r.app().id)?;
            for name in ["ApplicationName", "ApplicationDescription"] {
                self.erase(&cap, name)?;
            }
        }
        Ok(ok)
    }

    pub fn check_owner(&self, r: &Receipt) -> Result<()> {
        let digest = installer_core::hash(serde_json::to_vec(r)?.as_slice())?;
        ensure!(
            self.get(&uninstall_key(&r.app().id), "ReceiptSHA256")?
                .as_deref()
                == Some(&digest.sha256),
            "The installation receipt does not match this user's registration. No files were changed."
        );
        Ok(())
    }
    pub fn integrated(&self, r: &Receipt) -> Result<bool> {
        let key = uninstall_key(&r.app().id);
        let path = self.location(&r.app().id)?;
        if path.is_some_and(|p| p != r.dir) {
            bail!("Another installation owns this product ID")
        }
        let links = self.links(r, true, true)?;
        let types = self.file_types(r, true, true)?;
        Ok(links
            && types
            && self.get(&key, "DisplayVersion")?.as_deref() == Some(&r.app().version.to_string())
            && self.get(&key, "UninstallString")?.as_deref() == Some(&r.uninstall_command()))
    }

    fn apply(&self, r: &Receipt, enable: bool) -> Result<()> {
        let a = r.app();
        let key = uninstall_key(&a.id);
        if self.location(&a.id)?.is_some_and(|path| path != r.dir) {
            bail!("Another copy owns this installation")
        }
        self.links(r, enable, false).context("Updating shortcuts")?;
        self.file_types(r, enable, false)
            .context("Updating file types")?;
        if enable {
            let k = self.root.create_subkey(&key)?.0;
            k.set_value("InstallLocation", &r.dir.as_os_str())?;
            k.set_value(
                "ReceiptSHA256",
                &installer_core::hash(serde_json::to_vec(r)?.as_slice())?.sha256,
            )?;
            k.set_value("DisplayName", &a.name)?;
            k.set_value("Publisher", &a.publisher)?;
            k.set_value("DisplayVersion", &a.version.to_string())?;
            k.set_value("DisplayIcon", &format!("\"{}\",0", r.exe().display()))?;
            k.set_value("UninstallString", &r.uninstall_command())?;
            k.set_value(
                "QuietUninstallString",
                &format!("\"{}\" uninstall --silent", r.maintenance().display()),
            )?;
            k.set_value(
                "EstimatedSize",
                &((r.index.total() + r.setup.bytes).div_ceil(1024) as u32),
            )?;
            k.set_value("NoModify", &1u32)?;
            k.set_value("NoRepair", &1u32)?;
        } else {
            for name in [
                "DisplayName",
                "Publisher",
                "DisplayVersion",
                "DisplayIcon",
                "UninstallString",
                "QuietUninstallString",
                "EstimatedSize",
                "NoModify",
                "NoRepair",
                "ReceiptSHA256",
                "InstallLocation",
            ] {
                self.erase(&key, name)?;
            }
        }
        Ok(())
    }
    pub fn sync(&self, old: Option<&Receipt>, new: Option<&Receipt>) -> Result<()> {
        if let Some(r) = old {
            self.apply(r, false)?;
        }
        if let Some(r) = new {
            self.apply(r, true)?;
        }
        if !self.sandbox {
            // SAFETY: this notification has no associated item pointers.
            unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) }
        }
        Ok(())
    }
}
