//! Files are staged on the destination volume. A durable journal precedes
//! the first replacement. The old receipt is authoritative until commit.
use crate::engine::*;
use crate::local::wide;
use anyhow::{Context, Result, bail, ensure};
use installer_core::{Entry, hash};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::{self, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    old: Option<Receipt>,
    new: Option<Receipt>,
    before: BTreeMap<String, Entry>,
    after: BTreeMap<String, Entry>,
    pub warnings: Vec<String>,
    stage: String,
    existed: bool,
}
impl Plan {
    pub fn operations(&self) -> Vec<&str> {
        let Some(r) = &self.new else {
            return vec!["remove_owned_files", "remove_registration"];
        };
        let mut ops = vec!["verify_package", "install_files", "register_uninstaller"];
        if r.options.start_menu {
            ops.push("start_menu_shortcut")
        }
        if r.options.desktop {
            ops.push("desktop_shortcut")
        }
        if r.options.associations {
            ops.push("register_open_with")
        }
        ops
    }
    fn stage(&self, dir: &Path) -> PathBuf {
        dir.join(&self.stage)
    }
}
fn expected(r: &Receipt) -> Result<BTreeMap<String, Entry>> {
    let mut files: BTreeMap<_, _> = r
        .files()
        .map(|(path, e)| (path.to_owned(), e.clone()))
        .collect();
    files.insert(RECEIPT.into(), hash(serde_json::to_vec(r)?.as_slice())?);
    Ok(files)
}

pub fn plan(
    engine: &Engine,
    old: Option<Receipt>,
    new: Option<Receipt>,
    action: Action,
) -> Result<Plan> {
    let mut before = BTreeMap::new();
    let mut warnings = vec![];
    let dir = &engine.dir;
    let after = new.as_ref().map(expected).transpose()?.unwrap_or_default();
    if let Some(r) = &old {
        for (name, entry) in expected(r)? {
            if let Some(found) = fingerprint(&dir.join(&name))? {
                if found != entry {
                    if !after.contains_key(&name) {
                        warnings.push(format!("Preserved modified file: {name}"));
                        continue;
                    }
                    ensure!(
                        action == Action::Repair,
                        "Modified file: {name}. Repair the original installation before upgrading."
                    );
                }
                before.insert(name, found);
            }
        }
    }
    for name in after.keys() {
        ensure!(
            before.contains_key(name) || !dir.join(name).try_exists()?,
            "An unrelated file exists at {name}"
        );
    }
    Ok(Plan {
        old,
        new,
        before,
        after,
        warnings,
        stage: String::new(),
        existed: dir.exists(),
    })
}

fn write_file(path: &Path, mut reader: impl Read, entry: &Entry) -> Result<()> {
    fs::create_dir_all(path.parent().unwrap())?;
    let mut f = File::create_new(path)?;
    ensure!(
        io::copy(&mut reader, &mut f)? == entry.bytes,
        "Truncated file"
    );
    f.sync_all()?;
    drop(f);
    ensure!(
        hash(File::open(path)?)? == *entry,
        "Staged file failed verification"
    );
    Ok(())
}
fn stage_new(engine: &Engine, p: &Plan, base: &Path, progress: &Progress) -> Result<()> {
    let Some(r) = &p.new else { return Ok(()) };
    let mut src = File::open(&engine.source)?;
    src.seek(SeekFrom::Start(engine.pkg.offset))?;
    let mut stream = zstd::Decoder::new((&mut src).take(engine.pkg.compressed))?;
    stream.window_log_max(26)?;
    let mut done = 0;
    for (name, entry) in r.index.config.payload.files.iter().zip(&r.index.entries) {
        progress(
            10 + ((done * 52) / r.index.total().max(1)) as u32,
            "Verifying application files",
        )?;
        write_file(&base.join(name), (&mut stream).take(entry.bytes), entry)?;
        done += entry.bytes;
    }
    ensure!(
        stream.read(&mut [0])? == 0,
        "Unexpected trailing package data"
    );
    drop(stream);
    src.rewind()?;
    write_file(&base.join(MAINTENANCE), src, &r.setup)?;
    write_file(
        &base.join(RECEIPT),
        serde_json::to_vec(r)?.as_slice(),
        &p.after[RECEIPT],
    )?;
    Ok(())
}

fn move_file(from: &Path, to: &Path) -> Result<()> {
    check_tree(from)?;
    check_tree(to)?;
    fs::create_dir_all(to.parent().unwrap())?;
    // SAFETY: terminated paths on the same volume. MoveFileW refuses to
    // overwrite a destination created after the preflight check.
    if unsafe {
        windows_sys::Win32::Storage::FileSystem::MoveFileW(wide(from).as_ptr(), wide(to).as_ptr())
    } == 0
    {
        return Err(io::Error::last_os_error().into());
    }
    Ok(())
}
fn prune(dir: &Path, paths: impl Iterator<Item = String>) {
    let mut folders = BTreeSet::new();
    for name in paths {
        let path = dir.join(name);
        for parent in path.ancestors().skip(1).take_while(|&p| p != dir) {
            folders.insert(parent.to_owned());
        }
    }
    for folder in folders.into_iter().rev() {
        let _ = fs::remove_dir(folder);
    }
}

pub fn interrupted_dir(work: &Path) -> Result<Option<PathBuf>> {
    let file = work.join("pending.json");
    if !file.try_exists()? {
        return Ok(None);
    }
    let p: Plan = read_json(&file)?;
    Ok(p.old.or(p.new).map(|r| r.dir))
}

