//! Advisory polling on a worker thread. Never authorize saving from this
//! cache. A save always compares the original, complete byte fingerprint.
use crate::documents::{Stamp, fingerprint};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, Instant, SystemTime},
};

const SMALL_FILE: u64 = 64 * 1024;
const VERIFY_AGAIN: Duration = Duration::from_secs(30);

#[derive(Default)]
pub struct DiskProbe(Mutex<Option<Seen>>);
struct Seen {
    path: PathBuf,
    bytes: u64,
    modified: SystemTime,
    expected: Stamp,
    different: bool,
    observed: Instant,
}

impl DiskProbe {
    pub fn changed(&self, path: &Path, expected: &Stamp) -> Result<bool, String> {
        #[cfg(windows)]
        {
            use std::path::{Component, Prefix};
            // Background checks must not contact an explicitly remote server.
            if matches!(path.components().next(),Some(Component::Prefix(p))
                if matches!(p.kind(),Prefix::UNC(..)|Prefix::VerbatimUNC(..)))
            {
                return Ok(false);
            }
        }
        let meta = fs::metadata(path).map_err(|e| e.to_string())?;
        if !meta.is_file() {
            return Err("No regular file at this path".into());
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            // OFFLINE, RECALL_ON_OPEN, RECALL_ON_DATA_ACCESS. Never download
            // cloud-only content just to decide whether to show the indicator.
            if meta.file_attributes() & (0x1000 | 0x40000 | 0x400000) != 0 {
                return Err("The file is offline".into());
            }
        }
        let modified = meta.modified().map_err(|e| e.to_string())?;
        let bytes = meta.len();
        if bytes <= SMALL_FILE {
            return fingerprint(path)
                .map(|stamp| stamp != *expected)
                .map_err(|e| e.to_string());
        }
        let mut cached = self.0.lock().map_err(|e| e.to_string())?;
        if let Some(last) = cached.as_ref()
            && last.expected == *expected
            && last.path == path
            && last.bytes == bytes
            && last.modified == modified
            && last.observed.elapsed() < VERIFY_AGAIN
        {
            return Ok(last.different);
        }
        let stamp = fingerprint(path).map_err(|e| e.to_string())?;
        let different = stamp != *expected;
        *cached = Some(Seen {
            path: path.to_owned(),
            bytes,
            modified,
            expected: expected.clone(),
            different,
            observed: Instant::now(),
        });
        Ok(different)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Encoding, Ending, save};
    #[test]
    fn changed_file_missing_file_and_return_to_original() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sample.txt");
        let watch = DiskProbe::default();
        fs::write(&path, "first").unwrap();
        let original = fingerprint(&path).unwrap();
        assert!(!watch.changed(&path, &original).unwrap());
        let time = path.metadata().unwrap().modified().unwrap();
        fs::write(&path, "other").unwrap();
        fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(time)
            .unwrap();
        assert!(watch.changed(&path, &original).unwrap());
        fs::remove_file(&path).unwrap();
        assert!(watch.changed(&path, &original).is_err());
        fs::write(&path, "first").unwrap();
        assert!(!watch.changed(&path, &original).unwrap());
    }
    #[test]
    fn cached_checks_never_authorize_overwrites() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sample.txt");
        let watch = DiskProbe::default();
        let text = "x".repeat(SMALL_FILE as usize + 1);
        fs::write(&path, &text).unwrap();
        let original = fingerprint(&path).unwrap();
        let time = path.metadata().unwrap().modified().unwrap();
        assert!(!watch.changed(&path, &original).unwrap());
        assert!(!watch.changed(&path, &original).unwrap());
        let newer = "y".repeat(text.len());
        fs::write(&path, &newer).unwrap();
        fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(time)
            .unwrap();
        assert!(save(&path, "mine", Encoding::Utf8, Ending::Lf, Some(&original)).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), newer);
        watch.0.lock().unwrap().as_mut().unwrap().observed -= VERIFY_AGAIN;
        assert!(watch.changed(&path, &original).unwrap());
        let saved = fingerprint(&path).unwrap();
        assert!(!watch.changed(&path, &saved).unwrap());
    }
}
