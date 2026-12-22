//! The desktop service holds one SessionLock for its lifetime. Writes alternate
//! between independent SQLite files so a damaged database still has a fallback.

use base64::{Engine as _, engine::general_purpose::STANDARD};
use directories::BaseDirs;
use nsx_platform::protection;

const ENVELOPE: &str = "dpapi-v1:";
use rusqlite::{Connection, OpenFlags, params};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tempfile::NamedTempFile;

const SLOTS: [&str; 2] = ["session.sqlite3", "session-backup.sqlite3"];
static ACCESS: Mutex<()> = Mutex::new(());

const PORTABLE_DIR: &str = "NoteStackX-data";

fn profile(
    exe: &Path,
    portable: bool,
    override_dir: Option<std::ffi::OsString>,
) -> Result<PathBuf, String> {
    if let Some(dir) = override_dir.filter(|s| !s.is_empty()) {
        return std::path::absolute(dir).map_err(|e| e.to_string());
    }
    let dir = exe.parent().ok_or("Cannot locate the editor folder.")?;
    if portable || dir.join("notestackx.portable").is_file() {
        return Ok(dir.join(PORTABLE_DIR));
    }
    BaseDirs::new()
        .map(|base| base.data_local_dir().join("NoteStackX"))
        .ok_or_else(|| "Could not locate your local data directory.".into())
}

pub fn data_dir() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|_| "Cannot locate the editor executable.")?;
    let path = profile(
        &exe,
        cfg!(feature = "portable"),
        std::env::var_os("NSX_DATA_DIR"),
    )?;
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(&path).map_err(|e| {
        format!("Cannot create the recovery folder. Move the app to a writable folder. {e}")
    })?;
    if cfg!(feature = "portable") {
        let metadata = path.symlink_metadata().map_err(|e| e.to_string())?;
        #[cfg(windows)]
        let redirected = std::os::windows::fs::MetadataExt::file_attributes(&metadata) & 0x400 != 0;
        #[cfg(not(windows))]
        let redirected = metadata.is_symlink();
        if redirected {
            return Err("Use a regular folder for portable recovery.".into());
        }
    }
    Ok(path)
}

#[derive(Debug)]
#[must_use = "Hold the lock for as long as this process uses session storage."]
pub struct SessionLock {
    file: File,
    dir: PathBuf,
}

impl SessionLock {
    /// Keep the profile selected at startup. A missing USB drive must never
    /// redirect the next checkpoint to another drive or the installed profile.
    pub fn directory(&self) -> Result<&Path, String> {
        let lost = "Recovery folder unavailable or changed. Save your notes separately and reconnect the original drive.";
        let current =
            same_file::Handle::from_path(self.dir.join("session.lock")).map_err(|_| lost)?;
        let held = self
            .file
            .try_clone()
            .and_then(same_file::Handle::from_file)
            .map_err(|_| lost)?;
        if current != held {
            return Err(lost.into());
        }
        Ok(&self.dir)
    }
    pub fn restore(&self) -> Result<Option<Checkpoint>, String> {
        let _guard = ACCESS.lock().map_err(|e| e.to_string())?;
        newest(self.directory()?)
    }
    pub fn persist(&self, json: &str, encryption: Option<bool>) -> Result<(), String> {
        let _guard = ACCESS.lock().map_err(|e| e.to_string())?;
        write_session(self.directory()?, json, encryption)
    }
    pub fn clear(&self) -> Result<(), String> {
        let _guard = ACCESS.lock().map_err(|e| e.to_string())?;
        clear_dir(self.directory()?)
    }
}

pub fn acquire_lock() -> Result<SessionLock, String> {
    try_acquire_lock()?.ok_or_else(|| "Another NoteStackX window is using recovery data.".into())
}

/// Only a competing owner should trigger inter-process activation.
pub fn try_acquire_lock() -> Result<Option<SessionLock>, String> {
    lock_in(&data_dir()?)
}

