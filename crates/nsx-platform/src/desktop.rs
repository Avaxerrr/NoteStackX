//! Opt-in per-user Windows integration. Never alter default handlers.
use windows::{
    Win32::{
        Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, LPARAM, WPARAM},
        System::{Registry::*, Threading::GetCurrentThreadId},
        UI::{
            Input::KeyboardAndMouse::*,
            Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify},
            WindowsAndMessaging::*,
        },
    },
    core::HSTRING,
};

struct Registration(u32, Option<std::thread::JoinHandle<()>>);

impl Drop for Registration {
    fn drop(&mut self) {
        // SAFETY: the worker created its thread queue before reporting success.
        // Wait for unregister before a second window can reserve this key.
        unsafe {
            if let Some(worker) = self.1.take()
                && !worker.is_finished()
                && PostThreadMessageW(self.0, WM_QUIT, WPARAM(0), LPARAM(0)).is_ok()
            {
                let _ = worker.join();
            }
        }
    }
}

pub fn quick_note(notify: Box<dyn Fn() + Send>) -> Result<Box<dyn Send>, String> {
    Ok(Box::new(listen(u32::from(b'N'), notify)?))
}

fn listen(key: u32, notify: Box<dyn Fn() + Send>) -> Result<Registration, String> {
    let (ready, rx) = std::sync::mpsc::sync_channel(1);
    let worker = std::thread::Builder::new()
        .name("quick-note".into())
        .spawn(move || {
            // SAFETY: no window handle. Registration and the message loop share
            // one thread. No hooks or other applications' keystrokes are observed.
            unsafe {
                let mut msg = MSG::default();
                let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
                if RegisterHotKey(None, 1, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, key).is_err() {
                    return;
                }
                if ready.send(GetCurrentThreadId()).is_ok() {
                    while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
                        if msg.message == WM_HOTKEY && msg.wParam.0 == 1 {
                            notify();
                        }
                    }
                }
                let _ = UnregisterHotKey(None, 1);
            }
        })
        .map_err(|_| "Cannot start the shortcut listener.")?;
    let tid = rx
        .recv()
        .map_err(|_| "Windows could not reserve Ctrl+Alt+N. Another app may already use it.")?;
    Ok(Registration(tid, Some(worker)))
}

// Keep these ProgIDs and negative icon resource IDs aligned with the installer.
struct FileType {
    class: &'static str,
    icon: u16,
    label: &'static str,
    extensions: &'static [&'static str],
}
const TYPES: [FileType; 3] = [
    FileType {
        class: "NoteStackX.Document",
        icon: 2,
        label: "Text Document",
        extensions: &[".txt"],
    },
    FileType {
        class: "NoteStackX.Document.3",
        icon: 3,
        label: "Markdown Document",
        extensions: &[".md"],
    },
    FileType {
        class: "NoteStackX.Document.4",
        icon: 4,
        label: "NoteStackX Document",
        extensions: &[".nsx", ".nsxd"],
    },
];

fn command(exe: &std::path::Path) -> Result<String, String> {
    let path = exe
        .to_str()
        .ok_or("The executable path is not valid Unicode.")?;
    if path.contains(['"', '\0', '%']) {
        return Err("Move the application to a path without quotes or percent signs first.".into());
    }
    Ok(format!("\"{path}\" -- \"%1\""))
}

fn set_string(root: HKEY, key: &str, data: &str) -> windows::core::Result<()> {
    let value = HSTRING::from(data);
    // SAFETY: HSTRING provides a trailing NUL, and the length here is bytes.
    unsafe {
        RegSetKeyValueW(
            root,
            &HSTRING::from(key),
            None,
            REG_SZ.0,
            Some(value.as_ptr().cast()),
            ((value.len() + 1) * 2) as u32,
        )
        .ok()
    }
}

fn register(root: HKEY, enable: bool, cmd: &str) -> Result<(), String> {
    let mut owned = Vec::new();
    // Check every class before changing any of them.
    for FileType {
        class: name,
        icon: id,
        extensions,
        label,
    } in TYPES
    {
        let class = format!(r"Software\Classes\{name}");
        let open = format!(r"{class}\shell\open\command");
        let mut current = vec![0u16; 65536];
        let mut len = (current.len() * 2) as u32;
        // SAFETY: registry calls only access our named per-user entries. Buffers,
        // key names and values stay alive until their synchronous calls return.
        unsafe {
            let result = RegGetValueW(
                root,
                &HSTRING::from(&open),
                None,
                RRF_RT_REG_SZ,
                None,
                Some(current.as_mut_ptr().cast()),
                Some(&mut len),
            );
            if result == ERROR_SUCCESS {
                if String::from_utf16_lossy(&current[..(len as usize / 2).saturating_sub(1)]) != cmd
                {
                    return Err(
                        "Another copy owns these associations. Remove them from that copy first."
                            .into(),
                    );
                }
            } else if result != ERROR_FILE_NOT_FOUND {
                return Err("Cannot read the existing Open with registration.".into());
            } else if !enable {
                continue;
            }
            owned.push((name, id, extensions, class, open, label));
        }
    }
    for (name, id, extensions, class, open, label) in owned {
        // SAFETY: synchronous writes below use only the preflighted per-user classes.
        unsafe {
            if enable {
                set_string(root, &class, label).map_err(|e| e.to_string())?;
                set_string(root, &open, cmd).map_err(|e| e.to_string())?;
                let exe = cmd.strip_suffix(" -- \"%1\"").unwrap_or(cmd);
                set_string(
                    root,
                    &format!(r"{class}\DefaultIcon"),
                    &format!("{exe},-{id}"),
                )
                .map_err(|e| e.to_string())?;
            }
            // Earlier portable builds advertised all four types under the text class.
            let legacy = [".txt", ".md", ".nsx", ".nsxd"];
            for &ext in if id == 2 { &legacy[..] } else { extensions } {
                let key = HSTRING::from(format!(r"Software\Classes\{ext}\OpenWithProgids"));
                let name = HSTRING::from(name);
                let add = enable && extensions.contains(&ext);
                let status = if add {
                    RegSetKeyValueW(root, &key, &name, REG_NONE.0, None, 0)
                } else {
                    RegDeleteKeyValueW(root, &key, &name)
                };
                if status != ERROR_SUCCESS && (add || status != ERROR_FILE_NOT_FOUND) {
                    return Err(format!(
                        "Could not update the Open with entry for {ext}. Retry to finish."
                    ));
                }
            }
            if !enable {
                for suffix in [
                    r"\DefaultIcon",
                    r"\shell\open\command",
                    r"\shell\open",
                    r"\shell",
                    "",
                ] {
                    let result = RegDeleteKeyW(root, &HSTRING::from(format!("{class}{suffix}")));
                    if result != ERROR_FILE_NOT_FOUND {
                        result.ok().map_err(|e| e.to_string())?;
                    }
                }
            }
        }
    }
    Ok(())
}

