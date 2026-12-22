//! Import only on an explicit drop, insert or paste. The note itself is
//! still saved separately. A sidecar must never replace an existing file.
use std::{
    io::Write,
    path::{Component, Path},
};

fn portable_name(dir: &Path, source: &Path) -> Option<String> {
    let root = dir.canonicalize().ok()?;
    let path = source.canonicalize().ok()?;
    let mut parts = Vec::new();
    for part in path.strip_prefix(root).ok()?.components() {
        let Component::Normal(value) = part else {
            return None;
        };
        let name = value.to_str()?;
        if !name
            .chars()
            .all(|c| c.is_alphanumeric() || "-_. ".contains(c))
        {
            return None;
        }
        parts.push(name.replace(' ', "%20"));
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}

pub fn attach_picture(
    note: &Path,
    source: Option<&Path>,
    data: &[u8],
    ext: &str,
) -> Result<String, String> {
    if !matches!(ext, "png" | "jpg" | "jpeg" | "webp" | "gif" | "svg")
        || data.is_empty()
        || data.len() > 4 * 1024 * 1024
    {
        return Err("Unsupported picture or picture exceeds 4 MiB.".into());
    }
    let dir = note
        .parent()
        .ok_or("Save the note in a local folder first.")?;
    let dir = if dir.as_os_str().is_empty() {
        Path::new(".")
    } else {
        dir
    };
    if dir.to_string_lossy().starts_with("\\\\") || dir.to_string_lossy().starts_with("//") {
        return Err("Choose a local folder for pictures.".into());
    }
    if let Some(source) = source
        && let Some(name) = portable_name(dir, source)
    {
        return Ok(name);
    }
    let mut tmp = tempfile::NamedTempFile::new_in(dir)
        .map_err(|_| "Cannot add pictures in the note folder.")?;
    tmp.write_all(data)
        .and_then(|()| tmp.as_file().sync_all())
        .map_err(|_| "Could not write picture.")?;
    for i in 1..=10000 {
        let name = format!("picture-{i}.{ext}");
        match tmp.persist_noclobber(dir.join(&name)) {
            Ok(_) => return Ok(name),
            Err(e) if e.error.kind() == std::io::ErrorKind::AlreadyExists => tmp = e.file,
            Err(_) => return Err("Could not store the picture beside the note.".into()),
        }
    }
    Err("No free picture name in this folder.".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    #[test]
    fn picture_sidecars_never_overwrite_and_local_images_reuse_relative_paths() {
        let tmp = tempfile::tempdir().unwrap();
        let note = tmp.path().join("note.md");
        let first = tmp.path().join("picture-1.png");
        fs::write(&first, b"original").unwrap();
        let name = attach_picture(&note, None, b"new", "png").unwrap();
        assert_eq!(name, "picture-2.png");
        assert_eq!(fs::read(first).unwrap(), b"original");
        assert_eq!(fs::read(tmp.path().join(name)).unwrap(), b"new");
        fs::create_dir(tmp.path().join("figures")).unwrap();
        let file = tmp.path().join("figures/plan 2.jpg");
        fs::write(&file, b"two").unwrap();
        assert_eq!(
            attach_picture(&note, Some(&file), b"two", "jpg").unwrap(),
            "figures/plan%202.jpg"
        );
        assert!(attach_picture(&note, None, b"data", "../").is_err());
    }
}