// A running maintenance image cannot be deleted until Windows unmaps it.
// Only collect the content-addressed installer image, never unrelated files.
pub fn clean_retired(work: &Path) {
    let Ok(files) = fs::read_dir(work) else {
        return;
    };
    for file in files.flatten() {
        let name = file.file_name();
        let Some(digest) = name
            .to_str()
            .and_then(|n| n.strip_prefix("retired-"))
            .and_then(|s| s.strip_suffix(".tmp"))
        else {
            continue;
        };
        if digest.len() == 64
            && let Ok(Some(entry)) = fingerprint(&file.path())
            && entry.sha256 == digest
        {
            let _ = fs::remove_file(file.path());
        }
    }
}

fn finish(engine: &Engine, p: &Plan, rollback: bool) -> Vec<String> {
    let dir = &engine.dir;
    let stage = p.stage(dir);
    let mut warnings = p.warnings.clone();
    for (sub, files) in [("old", &p.before), ("new", &p.after)] {
        let base = stage.join(sub);
        for (name, entry) in files {
            let file = base.join(name);
            if let Ok(Some(found)) = fingerprint(&file)
                && &found == entry
                && fs::remove_file(&file).is_err()
            {
                // Windows may keep the currently running maintenance image
                // mapped until this process exits. Keep it outside the app.
                if name != MAINTENANCE
                    || move_file(
                        &file,
                        &engine.work().join(format!("retired-{}.tmp", entry.sha256)),
                    )
                    .is_err()
                {
                    warnings.push("A locked backup remains in the setup staging folder.".into());
                }
            }
        }
        prune(&base, files.keys().cloned());
        let _ = fs::remove_dir(base);
    }
    let _ = fs::remove_dir(stage);
    prune(dir, p.before.keys().chain(p.after.keys()).cloned());
    if (rollback && !p.existed) || (!rollback && p.new.is_none()) {
        let _ = fs::remove_dir(dir);
    }
    warnings
}

pub fn recover(engine: &Engine) -> Result<()> {
    let journal = engine.work().join("pending.json");
    let p: Plan = read_json(&journal)?;
    let dir = &engine.dir;
    ensure!(
        p.stage.starts_with(".rs-stage-") && installer_core::safe_component(&p.stage),
        "Invalid staging folder"
    );
    for r in p.old.iter().chain(&p.new) {
        r.validate(&engine.app().id, dir)?;
    }
    let old = p
        .old
        .as_ref()
        .map(expected)
        .transpose()?
        .unwrap_or_default();
    ensure!(
        p.before.keys().all(|k| old.contains_key(k))
            && p.after
                == p.new
                    .as_ref()
                    .map(expected)
                    .transpose()?
                    .unwrap_or_default(),
        "Invalid rollback manifest"
    );
    let stage = p.stage(dir);
    check_tree(&stage)?;
    ensure!(stage.is_dir(), "Recovery staging directory is missing");
    for (name, entry) in &p.after {
        let current = dir.join(name);
        let staged = stage.join("new").join(name);
        if !staged.try_exists()?
            && let Some(found) = fingerprint(&current)?
        {
            if p.before.get(name) == Some(&found) && !stage.join("old").join(name).exists() {
                continue;
            }
            ensure!(
                found == *entry,
                "A changed file requires manual recovery. Backups preserved."
            );
            move_file(&current, &staged)?;
        }
    }
    for (name, entry) in &p.before {
        let saved = stage.join("old").join(name);
        let current = dir.join(name);
        if saved.try_exists()? {
            ensure!(
                fingerprint(&saved)?.as_ref() == Some(entry),
                "Damaged backup. No recovery files removed."
            );
            move_file(&saved, &current)?;
        }
        ensure!(
            fingerprint(&current)?.as_ref() == Some(entry),
            "Missing original. Recovery files preserved."
        );
    }
    engine.host.sync(p.new.as_ref(), p.old.as_ref())?;
    fs::remove_file(journal)?;
    finish(engine, &p, true);
    Ok(())
}

pub fn apply(engine: &Engine, mut p: Plan, progress: &Progress) -> Result<Vec<String>> {
    let dir = &engine.dir;
    fs::create_dir_all(dir)?;
    let temp = tempfile::Builder::new()
        .prefix(".rs-stage-")
        .tempdir_in(dir)?;
    p.stage = temp
        .path()
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    stage_new(engine, &p, &temp.path().join("new"), progress)?;
    progress(65, "Preparing changes")?;
    let work = engine.work();
    let mut pending = tempfile::NamedTempFile::new_in(&work)?;
    pending.write_all(&serde_json::to_vec(&p)?)?;
    pending.as_file().sync_all()?;
    let journal = work.join("pending.json");
    pending.persist_noclobber(&journal)?;
    let stage = temp.keep();
    let apply = || -> Result<()> {
        for (name, entry) in &p.before {
            let current = dir.join(name);
            ensure!(
                fingerprint(&current)?.as_ref() == Some(entry),
                "A file changed during setup"
            );
            move_file(&current, &stage.join("old").join(name))?;
        }
        progress(
            77,
            if p.new.is_some() {
                "Installing application files"
            } else {
                "Removing application files"
            },
        )?;
        for name in p.after.keys() {
            move_file(&stage.join("new").join(name), &dir.join(name))?;
        }
        progress(90, "Updating Windows integration")?;
        engine.host.sync(p.old.as_ref(), p.new.as_ref())?;
        progress(98, "Finishing setup")?;
        fs::remove_file(&journal)?;
        Ok(())
    };
    if let Err(error) = apply() {
        recover(engine).context(format!(
            "{error:#}. Rollback incomplete. Re-run setup in the same directory."
        ))?;
        bail!("{error:#}. Changes rolled back.");
    }
    Ok(finish(engine, &p, false))
}
