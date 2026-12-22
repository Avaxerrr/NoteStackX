//! Windows activation for the process holding the profile lock. The native
//! event loop delivers WM_COPYDATA without a polling service or helper thread.
use std::{
    cell::RefCell,
    ffi::OsString,
    fs::File,
    io::{Read, Write},
    os::windows::{
        ffi::{OsStrExt, OsStringExt},
        fs::OpenOptionsExt,
    },
    path::{Path, PathBuf},
};
use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    Storage::FileSystem::FILE_FLAG_DELETE_ON_CLOSE,
    System::{Com::CoCreateGuid, DataExchange::COPYDATASTRUCT, Threading::GetCurrentThreadId},
    UI::{
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::*,
    },
};

const ENDPOINT: &str = "window-v1.bin";
const PROTOCOL: usize = 0x4e535801;
const MAX_BYTES: usize = 256 * 1024;
const MAX_PATHS: usize = 256;
const BUSY: &str =
    "The existing window could not accept this request. Try again or open a private window.";
type Cookie = [u8; 16];
type Receiver = Box<dyn FnMut(Vec<PathBuf>) -> bool + Send>;

struct Listener {
    _endpoint: File,
    cookie: Cookie,
    receive: Receiver,
}

thread_local! {
    static LISTENER: RefCell<Option<Listener>> = const { RefCell::new(None) };
}

// A cookie alone means activate. Each absolute path is NUL-terminated UTF-16.
// Never reinterpret a path as a command-line option.
fn encode(cookie: Cookie, paths: &[PathBuf]) -> Option<Vec<u8>> {
    if paths.len() > MAX_PATHS {
        return None;
    }
    let mut bytes = cookie.to_vec();
    for path in paths {
        if !path.is_absolute() {
            return None;
        }
        for unit in path.as_os_str().encode_wide() {
            if unit == 0 || bytes.len() >= MAX_BYTES - 2 {
                return None;
            }
            bytes.extend(unit.to_le_bytes());
        }
        bytes.extend([0, 0]);
    }
    Some(bytes)
}

fn decode(cookie: Cookie, bytes: &[u8]) -> Option<Vec<PathBuf>> {
    if bytes.len() > MAX_BYTES || !bytes.len().is_multiple_of(2) {
        return None;
    }
    let mut paths = Vec::new();
    let mut path = Vec::new();
    for &pair in bytes.strip_prefix(&cookie)?.as_chunks::<2>().0 {
        let unit = u16::from_le_bytes(pair);
        if unit != 0 {
            path.push(unit);
            continue;
        }
        let item = PathBuf::from(OsString::from_wide(&path));
        if !item.is_absolute() || paths.len() == MAX_PATHS {
            return None;
        }
        paths.push(item);
        path.clear();
    }
    path.is_empty().then_some(paths)
}

/// Called on the window thread. No references into the sender's buffer escape.
unsafe extern "system" fn receive_message(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    if msg == WM_NCDESTROY {
        // SAFETY: subclass removal is on the original thread before destruction.
        unsafe {
            let _ = RemoveWindowSubclass(hwnd, Some(receive_message), id);
        }
        LISTENER.with(|slot| slot.take());
    } else if msg == WM_COPYDATA && l.0 != 0 {
        // SAFETY: Windows marshals a synchronous WM_COPYDATA structure and
        // cbData bytes for the duration of the call. Read bytes without assuming
        // alignment of the payload. Reject malformed frames before dispatch.
        let packet = unsafe { &*(l.0 as *const COPYDATASTRUCT) };
        if packet.dwData == PROTOCOL {
            let len = packet.cbData as usize;
            if packet.lpData.is_null() || !(16..=MAX_BYTES).contains(&len) {
                return LRESULT(0);
            }
            let data = unsafe { std::slice::from_raw_parts(packet.lpData.cast::<u8>(), len) };
            let accepted = LISTENER.with(|slot| {
                let Ok(mut listener) = slot.try_borrow_mut() else {
                    return false;
                };
                let Some(listener) = listener.as_mut() else {
                    return false;
                };
                decode(listener.cookie, data).is_some_and(&mut listener.receive)
            });
            return LRESULT(accepted as isize);
        }
    }
    // SAFETY: pass unrelated messages unchanged to Iced's normal window procedure.
    unsafe { DefSubclassProc(hwnd, msg, w, l) }
}

