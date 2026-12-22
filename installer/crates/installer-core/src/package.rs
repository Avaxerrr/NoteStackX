use crate::Config;
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::{self, Read, Seek, SeekFrom, Write};

const MAGIC: &[u8; 8] = b"RSSETUP1";
const TRAILER: u64 = 56;
pub const MAX_TOTAL: u64 = 2 * 1024 * 1024 * 1024;
const MAX_INDEX: u64 = 4 * 1024 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub bytes: u64,
    pub sha256: String,
}
pub fn hash(mut src: impl Read) -> Result<Entry> {
    let mut sum = Sha256::new();
    let bytes = io::copy(&mut src, &mut sum)?;
    Ok(Entry {
        bytes,
        sha256: format!("{:x}", sum.finalize()),
    })
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub config: Config,
    pub entries: Vec<Entry>,
}

impl Manifest {
    pub fn total(&self) -> u64 {
        self.entries.iter().map(|e| e.bytes).sum()
    }
    pub fn validate(&self) -> Result<()> {
        self.config.validate()?;
        ensure!(
            self.config.payload.files.len() == self.entries.len(),
            "Missing package files"
        );
        ensure!(
            self.entries.iter().all(|e| e.bytes <= MAX_TOTAL
                && e.sha256.len() == 64
                && e.sha256.bytes().all(|b| b.is_ascii_hexdigit()))
                && self.total() <= MAX_TOTAL,
            "Invalid package size or digest"
        );
        Ok(())
    }
}

pub struct Package {
    pub index: Manifest,
    pub offset: u64,
    pub compressed: u64,
}

// Runtime PE | zstd stream of concatenated files | JSON manifest | two
// little-endian lengths | SHA-256 over stream, manifest and lengths | magic.
fn digest(file: &mut (impl Read + Seek), start: u64, len: u64) -> Result<[u8; 32]> {
    file.seek(SeekFrom::Start(start))?;
    let mut hasher = Sha256::new();
    ensure!(
        io::copy(&mut file.take(len), &mut hasher)? == len,
        "Truncated package"
    );
    Ok(hasher.finalize().into())
}
pub fn seal(file: &mut (impl Read + Write + Seek), offset: u64, index: &Manifest) -> Result<()> {
    index.validate()?;
    let compressed = file
        .stream_position()?
        .checked_sub(offset)
        .context("Invalid offset")?;
    let json = serde_json::to_vec(index)?;
    let size = json.len() as u64;
    ensure!(size <= MAX_INDEX, "Manifest too large");
    file.write_all(&json)?;
    file.write_all(&compressed.to_le_bytes())?;
    file.write_all(&size.to_le_bytes())?;
    let sum = digest(file, offset, compressed + size + 16)?;
    file.write_all(&sum)?;
    file.write_all(MAGIC)?;
    Ok(())
}
pub fn read_package(file: &mut (impl Read + Seek)) -> Result<Package> {
    let end = file.seek(SeekFrom::End(0))?;
    ensure!(end >= TRAILER, "Missing installer payload");
    file.seek(SeekFrom::End(-(TRAILER as i64)))?;
    let mut footer = [0; TRAILER as usize];
    file.read_exact(&mut footer)?;
    ensure!(
        &footer[48..] == MAGIC,
        "Missing package. Run a generated setup executable."
    );
    let compressed = u64::from_le_bytes(footer[..8].try_into()?);
    let size = u64::from_le_bytes(footer[8..16].try_into()?);
    ensure!(
        size <= MAX_INDEX
            && compressed <= MAX_TOTAL + 16 * 1024 * 1024
            && end >= TRAILER + compressed + size,
        "Invalid package lengths"
    );
    let offset = end - TRAILER - compressed - size;
    ensure!(
        digest(file, offset, compressed + size + 16)? == footer[16..48],
        "Package integrity check failed"
    );
    file.seek(SeekFrom::Start(offset + compressed))?;
    let mut json = vec![0; size as usize];
    file.read_exact(&mut json)?;
    let index: Manifest = serde_json::from_slice(&json)?;
    index.validate()?;
    Ok(Package {
        index,
        offset,
        compressed,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    #[test]
    fn reject_invalid_trailer_lengths() {
        let mut f = vec![255; 48];
        f.extend(MAGIC);
        assert!(read_package(&mut Cursor::new(f)).is_err());
        assert!(read_package(&mut Cursor::new([0; 4])).is_err());
    }
}