pub fn associations(enable: bool) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    register(HKEY_CURRENT_USER, enable, &command(&exe)?)?;
    // SAFETY: association-change notifications have no item pointers.
    unsafe {
        SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None);
    }
    Ok(())
}

#[test]
fn explorer_arguments_are_quoted_and_literal() {
    assert_eq!(
        command(std::path::Path::new(r"C:\My Tools\NoteStackX.exe")).unwrap(),
        r#""C:\My Tools\NoteStackX.exe" -- "%1""#
    );
    assert!(command(std::path::Path::new(r"C:\%1\test.exe")).is_err());
}

#[test]
fn explorer_entries_in_a_disposable_private_hive() {
    let temp = tempfile::tempdir().unwrap();
    let hive = HSTRING::from(temp.path().join("classes.dat").as_os_str());
    let mut root = HKEY::default();
    // SAFETY: private file-backed hive in a fresh temp directory, never HKCU.
    unsafe {
        RegLoadAppKeyW(&hive, &mut root, KEY_ALL_ACCESS.0, REG_PROCESS_APPKEY, None)
            .ok()
            .unwrap();
    }
    let original = command(std::path::Path::new(r"C:\Fixture folder\NoteStackX.exe")).unwrap();
    let read = |key: &str| {
        let mut data = [0u16; 512];
        let mut bytes = std::mem::size_of_val(&data) as u32;
        // SAFETY: the private hive and output buffer live through the call.
        let status = unsafe {
            RegGetValueW(
                root,
                &HSTRING::from(key),
                None,
                RRF_RT_REG_SZ,
                None,
                Some(data.as_mut_ptr().cast()),
                Some(&mut bytes),
            )
        };
        if status == ERROR_FILE_NOT_FOUND {
            return None;
        }
        status.ok().unwrap();
        Some(String::from_utf16(&data[..bytes as usize / 2 - 1]).unwrap())
    };
    let txt = r"Software\Classes\NoteStackX.Document";
    let md = r"Software\Classes\NoteStackX.Document.3";
    let native = r"Software\Classes\NoteStackX.Document.4";
    let default = r"Software\Classes\.txt";
    set_string(root, default, "Existing.Text.Handler").unwrap();
    register(root, true, &original).unwrap();
    for key in [txt, md, native] {
        set_string(root, key, "NoteStackX document").unwrap();
    }
    register(root, true, &original).unwrap();
    for (key, label, id) in [
        (txt, "Text Document", 2),
        (md, "Markdown Document", 3),
        (native, "NoteStackX Document", 4),
    ] {
        assert_eq!(read(key).as_deref(), Some(label));
        assert_eq!(
            read(&format!(r"{key}\DefaultIcon")),
            Some(format!(r#""C:\Fixture folder\NoteStackX.exe",-{id}"#))
        );
        assert_eq!(
            read(&format!(r"{key}\shell\open\command")).as_ref(),
            Some(&original)
        );
    }
    assert!(register(root, false, "another installation").is_err());
    register(root, false, &original).unwrap();
    assert_eq!(read(default).as_deref(), Some("Existing.Text.Handler"));
    for key in [txt, md, native] {
        assert!(read(key).is_none());
    }
    register(root, true, "another installation").unwrap();
    register(root, false, "another installation").unwrap();
    // SAFETY: close the only owned handle after all synchronous calls.
    unsafe {
        RegCloseKey(root).ok().unwrap();
    }
}

#[test]
#[ignore = "Windows thread-message integration using a temporary Ctrl+Alt+F24 reservation"]
fn hotkey_dispatch_and_unregister() {
    let (tx, rx) = std::sync::mpsc::channel();
    let key = VK_F24.0.into();
    let listener = listen(
        key,
        Box::new(move || {
            let _ = tx.send(());
        }),
    )
    .unwrap();
    assert!(listen(key, Box::new(|| {})).is_err());
    // SAFETY: send only a synthetic hotkey message to this test's own
    // thread queue. No desktop input is generated.
    unsafe {
        PostThreadMessageW(listener.0, WM_HOTKEY, WPARAM(1), LPARAM(0)).unwrap();
    }
    rx.recv_timeout(std::time::Duration::from_secs(2)).unwrap();
    drop(listener);
    drop(listen(key, Box::new(|| {})).unwrap());
}
