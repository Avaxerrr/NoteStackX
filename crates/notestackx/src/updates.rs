//! Release adapter. Only an explicit Apply action changes the executable.
//! Keep a locally recoverable original and let the normal close path save tabs.
mod transport;
use nsx_application::updates::{self, Asset, Build, Download, Link, Prepared, Release};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{self, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::{Arc, atomic::AtomicU64},
};

const DISK: &str = "Cannot prepare the update. Use a writable local folder and check free space.";
const INVALID: &str = "Update verification failed. Nothing was installed.";
const UNSUPPORTED: &str = "Use the Windows x64 download from Release history for this build.";

pub fn build() -> Build {
    static BUILD: std::sync::OnceLock<Build> = std::sync::OnceLock::new();
    *BUILD.get_or_init(detect_build)
}
fn detect_build() -> Build {
    if cfg!(feature = "compact-gpu") {
        Build::Compact
    } else if cfg!(feature = "gpu") {
        Build::Gpu
    } else if cfg!(feature = "portable") {
        Build::Portable
    } else if std::env::current_exe().is_ok_and(|path| managed(&path)) {
        Build::Installed
    } else {
        Build::Standard
    }
}
fn managed(target: &Path) -> bool {
    target.parent().is_some_and(|dir| {
        let state = dir.join(".setup");
        state.join("receipt.json").is_file() || state.join("maintenance.exe").is_file()
    })
}
pub fn open(link: Link) -> Result<(), String> {
    open::that(link.url()).map_err(|_| "Could not open the default browser.".into())
}
pub fn check() -> Result<Option<Release>, String> {
    let mut file = tempfile::tempfile().map_err(|_| DISK)?;
    transport::fetch(None, &mut file, 2 * 1024 * 1024, &AtomicU64::new(0))?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).map_err(|_| DISK)?;
    updates::latest(&bytes, build())
}

fn hash(file: &mut File) -> io::Result<String> {
    file.rewind()?;
    let mut digest = Sha256::new();
    io::copy(file, &mut digest)?;
    Ok(format!("{:x}", digest.finalize()))
}
fn verify(file: &mut File, asset: &Asset) -> Result<(), String> {
    if file.metadata().map_err(|_| INVALID)?.len() != asset.size
        || hash(file).map_err(|_| INVALID)? != asset.sha256
    {
        return Err(INVALID.into());
    }
    // Reject archives, HTML error pages, DLLs and non-x64 executables.
    file.rewind().map_err(|_| INVALID)?;
    let mut header = [0; 64];
    file.read_exact(&mut header).map_err(|_| INVALID)?;
    if !header.starts_with(b"MZ") {
        return Err(INVALID.into());
    }
    let offset = u32::from_le_bytes(header[60..64].try_into().unwrap());
    file.seek(SeekFrom::Start(offset.into()))
        .map_err(|_| INVALID)?;
    let mut pe = [0; 26];
    file.read_exact(&mut pe).map_err(|_| INVALID)?;
    if !pe.starts_with(b"PE\0\0\x64\x86") || pe[23] & 0x20 != 0 || pe[24..26] != [0x0b, 0x02] {
        return Err(INVALID.into());
    }
    Ok(())
}
pub fn download(release: &Release, progress: &AtomicU64) -> Result<Download, String> {
    if !cfg!(all(windows, target_arch = "x86_64")) || !release.newer() || release.build != build() {
        return Err(UNSUPPORTED.into());
    }
    let asset = release.asset.as_ref().ok_or(INVALID)?;
    let target = std::env::current_exe().map_err(|_| DISK)?;
    let installed = release.build == Build::Installed;
    let exe_name = if installed {
        Build::Standard.filename()
    } else {
        build().filename()
    };
    if !target
        .file_name()
        .is_some_and(|n| n.eq_ignore_ascii_case(exe_name))
    {
        return Err(UNSUPPORTED.into());
    }
    crate::pictures::check_local(&target)?;
    let original = hash(&mut File::open(&target).map_err(|_| DISK)?).map_err(|_| DISK)?;
    let folder = if installed {
        std::env::temp_dir()
    } else {
        target.parent().ok_or(DISK)?.to_owned()
    };
    crate::pictures::check_local(&folder)?;
    let mut stage = tempfile::Builder::new()
        .prefix(".nsx-update-")
        .suffix(if installed { ".exe" } else { "" })
        .tempfile_in(folder)
        .map_err(|_| DISK)?;
    let file = stage.as_file_mut();
    transport::fetch(Some(asset.id), file, asset.size, progress)?;
    file.sync_all().map_err(|_| DISK)?;
    verify(file, asset)?;
    Ok(Arc::new(Package {
        installed,
        target,
        original,
        asset: asset.clone(),
        stage: stage.into_temp_path(),
    }))
}
struct Package {
    installed: bool,
    target: PathBuf,
    original: String,
    asset: Asset,
    stage: tempfile::TempPath,
}
impl std::fmt::Debug for Package {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Verified update")
    }
}
impl Prepared for Package {
    fn apply(&self) -> Result<(), String> {
        crate::pictures::check_local(&self.target)?;
        crate::pictures::check_local(&self.stage)?;
        if hash(&mut File::open(&self.target).map_err(|_| DISK)?).map_err(|_| DISK)?
            != self.original
        {
            return Err("This copy changed after the check. Reopen NoteStackX first.".into());
        }
        verify(
            &mut File::open(&self.stage).map_err(|_| INVALID)?,
            &self.asset,
        )?;
        if self.installed {
            let dir = self.target.parent().ok_or(DISK)?;
            #[cfg(windows)]
            let shared = nsx_platform::program_files()?.join("NoteStackX");
            #[cfg(not(windows))]
            let shared = std::path::PathBuf::new();
            let mut installer = std::process::Command::new(&self.stage);
            upgrade_args(&mut installer, dir, &shared);
            installer
                .spawn()
                .map_err(|_| "Could not start the verified setup. Use Release history.")?;
            return Ok(());
        }
        if managed(&self.target) {
            return Err("Installation changed. Restart NoteStackX before updating.".into());
        }
        replace(&self.target, &self.stage, |from, to| {
            fs::hard_link(from, to)
        })
    }
}

