use encoding_rs::WINDOWS_1252;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fmt;
use std::fs;
use std::io::{self, Write};
use std::path::Path;
use tempfile::NamedTempFile;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Encoding {
    #[default]
    Utf8,
    Utf8Bom,
    Utf16Le,
    Utf16Be,
    Windows1252,
}

impl fmt::Display for Encoding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Utf8 => "UTF-8",
            Self::Utf8Bom => "UTF-8 BOM",
            Self::Utf16Le => "UTF-16 LE",
            Self::Utf16Be => "UTF-16 BE",
            Self::Windows1252 => "Windows-1252",
        })
    }
}

impl std::str::FromStr for Encoding {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        [
            Self::Utf8,
            Self::Utf8Bom,
            Self::Utf16Le,
            Self::Utf16Be,
            Self::Windows1252,
        ]
        .into_iter()
        .find(|enc| s == enc.to_string())
        .ok_or_else(|| format!("Unknown encoding {s}"))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Ending {
    Lf,
    Crlf,
}

impl Default for Ending {
    fn default() -> Self {
        if cfg!(windows) { Self::Crlf } else { Self::Lf }
    }
}

impl fmt::Display for Ending {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Lf => "LF",
            Self::Crlf => "CRLF",
        })
    }
}

/// A fingerprint of the bytes on disk, before any text conversion.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stamp([u8; 32]);

impl fmt::Display for Stamp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for byte in self.0 {
            write!(f, "{byte:02x}")?;
        }
        Ok(())
    }
}

impl std::str::FromStr for Stamp {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        const INVALID: &str = "Invalid file fingerprint. Save a copy instead.";
        if s.len() != 64 || !s.is_ascii() {
            return Err(INVALID.into());
        }
        let mut bytes = [0; 32];
        for (i, byte) in bytes.iter_mut().enumerate() {
            *byte = u8::from_str_radix(&s[2 * i..2 * i + 2], 16).map_err(|_| INVALID)?;
        }
        Ok(Self(bytes))
    }
}

#[derive(Debug)]
pub struct Loaded {
    pub text: String,
    pub encoding: Encoding,
    pub ending: Ending,
    pub stamp: Stamp,
}

fn decode(bytes: &[u8]) -> Result<(String, Encoding), String> {
    let (data, encoding) = match bytes {
        [0xef, 0xbb, 0xbf, rest @ ..] => (rest, Encoding::Utf8Bom),
        [0xff, 0xfe, rest @ ..] => (rest, Encoding::Utf16Le),
        [0xfe, 0xff, rest @ ..] => (rest, Encoding::Utf16Be),
        _ => (bytes, Encoding::Utf8),
    };
    let text = match encoding {
        Encoding::Utf16Le | Encoding::Utf16Be => {
            let (pairs, tail) = data.as_chunks::<2>();
            if !tail.is_empty() {
                return Err("Incomplete UTF-16 character at end of file.".into());
            }
            let convert = if encoding == Encoding::Utf16Le {
                u16::from_le_bytes
            } else {
                u16::from_be_bytes
            };
            char::decode_utf16(pairs.iter().copied().map(convert))
                .collect::<Result<String, _>>()
                .map_err(|_| "Invalid UTF-16 text.")?
        }
        _ => match std::str::from_utf8(data) {
            Ok(s) => s.to_owned(),
            Err(_) if encoding == Encoding::Utf8 => {
                let legacy = WINDOWS_1252.decode_without_bom_handling(data).0;
                return Ok((legacy.into_owned(), Encoding::Windows1252));
            }
            Err(_) => return Err("Invalid UTF-8 text after the byte order mark.".into()),
        },
    };
    Ok((text, encoding))
}

fn normalize(text: String) -> String {
    if text.contains('\r') {
        text.replace("\r\n", "\n").replace('\r', "\n")
    } else {
        text
    }
}

pub fn load(path: &Path) -> Result<Loaded, String> {
    if !path.metadata().map_err(|e| e.to_string())?.is_file() {
        return Err("Only regular files can be opened.".into());
    }
    let bytes = fs::read(path).map_err(|e| e.to_string())?;
    let (text, encoding) = decode(&bytes)?;
    if text.contains('\0') {
        return Err("The file contains NUL characters and may be binary.".into());
    }
    let ending = match text.find('\n') {
        Some(i) if text[..i].ends_with('\r') => Ending::Crlf,
        Some(_) => Ending::Lf,
        None => Ending::default(),
    };
    Ok(Loaded {
        text: normalize(text),
        encoding,
        ending,
        stamp: Stamp(Sha256::digest(&bytes).into()),
    })
}