fn lock_in(dir: &Path) -> Result<Option<SessionLock>, String> {
    let file = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join("session.lock"))
        .map_err(|e| {
            format!("Cannot open recovery. Use a writable folder or reconnect your drive. {e}")
        })?;
    match file.try_lock() {
        Ok(()) => Ok(Some(SessionLock {
            file,
            dir: dir.to_owned(),
        })),
        Err(std::fs::TryLockError::WouldBlock) => Ok(None),
        Err(std::fs::TryLockError::Error(e)) => Err(format!("Cannot lock recovery data. {e}")),
    }
}

pub struct Checkpoint {
    slot: usize,
    generation: i64,
    pub json: String,
    pub encrypted: bool,
    pub mixed: bool,
    /// Another recovery file existed but could not be verified.
    pub degraded: bool,
}

fn checksum(generation: i64, json: &str) -> [u8; 32] {
    Sha256::new()
        .chain_update(generation.to_le_bytes())
        .chain_update(json.as_bytes())
        .finalize()
        .into()
}

fn read_slot(dir: &Path, slot: usize) -> Result<Option<Checkpoint>, String> {
    let path = dir.join(SLOTS[slot]);
    if !path.try_exists().map_err(|e| e.to_string())? {
        return Ok(None);
    }
    let conn = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NOFOLLOW,
    )
    .map_err(|e| e.to_string())?;
    let (generation, json, digest): (i64, String, Vec<u8>) = conn
        .query_row(
            "SELECT generation, payload, digest FROM session",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .map_err(|e| e.to_string())?;
    if generation < 1 || digest != checksum(generation, &json) {
        return Err("Recovery data is damaged.".into());
    }
    Ok(Some(Checkpoint {
        slot,
        generation,
        encrypted: json.starts_with(ENVELOPE),
        mixed: false,
        json,
        degraded: false,
    }))
}

fn newest(dir: &Path) -> Result<Option<Checkpoint>, String> {
    let mut best: Option<Checkpoint> = None;
    let mut error = None;
    let mut mixed = false;
    for slot in 0..SLOTS.len() {
        let entry = read_slot(dir, slot);
        if let (Ok(Some(next)), Some(prev)) = (&entry, &best) {
            mixed = prev.encrypted != next.encrypted;
        }
        match entry {
            Ok(Some(next))
                if best.as_ref().is_some_and(|prev| {
                    prev.generation == next.generation && prev.json != next.json
                }) =>
            {
                return Err("Conflicting recovery copies. Existing files preserved.".into());
            }
            Ok(Some(next))
                if best
                    .as_ref()
                    .is_none_or(|prev| prev.generation < next.generation) =>
            {
                best = Some(next);
            }
            Err(e) => error = Some(e),
            _ => {}
        }
    }
    match (best, error) {
        (None, Some(e)) => Err(format!(
            "No readable session. Existing recovery files preserved. {e}"
        )),
        (Some(mut checkpoint), error) => {
            // Verify generation and digest on the stored envelope first.
            // A locked newest generation must never fall back to an older
            // readable session and then overwrite the locked generation.
            if let Some(payload) = checkpoint.json.strip_prefix(ENVELOPE) {
                let bytes = STANDARD
                    .decode(payload)
                    .map_err(|_| "Invalid recovery envelope.")?;
                let plain = protection::unprotect(&bytes, checkpoint.generation)?;
                checkpoint.json = String::from_utf8(plain).map_err(|_| "Invalid recovery text.")?;
            }
            checkpoint.mixed = mixed;
            checkpoint.degraded = error.is_some() || mixed;
            Ok(Some(checkpoint))
        }
        (None, None) => Ok(None),
    }
}

pub fn restore() -> Result<Option<String>, String> {
    Ok(restore_with_status()?.map(|c| c.json))
}