pub fn listen(dir: &Path, window: isize, receive: Receiver) -> Result<(), String> {
    let hwnd = HWND(window as *mut _);
    let error = "Could not enable opening files from other launches.";
    // SAFETY: validate ownership before installing any callback. CoCreateGuid
    // has no input pointers and supplies a fresh per-launch identifier.
    let cookie = unsafe {
        if GetWindowThreadProcessId(hwnd, None) != GetCurrentThreadId() {
            return Err(error.into());
        }
        CoCreateGuid().map_err(|_| error)?.to_u128().to_le_bytes()
    };
    // Only the lock owner publishes an endpoint. The OS removes it even on
    // process termination. It never contains document paths or text.
    let mut endpoint = File::options()
        .write(true)
        .create_new(true)
        .custom_flags(FILE_FLAG_DELETE_ON_CLOSE.0)
        .open(dir.join(ENDPOINT))
        .map_err(|_| error)?;
    let mut record = std::process::id().to_le_bytes().to_vec();
    record.extend((window as i64).to_le_bytes());
    record.extend(cookie);
    endpoint.write_all(&record).map_err(|_| error)?;
    // SAFETY: callback has static lifetime and runs only on this UI thread.
    if !unsafe { SetWindowSubclass(hwnd, Some(receive_message), PROTOCOL, 0) }.as_bool() {
        return Err(error.into());
    }
    LISTENER.with(|slot| {
        slot.replace(Some(Listener {
            _endpoint: endpoint,
            cookie,
            receive,
        }))
    });
    Ok(())
}

/// False means the owner may still be starting. Never retry an ambiguous send.
pub fn forward(dir: &Path, paths: &[PathBuf]) -> Result<bool, String> {
    let mut record = [0_u8; 28];
    if File::open(dir.join(ENDPOINT))
        .and_then(|mut f| f.read_exact(&mut record))
        .is_err()
    {
        return Ok(false);
    }
    let pid = u32::from_le_bytes(record[..4].try_into().unwrap());
    let hwnd = HWND(i64::from_le_bytes(record[4..12].try_into().unwrap()) as *mut _);
    let mut bytes = encode(record[12..].try_into().unwrap(), paths)
        .ok_or("Cannot send this selection. Try opening fewer files at once.")?;
    let packet = COPYDATASTRUCT {
        dwData: PROTOCOL,
        cbData: bytes.len() as u32,
        lpData: bytes.as_mut_ptr().cast(),
    };
    let mut actual = 0;
    let mut accepted = 0;
    // SAFETY: check the recorded handle still belongs to this process ID.
    // Windows copies the packet synchronously. The caller's buffers stay live
    // until return. Focus permission is best-effort under Windows foreground rules.
    unsafe {
        if pid == 0 || GetWindowThreadProcessId(hwnd, Some(&mut actual)) == 0 || actual != pid {
            return Ok(false);
        }
        let _ = AllowSetForegroundWindow(pid);
        let sent = SendMessageTimeoutW(
            hwnd,
            WM_COPYDATA,
            WPARAM(0),
            LPARAM((&raw const packet) as isize),
            SMTO_ABORTIFHUNG | SMTO_BLOCK | SMTO_ERRORONEXIT,
            3000,
            Some(&mut accepted),
        );
        if sent.0 == 0 || accepted != 1 {
            return Err(BUSY.into());
        }
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn activation_and_paths_round_trip_without_loss() {
        let key = [3; 16];
        let paths = [
            PathBuf::from(r"C:\one two\🦀.md"),
            PathBuf::from(r"\\host\share\--private"),
        ];
        assert_eq!(decode(key, &encode(key, &paths).unwrap()).unwrap(), paths);
        assert_eq!(decode(key, &key), Some(vec![]));
        let odd = PathBuf::from(OsString::from_wide(&[67, 58, 92, 0xd800]));
        assert_eq!(
            decode(key, &encode(key, std::slice::from_ref(&odd)).unwrap()),
            Some(vec![odd])
        );
    }

    #[test]
    fn malformed_or_unrelated_requests_are_rejected() {
        let key = [1; 16];
        let mut packet = encode(key, &[r"C:\a".into()]).unwrap();
        assert!(decode([2; 16], &packet).is_none());
        packet.pop();
        assert!(decode(key, &packet).is_none());
        packet.pop();
        assert!(decode(key, &packet).is_none());
        assert!(encode(key, &["--private".into()]).is_none());
        assert!(encode(key, &vec![r"C:\a".into(); MAX_PATHS + 1]).is_none());
        assert!(decode(key, &[&key[..], &[65, 0, 0, 0]].concat()).is_none());
        assert!(decode(key, &vec![1; MAX_BYTES + 2]).is_none());
    }
}
