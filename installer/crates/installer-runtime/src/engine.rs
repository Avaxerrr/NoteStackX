use crate::{local, platform::Host, transaction};
use anyhow::{Context, Result, bail, ensure};
use installer_core::{App, Entry, Manifest, Package, hash, read_package, safe_component};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    fs::{self, File},
    os::windows::fs::MetadataExt,
    path::{Component, Path, PathBuf, Prefix},
};

pub const RECEIPT: &str = ".setup/receipt.json";
pub const MAINTENANCE: &str = ".setup/maintenance.exe";
pub type Progress<'a> = dyn Fn(u32, &str) -> Result<()> + 'a;

#[derive(Debug, Copy, Clone, clap::ValueEnum, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Install,
    Upgrade,
    Repair,
    Uninstall,
    Verify,
    Status,
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Options {
    pub desktop: bool,
    pub start_menu: bool,
    pub associations: bool,
    // Empty on old receipts, where "enabled" meant the full primary list.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub selected: Vec<String>,
}
impl Options {
    pub fn extensions<'a>(&'a self, types: &'a installer_core::Associations) -> &'a [String] {
        if !self.associations {
            &[]
        } else if self.selected.is_empty() {
            &types.extensions
        } else {
            &self.selected
        }
    }
    pub fn select(
        &mut self,
        types: &installer_core::Associations,
        selected: &[String],
    ) -> Result<()> {
        let filtered: Vec<_> = types
            .all()
            .filter(|e| selected.contains(e))
            .cloned()
            .collect();
        ensure!(
            filtered.len() == selected.len(),
            "Choose unique extensions declared in this package"
        );
        self.associations = !filtered.is_empty();
        self.selected = if filtered == types.extensions {
            Vec::new()
        } else {
            filtered
        };
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Receipt {
    pub version: u32,
    pub dir: PathBuf,
    pub index: Manifest,
    pub setup: Entry,
    pub options: Options,
}
impl Receipt {
    pub fn app(&self) -> &App {
        &self.index.config.app
    }
    pub fn exe(&self) -> PathBuf {
        self.dir.join(&self.app().executable)
    }
    pub fn maintenance(&self) -> PathBuf {
        self.dir.join(MAINTENANCE)
    }
    pub fn uninstall_command(&self) -> String {
        format!(
            "\"{}\" uninstall --interactive",
            self.maintenance().display()
        )
    }
    pub fn files(&self) -> impl Iterator<Item = (&str, &Entry)> {
        self.index
            .config
            .payload
            .files
            .iter()
            .map(String::as_str)
            .zip(&self.index.entries)
            .chain([(MAINTENANCE, &self.setup)])
    }
    pub fn validate(&self, id: &str, dir: &Path) -> Result<()> {
        ensure!(
            self.version == self.index.config.schema_version
                && self.dir == dir
                && self.app().id == id,
            "Wrong installation or receipt version"
        );
        self.index.validate()?;
        let mut canonical = self.options.clone();
        let types = &self.index.config.associations;
        canonical.select(types, self.options.extensions(types))?;
        ensure!(
            canonical == self.options && (self.version >= 2 || self.options.selected.is_empty()),
            "Invalid association selection"
        );
        for (path, _) in self.files() {
            check_tree(&dir.join(path))?;
        }
        Ok(())
    }
}

pub fn check_tree(path: &Path) -> Result<()> {
    for node in path.ancestors() {
        match fs::symlink_metadata(node) {
            Ok(meta) => ensure!(
                meta.file_attributes() & 0x400 == 0,
                "Refusing linked paths in the installation tree"
            ),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}

pub fn safe_dir(path: &Path) -> Result<()> {
    let mut parts = path.components();
    ensure!(
        matches!(parts.next(),Some(Component::Prefix(p)) if matches!(p.kind(),Prefix::Disk(_)))
            && matches!(parts.next(), Some(Component::RootDir))
            && parts.clone().next().is_some()
            && parts.all(
                |p| matches!(p,Component::Normal(n) if n.to_str().is_some_and(safe_component))
            ),
        "Choose an absolute local folder below the drive root"
    );
    check_tree(path)
}
pub fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T> {
    check_tree(path)?;
    let f = File::open(path)?;
    ensure!(
        f.metadata()?.len() <= 16 * 1024 * 1024,
        "State file too large"
    );
    Ok(serde_json::from_reader(std::io::BufReader::new(f))?)
}
pub fn receipt(dir: &Path, id: &str) -> Result<Option<Receipt>> {
    let path = dir.join(RECEIPT);
    check_tree(&path)?;
    if !path.try_exists()? {
        return Ok(None);
    }
    let r: Receipt =
        read_json(&path).context("Cannot read installation receipt. Files were preserved.")?;
    r.validate(id, dir)?;
    Ok(Some(r))
}
pub fn fingerprint(path: &Path) -> Result<Option<Entry>> {
    check_tree(path)?;
    if !path.try_exists()? {
        return Ok(None);
    }
    Ok(Some(hash(File::open(path)?)?))
}

pub struct Engine {
    pub source: PathBuf,
    pub pkg: Package,
    pub host: Host,
    pub dir: PathBuf,
    pub options: Options,
    pub dry_run: bool,
}
impl Engine {
    pub fn open(source: PathBuf, host: Host, dir: Option<PathBuf>) -> Result<Self> {
        let pkg = read_package(&mut File::open(&source)?)?;
        let c = &pkg.index.config;
        let registered = host.location(&c.app.id)?;
        let work = host.local.join("RustSetup").join(&c.app.id);
        let pending = transaction::interrupted_dir(&work)?;
        let dir = dir
            .or(registered)
            .or(pending)
            .unwrap_or_else(|| host.local.join("Programs").join(&c.app.name));
        safe_dir(&dir)?;
        let options = Options {
            start_menu: c.shortcuts.start_menu,
            desktop: c.shortcuts.desktop,
            associations: c.associations.enabled,
            selected: Vec::new(),
        };
        let mut this = Self {
            source,
            pkg,
            host,
            dir,
            options,
            dry_run: false,
        };
        this.check_destination()?;
        if let Some(old) = receipt(&this.dir, &this.app().id)? {
            let types = &this.pkg.index.config.associations;
            let retained: Vec<_> = old
                .options
                .extensions(&old.index.config.associations)
                .iter()
                .filter(|e| types.all().any(|x| x == *e))
                .cloned()
                .collect();
            this.options = old.options;
            if this.pkg.index.config.schema_version >= 2 {
                this.options.select(types, &retained)?;
            } else {
                this.options.selected.clear();
            }
        }
        Ok(this)
    }
    pub fn app(&self) -> &App {
        &self.pkg.index.config.app
    }
    fn check_destination(&self) -> Result<()> {
        safe_dir(&self.dir)?;
        if self.host.sandbox {
            ensure!(
                self.dir.starts_with(self.host.local.parent().unwrap()),
                "Destination outside the sandbox"
            )
        }
        if let Some(existing) = self.host.location(&self.app().id)? {
            ensure!(
                existing == self.dir,
                "A copy is already installed in another location"
            )
        }
        ensure!(
            !self.work().starts_with(&self.dir) && !self.dir.starts_with(self.work()),
            "Invalid installation folder"
        );
        Ok(())
    }
    pub fn work(&self) -> PathBuf {
        self.host.local.join("RustSetup").join(&self.app().id)
    }
    pub fn run(&self, action: Action, progress: &Progress) -> Result<Value> {
        self.check_destination()?;
        let work = self.work();
        check_tree(&work)?;
        let probe = matches!(action, Action::Status | Action::Verify) || self.dry_run;
        let lock = work.join("operation.lock");
        check_tree(&lock)?;
        let _guard = if !probe || lock.try_exists()? {
            if !probe {
                fs::create_dir_all(&work)?;
            }
            let guard = File::options()
                .read(true)
                .write(!probe)
                .create(!probe)
                .truncate(false)
                .open(lock)?;
            guard
                .try_lock()
                .context("Another setup operation is in progress")?;
            Some(guard)
        } else {
            None
        };
        if work.join("pending.json").try_exists()? {
            ensure!(
                !probe,
                "An interrupted operation requires recovery. Run setup again."
            );
            transaction::recover(self)?;
        }
        progress(4, "Checking installation")?;
        if !probe {
            transaction::clean_retired(&work);
        }
        let old = receipt(&self.dir, &self.app().id)?;
        if let Some(r) = &old {
            self.host.check_owner(r)?;
        }
        let c = &self.pkg.index.config;
        let mut report = json!({"schema_version":1,"action":action,"success":true,"product":c.app.name,"version":c.app.version,
            "installed_version":old.as_ref().map(|r|&r.app().version),"installed":old.is_some(),
            "directory":self.dir,"dry_run":self.dry_run,"changed":false,"restart_required":false,"warnings":[]});
        if let Some(r) = &old {
            report["registered_extensions"] =
                json!(r.options.extensions(&r.index.config.associations));
        }
        if action == Action::Status {
            return Ok(report);
        }
        let removing = action == Action::Uninstall;
        if old.is_none() {
            if removing {
                ensure!(
                    self.host.location(&self.app().id)?.is_none(),
                    "Missing installation receipt. No files were removed."
                );
                return Ok(report);
            }
            ensure!(action == Action::Install, "No installation found");
            ensure!(
                self.host.location(&self.app().id)?.is_none(),
                "Missing installation receipt. Choose the original setup folder."
            );
        }
        let mut damaged = vec![];
        if let Some(prev) = &old {
            for (name, entry) in prev.files() {
                if fingerprint(&self.dir.join(name))?.as_ref() != Some(entry) {
                    damaged.push(name.to_owned())
                }
            }
            if action == Action::Verify {
                report["healthy"] = json!(damaged.is_empty() && self.host.integrated(prev)?);
                report["damaged"] = json!(damaged);
                report["success"] = report["healthy"].clone();
                return Ok(report);
            }
            if !removing {
                ensure!(
                    prev.app().version <= self.app().version,
                    "Downgrades are blocked"
                );
                ensure!(
                    prev.app().name == self.app().name
                        && prev.app().executable == self.app().executable,
                    "Unexpected product identity change"
                );
                if action == Action::Repair {
                    ensure!(
                        prev.index == self.pkg.index,
                        "Use the matching package to repair this version"
                    )
                }
            }
        }
        let new = if removing {
            None
        } else {
            let r = Receipt {
                version: c.schema_version,
                dir: self.dir.clone(),
                index: self.pkg.index.clone(),
                setup: hash(File::open(&self.source)?)?,
                options: self.options.clone(),
            };
            r.validate(&self.app().id, &self.dir)?;
            ensure!(
                !r.options.associations || !c.associations.extensions.is_empty(),
                "This app declares no file types"
            );
            let integrated = self.host.integrated(&r)?;
            if old.as_ref() == Some(&r) && damaged.is_empty() && integrated {
                return Ok(report);
            }
            if !damaged.is_empty() && action != Action::Repair && old.as_ref() == Some(&r) {
                bail!(
                    "Installation differs from the package. Use repair to restore the managed files."
                )
            }
            local::check_space(&self.dir, r.index.total() + r.setup.bytes + 1024 * 1024)?;
            Some(r)
        };
        let exe = old.as_ref().or(new.as_ref()).unwrap().exe();
        ensure!(
            !local::running(&exe)?,
            "Close {} before continuing. No process was stopped.",
            self.app().name
        );
        let plan = transaction::plan(self, old, new, action)?;
        report["planned"] = json!(plan.operations());
        report["warnings"] = json!(plan.warnings);
        report["options"] = json!(self.options);
        report["registered_extensions"] = if removing {
            json!([])
        } else {
            json!(self.options.extensions(&c.associations))
        };
        if self.dry_run {
            return Ok(report);
        }
        let warnings = transaction::apply(self, plan, progress)?;
        report["warnings"] = json!(warnings);
        report["changed"] = json!(true);
        report["installed"] = json!(!removing);
        report["installed_version"] = if removing {
            Value::Null
        } else {
            json!(c.app.version)
        };
        Ok(report)
    }
}
