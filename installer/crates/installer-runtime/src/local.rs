use anyhow::{Result, ensure};
use std::{
    ffi::OsString,
    io,
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
};
use windows_sys::Win32::{
    Foundation::*,
    Storage::FileSystem::GetDiskFreeSpaceExW,
    System::{Diagnostics::ToolHelp::*, Threading::*},
};

pub fn wide(s: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain([0]).collect()
}

pub fn check_space(path: &Path, required: u64) -> Result<()> {
    let root = path
        .ancestors()
        .find(|p| p.is_dir())
        .ok_or_else(|| anyhow::anyhow!("Install drive unavailable"))?;
    let mut available = 0;
    // SAFETY: valid terminated path and a single output variable.
    if unsafe {
        GetDiskFreeSpaceExW(
            wide(root).as_ptr(),
            &mut available,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    } == 0
    {
        return Err(io::Error::last_os_error().into());
    }
    ensure!(available >= required, "Insufficient disk space");
    Ok(())
}

pub fn running(exe: &Path) -> Result<bool> {
    let Some(name) = exe.file_name().and_then(|n| n.to_str()) else {
        return Ok(false);
    };
    // SAFETY: the snapshot is owned for the iteration. Query only matching
    // process names for their executable path, then release every handle.
    unsafe {
        let list = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if list == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error().into());
        }
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut valid = Process32FirstW(list, &mut entry);
        let mut found = false;
        while valid != 0 {
            let n = entry
                .szExeFile
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(entry.szExeFile.len());
            if name.eq_ignore_ascii_case(&String::from_utf16_lossy(&entry.szExeFile[..n])) {
                let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, entry.th32ProcessID);
                if !p.is_null() {
                    let mut buf = vec![0u16; 32768];
                    let mut len = buf.len() as u32;
                    let ok = QueryFullProcessImageNameW(p, 0, buf.as_mut_ptr(), &mut len);
                    CloseHandle(p);
                    if ok != 0 {
                        let other = PathBuf::from(OsString::from_wide(&buf[..len as usize]));
                        if exe.as_os_str().eq_ignore_ascii_case(other.as_os_str())
                            || matches!((exe.canonicalize(),other.canonicalize()),(Ok(x),Ok(y)) if x==y)
                        {
                            found = true;
                            break;
                        }
                    }
                }
            }
            valid = Process32NextW(list, &mut entry);
        }
        CloseHandle(list);
        Ok(found)
    }
}