fn upgrade_args(cmd: &mut std::process::Command, dir: &Path, shared: &Path) {
    cmd.args(["upgrade", "--interactive"]);
    if dir.as_os_str().eq_ignore_ascii_case(shared.as_os_str()) {
        cmd.arg("--all-users");
    } else {
        cmd.arg("--dir").arg(dir);
    }
}

// Windows permits renaming the running image. A new hard link never
// overwrites a file that appeared at the target while it was being moved.
fn replace(
    target: &Path,
    stage: &Path,
    link: impl Fn(&Path, &Path) -> io::Result<()>,
) -> Result<(), String> {
    let dir = tempfile::Builder::new()
        .prefix("NoteStackX-backup-")
        .tempdir_in(target.parent().ok_or(DISK)?)
        .map_err(|_| DISK)?;
    let old = dir.path().join(target.file_name().ok_or(DISK)?);
    let dir = dir.keep(); // No automatic cleanup may delete the previous executable.
    if fs::rename(target, &old).is_err() {
        let _ = fs::remove_dir(&dir);
        return Err(
            "Windows could not move the running app. Download manually from Release history."
                .into(),
        );
    }
    if link(stage, target).is_err() {
        if matches!(target.try_exists(), Ok(false)) && fs::rename(&old, target).is_ok() {
            let _ = fs::remove_dir(&dir);
            return Err("Could not apply the update. The original was restored.".into());
        }
        return Err("Could not restore automatically. The original is in the NoteStackX-backup folder beside the app.".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn upgrades_preserve_scope_and_custom_directories() {
        let shared = Path::new(r"C:\Program Files\NoteStackX");
        for (dir, machine) in [
            (r"C:\program files\NoteStackX", true),
            (r"D:\User Apps\NoteStackX", false),
            (r"C:\Program Files\NoteStackX-old", false),
        ] {
            let mut cmd = std::process::Command::new("setup.exe");
            upgrade_args(&mut cmd, Path::new(dir), shared);
            let mut expected = vec!["upgrade", "--interactive"];
            if machine {
                expected.push("--all-users")
            } else {
                expected.extend(["--dir", dir])
            }
            assert_eq!(cmd.get_args().collect::<Vec<_>>(), expected);
        }
    }
    #[test]
    fn maintenance_marker_keeps_managed_builds_out_of_portable_updates() {
        let d = tempfile::tempdir().unwrap();
        let exe = d.path().join("NoteStackX.exe");
        assert!(!managed(&exe));
        let state = d.path().join(".setup");
        fs::create_dir(&state).unwrap();
        fs::write(state.join("receipt.json"), "{}").unwrap();
        assert!(managed(&exe));
    }
    #[test]
    fn verified_update_preserves_original_and_rolls_back_failures() {
        let d = tempfile::tempdir().unwrap();
        let target = d.path().join("NoteStackX.exe");
        let stage = d.path().join("update");
        fs::write(&target, b"old").unwrap();
        fs::write(&stage, b"new").unwrap();
        assert!(
            replace(&target, &stage, |_, _| Err(
                io::ErrorKind::PermissionDenied.into()
            ))
            .is_err()
        );
        assert_eq!(fs::read(&target).unwrap(), b"old");
        replace(&target, &stage, |a, b| fs::hard_link(a, b)).unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"new");
        let backup = fs::read_dir(d.path())
            .unwrap()
            .flatten()
            .find(|f| f.path().is_dir())
            .unwrap();
        assert_eq!(
            fs::read(backup.path().join("NoteStackX.exe")).unwrap(),
            b"old"
        );
    }
    #[test]
    fn wrong_digest_or_non_executable_is_refused() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("test.bin");
        fs::write(&path, [0u8; 256]).unwrap();
        let mut file = File::open(path).unwrap();
        let asset = Asset {
            id: 1,
            size: 256,
            sha256: hash(&mut file).unwrap(),
        };
        assert!(verify(&mut file, &asset).is_err());
        #[cfg(all(windows, target_arch = "x86_64"))]
        {
            let mut exe = File::open(std::env::current_exe().unwrap()).unwrap();
            let mut a = Asset {
                id: 2,
                size: exe.metadata().unwrap().len(),
                sha256: hash(&mut exe).unwrap(),
            };
            verify(&mut exe, &a).unwrap();
            a.sha256.clear();
            assert!(verify(&mut exe, &a).is_err());
        }
    }
    #[cfg(all(windows, target_arch = "x86_64"))]
    #[test]
    fn apply_to_running_disposable_copy() {
        use std::os::windows::process::CommandExt;
        let folder = tempfile::tempdir().unwrap();
        let copy = folder.path().join("NoteStackX.exe");
        fs::copy(std::env::current_exe().unwrap(), &copy).unwrap();
        // Run only the waiting test in the duplicate binary. The test runner
        // and any real application installation are never the target.
        let mut child = std::process::Command::new(&copy)
            .args(["--exact", "updates::tests::wait_in_copy", "--ignored"])
            .creation_flags(0x08000000)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let stage = tempfile::NamedTempFile::new_in(folder.path())
            .unwrap()
            .into_temp_path();
        fs::copy(&copy, &stage).unwrap();
        let mut file = File::open(&stage).unwrap();
        let digest = hash(&mut file).unwrap();
        let asset = Asset {
            id: 1,
            size: file.metadata().unwrap().len(),
            sha256: digest.clone(),
        };
        drop(file);
        let package = Package {
            installed: false,
            target: copy.clone(),
            original: digest,
            asset,
            stage,
        };
        let was_running = child.try_wait().unwrap().is_none();
        let result = package.apply();
        drop(child.stdin.take());
        assert!(child.wait().unwrap().success());
        assert!(was_running);
        result.unwrap();
        drop(package);
        assert!(copy.is_file());
        assert!(
            fs::read_dir(folder.path())
                .unwrap()
                .flatten()
                .any(|e| e.path().join("NoteStackX.exe").is_file())
        );
    }
    #[cfg(all(windows, target_arch = "x86_64"))]
    #[test]
    #[ignore = "Wait for the parent process in an isolated updater test"]
    fn wait_in_copy() {
        if std::env::current_exe().unwrap().file_name().unwrap() == "NoteStackX.exe" {
            let _ = io::stdin().read(&mut [0u8]);
        }
    }

    #[test]
    #[ignore = "Contacts the public GitHub release endpoint"]
    fn live_public_check() {
        match check() {
            Ok(_) => println!("Public release feed available"),
            Err(message) if message.starts_with("Public updates are unavailable") => {
                println!("Private or missing repository correctly reported as unavailable")
            }
            Err(message) => panic!("{message}"),
        }
    }
}
