//! Avoid automatic picture reads on Windows mapped shares and UNC paths.
use std::path::{Component, Path, Prefix};
use windows::{
    Win32::{
        Storage::FileSystem::GetDriveTypeW,
        System::WindowsProgramming::{DRIVE_CDROM, DRIVE_FIXED, DRIVE_RAMDISK, DRIVE_REMOVABLE},
    },
    core::PCWSTR,
};

pub fn local_drive(path: &Path) -> bool {
    let Some(Component::Prefix(prefix)) = path.components().next() else {
        return false;
    };
    let Prefix::Disk(letter) = prefix.kind() else {
        return false;
    };
    let root = [u16::from(letter), u16::from(b':'), u16::from(b'\\'), 0];
    // SAFETY: root contains a complete NUL-terminated drive path and remains
    // live throughout this synchronous Win32 call. The pointer is read-only.
    let drive = unsafe { GetDriveTypeW(PCWSTR(root.as_ptr())) };
    matches!(
        drive,
        DRIVE_FIXED | DRIVE_CDROM | DRIVE_REMOVABLE | DRIVE_RAMDISK
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn remote_and_device_paths_are_rejected_without_opening_them() {
        for path in [
            r"\\host\share\foo",
            r"\\?\UNC\host\share",
            r"\\.\pipe\example",
            r"\\?\C:\sample",
        ] {
            assert!(!local_drive(Path::new(path)));
        }
        assert!(local_drive(&std::env::temp_dir()));
    }
}