pub fn read_import(path: &Path) -> Result<(Vec<u8>, Stamp), String> {
    use std::io::Read;
    const LIMIT: u64 = 32 * 1024 * 1024;
    let file = fs::File::open(path).map_err(|e| e.to_string())?;
    let meta = file.metadata().map_err(|e| e.to_string())?;
    if !meta.is_file() || meta.len() > LIMIT {
        return Err("Choose a regular document up to 32 MiB.".into());
    }
    let mut bytes = Vec::new();
    file.take(LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > LIMIT {
        return Err("Document exceeds 32 MiB.".into());
    }
    let stamp = Stamp(Sha256::digest(&bytes).into());
    Ok((bytes, stamp))
}

/// Publish the complete export only when the chosen name is still unused.
pub fn export_new(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut tmp = NamedTempFile::new_in(path.parent().ok_or("Missing folder.")?)
        .map_err(|e| e.to_string())?;
    tmp.write_all(bytes).map_err(|e| e.to_string())?;
    tmp.as_file().sync_all().map_err(|e| e.to_string())?;
    tmp.persist_noclobber(path)
        .map_err(|e| format!("Choose a new export filename. {}", e.error))?;
    Ok(())
}

fn encode(text: &str, encoding: Encoding, ending: Ending) -> Result<Vec<u8>, String> {
    if text.contains('\0') {
        return Err("Cannot save text containing NUL characters.".into());
    }
    let mut text = normalize(text.to_owned());
    if ending == Ending::Crlf {
        text = text.replace('\n', "\r\n");
    }
    Ok(match encoding {
        Encoding::Utf8 if text.starts_with('\u{feff}') => {
            return Err("The first character would be lost. Choose UTF-8 BOM instead.".into());
        }
        Encoding::Utf8 => text.into_bytes(),
        Encoding::Utf8Bom => {
            let mut bytes = vec![0xef, 0xbb, 0xbf];
            bytes.extend_from_slice(text.as_bytes());
            bytes
        }
        Encoding::Utf16Le | Encoding::Utf16Be => {
            let convert = if encoding == Encoding::Utf16Le {
                u16::to_le_bytes
            } else {
                u16::to_be_bytes
            };
            std::iter::once(0xfeff)
                .chain(text.encode_utf16())
                .flat_map(convert)
                .collect()
        }
        Encoding::Windows1252 => {
            let (bytes, _, errors) = WINDOWS_1252.encode(&text);
            if errors {
                return Err(
                    "Some characters cannot be saved as Windows-1252. Choose UTF-8 to keep them."
                        .into(),
                );
            }
            if !bytes.is_ascii() && decode(&bytes)?.0 != text {
                return Err("These bytes would reopen as different text. Choose UTF-8.".into());
            }
            bytes.into_owned()
        }
    })
}

pub(super) fn fingerprint(path: &Path) -> io::Result<Stamp> {
    if !path.metadata()?.is_file() {
        return Err(io::Error::other("Not a regular file"));
    }
    let mut reader = fs::File::open(path)?;
    let mut hash = Sha256::new();
    io::copy(&mut reader, &mut hash)?;
    Ok(Stamp(hash.finalize().into()))
}
/// Missing or inaccessible documents count as changes.
pub fn changed(path: &Path, stamp: &Stamp) -> bool {
    !fingerprint(path).is_ok_and(|current| current == *stamp)
}

/// Pass None only when the user has approved replacing any existing contents.
pub fn save(
    path: &Path,
    text: &str,
    encoding: Encoding,
    ending: Ending,
    expected: Option<&Stamp>,
) -> Result<Stamp, String> {
    let bytes = encode(text, encoding, ending)?;
    // Follow an existing link without replacing the link with a regular file.
    let target = if path.is_symlink() {
        path.canonicalize().map_err(|e| e.to_string())?
    } else {
        path.to_owned()
    };
    let permissions = match target.metadata() {
        Ok(m) if !m.is_file() => return Err("Only regular files can be saved.".into()),
        Ok(m) if m.permissions().readonly() => return Err("The file is read-only.".into()),
        Ok(m) => Some(m.permissions()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e.to_string()),
    };
    let parent = target.parent().ok_or("Missing parent directory.")?;
    let mut temp = NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
    temp.write_all(&bytes).map_err(|e| e.to_string())?;
    if let Some(permissions) = permissions {
        temp.as_file()
            .set_permissions(permissions)
            .map_err(|e| e.to_string())?;
    }
    temp.as_file().sync_all().map_err(|e| e.to_string())?;
    if expected.is_some_and(|stamp| changed(&target, stamp)) {
        return Err("File changed on disk or is unavailable. Reload it or save a copy.".into());
    }
    temp.persist(&target).map_err(|e| e.error.to_string())?;
    #[cfg(unix)]
    if let Ok(dir) = fs::File::open(parent) {
        let _ = dir.sync_all();
    }
    Ok(Stamp(Sha256::digest(&bytes).into()))
}