pub fn restore_with_status() -> Result<Option<Checkpoint>, String> {
    let _guard = ACCESS.lock().map_err(|e| e.to_string())?;
    newest(&data_dir()?)
}

pub fn persist(json: &str) -> Result<(), String> {
    let _guard = ACCESS.lock().map_err(|e| e.to_string())?;
    write_checkpoint(&data_dir()?, json)
}

pub fn persist_session(json: &str, encrypted: bool) -> Result<(), String> {
    let _guard = ACCESS.lock().map_err(|e| e.to_string())?;
    write_session(&data_dir()?, json, Some(encrypted))
}

fn write_checkpoint(dir: &Path, json: &str) -> Result<(), String> {
    write_session(dir, json, None)
}

fn write_session(dir: &Path, json: &str, requested: Option<bool>) -> Result<(), String> {
    serde_json::from_str::<serde::de::IgnoredAny>(json).map_err(|e| e.to_string())?;
    let old = newest(dir)?;
    let was_encrypted = old.as_ref().is_some_and(|c| c.encrypted);
    let encrypted = requested.unwrap_or(was_encrypted);
    let migrate = encrypted != was_encrypted || old.as_ref().is_some_and(|c| c.mixed);
    if !migrate && old.as_ref().is_some_and(|c| c.json == json && !c.degraded) {
        return Ok(());
    }
    let slot = old.as_ref().map_or(0, |c| 1 - c.slot);
    let generation = old.as_ref().map_or(0, |c| c.generation);
    drop(old);
    // On a transition both recovery slots must use the requested mode.
    // Replace the inactive slot first. A restart after an interrupted
    // transition detects mixed slots and retries on the next checkpoint.
    for i in 0..=usize::from(migrate) {
        let next = generation
            .checked_add(i as i64 + 1)
            .ok_or("Recovery generation overflow.")?;
        if encrypted {
            let blob = protection::protect(json.as_bytes(), next)?;
            let mut payload = ENVELOPE.to_owned();
            STANDARD.encode_string(blob, &mut payload);
            write_slot(dir, slot ^ i, next, &payload)?;
        } else {
            write_slot(dir, slot ^ i, next, json)?;
        }
    }
    Ok(())
}

fn write_slot(dir: &Path, slot: usize, generation: i64, json: &str) -> Result<(), String> {
    // Build the replacement off to the side. SQLite never modifies either
    // existing checkpoint, even if the target contains a corrupt header.
    let temp = NamedTempFile::new_in(dir).map_err(|e| e.to_string())?;
    {
        let conn = Connection::open(temp.path()).map_err(|e| e.to_string())?;
        conn.execute_batch(
            "PRAGMA journal_mode=MEMORY;
             CREATE TABLE session(generation INTEGER, payload TEXT, digest BLOB) STRICT;",
        )
        .map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO session VALUES (?1, ?2, ?3)",
            params![generation, json, checksum(generation, json).as_slice()],
        )
        .map_err(|e| e.to_string())?;
    }
    temp.as_file().sync_all().map_err(|e| e.to_string())?;
    temp.persist(dir.join(SLOTS[slot]))
        .map_err(|e| e.error.to_string())?;
    #[cfg(unix)]
    File::open(dir)
        .and_then(|d| d.sync_all())
        .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn clear() -> Result<(), String> {
    let _guard = ACCESS.lock().map_err(|e| e.to_string())?;
    clear_dir(&data_dir()?)
}

fn clear_dir(dir: &Path) -> Result<(), String> {
    let mut result = Ok(());
    for slot in SLOTS {
        if let Err(e) = fs::remove_file(dir.join(slot))
            && e.kind() != std::io::ErrorKind::NotFound
        {
            result = Err(e.to_string());
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn portable_follows_executable_and_preserves_marker_and_override() {
        let tmp = tempdir().unwrap();
        let dir = tmp.path();
        let exe = dir.join("Renamed.exe");
        assert_eq!(
            profile(&exe, true, None).unwrap(),
            dir.join("NoteStackX-data")
        );
        assert_ne!(profile(&exe, false, None).unwrap(), dir.join(PORTABLE_DIR));
        fs::write(dir.join("notestackx.portable"), []).unwrap();
        assert_eq!(profile(&exe, false, None).unwrap(), dir.join(PORTABLE_DIR));
        assert_eq!(
            profile(&exe, true, Some(dir.join("isolated").into_os_string())).unwrap(),
            dir.join("isolated")
        );
    }

    #[test]
    fn replaced_drive_cannot_redirect_session_writes_or_cleanup() {
        let tmp = tempdir().unwrap();
        let dir = tmp.path().join("profile");
        fs::create_dir(&dir).unwrap();
        let lock = lock_in(&dir).unwrap().unwrap();
        lock.persist("{}", None).unwrap();
        assert_eq!(lock.restore().unwrap().unwrap().json, "{}");
        fs::rename(dir.join("session.lock"), dir.join("disconnected.lock")).unwrap();
        assert!(lock.persist("[]", None).is_err());
        assert!(!dir.join("session.lock").exists());
        let other = lock_in(&dir).unwrap().unwrap();
        assert!(lock.persist("[]", None).is_err());
        assert!(lock.clear().is_err());
        assert_eq!(other.restore().unwrap().unwrap().json, "{}");
    }

    #[cfg(windows)]
    #[test]
    fn encrypted_transition_rotates_both_slots_and_protects_history() {
        let temp = tempdir().unwrap();
        let dir = temp.path();
        let json = r#"{"archive":["secret sample"],"tabs":["draft test"]}"#;
        write_checkpoint(dir, "[]").unwrap();
        write_checkpoint(dir, json).unwrap();
        write_session(dir, json, Some(true)).unwrap();
        for (slot, name) in SLOTS.iter().enumerate() {
            assert!(read_slot(dir, slot).unwrap().unwrap().encrypted);
            let stored = fs::read(dir.join(name)).unwrap();
            for phrase in ["secret sample", "draft test"] {
                assert!(!stored.windows(phrase.len()).any(|w| w == phrase.as_bytes()));
            }
        }
        let current = newest(dir).unwrap().unwrap();
        assert_eq!(current.json, json);
        assert!(!current.degraded);
        fs::write(dir.join(SLOTS[current.slot]), b"broken").unwrap();
        assert_eq!(newest(dir).unwrap().unwrap().json, json);
        write_checkpoint(dir, "[3]").unwrap();
        assert!(newest(dir).unwrap().unwrap().encrypted);
        write_session(dir, "[3]", Some(false)).unwrap();
        for slot in 0..2 {
            assert!(!read_slot(dir, slot).unwrap().unwrap().encrypted);
        }
    }

    #[cfg(windows)]
    #[test]
    fn interrupted_migration_retries_even_when_the_text_is_unchanged() {
        let temp = tempdir().unwrap();
        let dir = temp.path();
        write_checkpoint(dir, "[0]").unwrap();
        let old = fs::read(dir.join(SLOTS[0])).unwrap();
        write_session(dir, "[1]", Some(true)).unwrap();
        fs::write(dir.join(SLOTS[0]), old).unwrap();
        let c = newest(dir).unwrap().unwrap();
        assert!(c.encrypted && c.mixed && c.degraded);
        write_session(dir, "[1]", Some(true)).unwrap();
        let c = newest(dir).unwrap().unwrap();
        assert!(c.encrypted && !c.mixed && !c.degraded);
    }

    #[test]
    fn unreadable_envelope_never_downgrades_or_overwrites() {
        let temp = tempdir().unwrap();
        let dir = temp.path();
        write_checkpoint(dir, "[]").unwrap();
        write_slot(dir, 1, 2, "dpapi-v1:YWJj").unwrap();
        assert!(newest(dir).is_err());
        assert!(write_session(dir, "[1]", Some(false)).is_err());
        assert_eq!(read_slot(dir, 1).unwrap().unwrap().generation, 2);
    }

    #[test]
    fn lock_excludes_another_owner_and_releases_on_drop() {
        let dir = tempdir().unwrap();
        let lock = lock_in(dir.path()).unwrap().unwrap();
        assert!(lock_in(dir.path()).unwrap().is_none());
        drop(lock);
        assert!(lock_in(dir.path()).unwrap().is_some());
        assert!(lock_in(&dir.path().join("missing")).is_err());
    }

    #[test]
    fn newest_checkpoint_recovers_even_if_other_database_is_corrupt() {
        let temp = tempdir().unwrap();
        let dir = temp.path();
        assert!(newest(dir).unwrap().is_none());
        write_checkpoint(dir, "[1]").unwrap();
        write_checkpoint(dir, "[2]").unwrap();
        write_checkpoint(dir, "[2]").unwrap();
        assert!(write_checkpoint(dir, "{").is_err());
        let latest = newest(dir).unwrap().unwrap();
        assert_eq!(latest.generation, 2);
        assert!(!latest.degraded);
        assert_eq!(latest.json, "[2]");
        fs::write(dir.join(SLOTS[latest.slot]), b"broken").unwrap();
        let fallback = newest(dir).unwrap().unwrap();
        assert_eq!(fallback.json, "[1]");
        assert!(fallback.degraded);
        write_checkpoint(dir, "[3]").unwrap();
        let recovered = newest(dir).unwrap().unwrap();
        assert_eq!(recovered.json, "[3]");
        assert!(!recovered.degraded);
        clear_dir(dir).unwrap();
        assert!(newest(dir).unwrap().is_none());
    }

    #[test]
    fn conflicting_generations_are_preserved_instead_of_guessing() {
        let first = tempdir().unwrap();
        let second = tempdir().unwrap();
        write_checkpoint(first.path(), "[1]").unwrap();
        write_checkpoint(second.path(), "[2]").unwrap();
        let primary = first.path().join(SLOTS[0]);
        let backup = first.path().join(SLOTS[1]);
        fs::copy(second.path().join(SLOTS[0]), &backup).unwrap();
        let before = [fs::read(&primary).unwrap(), fs::read(&backup).unwrap()];
        assert!(newest(first.path()).is_err());
        assert!(write_checkpoint(first.path(), "[3]").is_err());
        assert_eq!(
            before,
            [fs::read(primary).unwrap(), fs::read(backup).unwrap()]
        );
    }

    #[test]
    fn failed_replacement_leaves_last_good_slot_unchanged() {
        let temp = tempdir().unwrap();
        let dir = temp.path();
        write_checkpoint(dir, "[1]").unwrap();
        let before = fs::read(dir.join(SLOTS[0])).unwrap();
        fs::create_dir(dir.join(SLOTS[1])).unwrap();
        assert!(write_checkpoint(dir, "[2]").is_err());
        assert_eq!(newest(dir).unwrap().unwrap().json, "[1]");
        assert_eq!(before, fs::read(dir.join(SLOTS[0])).unwrap());
        assert_eq!(fs::read_dir(dir).unwrap().count(), 2);
    }

    #[test]
    fn invalid_checksum_blocks_overwrite_when_no_backup_exists() {
        let temp = tempdir().unwrap();
        let dir = temp.path();
        write_checkpoint(dir, "[1]").unwrap();
        let path = dir.join(SLOTS[0]);
        Connection::open(&path)
            .unwrap()
            .execute("UPDATE session SET payload='[2]'", [])
            .unwrap();
        let before = fs::read(&path).unwrap();
        assert!(newest(dir).is_err());
        assert!(write_checkpoint(dir, "[3]").is_err());
        assert_eq!(before, fs::read(path).unwrap());
    }
}
