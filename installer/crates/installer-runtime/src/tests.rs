//! Integration checks use an app-private registry hive, disposable known
//! folders and synthetic payloads. No Windows defaults or user profiles.
use super::{engine::*, platform::Host};
use anyhow::{Result, bail};
use installer_core::{Config, Manifest, hash, seal};
use serde_json::json;
use std::{
    fs::{self, File},
    io::Write,
    path::{Path, PathBuf},
};
use tempfile::tempdir;

fn fixture(dir: &Path, v: u8) -> PathBuf {
    let src = dir.join(format!("test-{v}.exe"));
    if !src.exists() {
        let mut config:Config=serde_json::from_value(json!({
            "schema_version":1,"app":{"id":"org.test.demo","name":"Demo","publisher":"Example","version":format!("1.{v}.0"),"executable":"Demo.exe"},
            "appearance":{"accent":"#b9a8ff"},
            "payload":{"files":["Demo.exe","docs/readme.txt"]},
            "shortcuts":{"start_menu":false,"desktop":false},
            "associations":{"enabled":true,"argument_separator":false,"extensions":["demo"]}
        })).unwrap();
        if v >= 3 {
            config.schema_version = 2;
            config.associations.default_icon = Some(2);
            config.associations.icons.insert("alt".into(), 3);
            config
                .associations
                .groups
                .push(installer_core::ExtensionGroup {
                    name: "Optional".into(),
                    extensions: vec!["alt".into(), "log".into()],
                });
        }
        let main = vec![v; 1500];
        let guide = b"demo documentation";
        let index = Manifest {
            config,
            entries: vec![hash(&main[..]).unwrap(), hash(&guide[..]).unwrap()],
        };
        let mut file = File::options()
            .read(true)
            .write(true)
            .create_new(true)
            .open(&src)
            .unwrap();
        let mut z = zstd::Encoder::new(&mut file, 1).unwrap();
        z.write_all(&main).unwrap();
        z.write_all(guide).unwrap();
        z.finish().unwrap();
        seal(&mut file, 0, &index).unwrap();
    }
    src
}
fn engine(dir: &Path, v: u8) -> Engine {
    Engine::open(fixture(dir, v), Host::new(Some(dir)).unwrap(), None).unwrap()
}
fn pass(_: u32, _: &str) -> Result<()> {
    Ok(())
}

#[test]
fn lifecycle_including_repair_and_downgrade() {
    let d = tempdir().unwrap();
    let mut e = engine(d.path(), 1);
    e.dry_run = true;
    assert_eq!(e.run(Action::Install, &pass).unwrap()["changed"], false);
    assert!(!e.dir.exists());
    e.dry_run = false;
    assert_eq!(e.run(Action::Install, &pass).unwrap()["changed"], true);
    assert_eq!(e.run(Action::Install, &pass).unwrap()["changed"], false);
    let user = e.dir.join("mine.txt");
    fs::write(&user, "mine").unwrap();
    let owned = e.dir.join("docs/readme.txt");
    fs::write(&owned, "broken").unwrap();
    assert_eq!(e.run(Action::Verify, &pass).unwrap()["healthy"], false);
    e.run(Action::Repair, &pass).unwrap();
    assert_eq!(fs::read_to_string(&owned).unwrap(), "demo documentation");
    drop(e);
    engine(d.path(), 2).run(Action::Upgrade, &pass).unwrap();
    assert!(engine(d.path(), 1).run(Action::Install, &pass).is_err());
    let e = engine(d.path(), 2);
    assert_eq!(e.run(Action::Verify, &pass).unwrap()["healthy"], true);
    fs::write(&owned, "customized").unwrap();
    let result = e.run(Action::Uninstall, &pass).unwrap();
    assert_eq!(result["warnings"].as_array().unwrap().len(), 1);
    assert_eq!(fs::read_to_string(owned).unwrap(), "customized");
    assert_eq!(fs::read_to_string(user).unwrap(), "mine");
    assert!(!e.dir.join("Demo.exe").exists());
    assert!(!e.dir.join(".setup").exists());
    assert_eq!(e.run(Action::Uninstall, &pass).unwrap()["changed"], false);
}
#[test]
fn failed_upgrade_restores_registry_and_every_managed_file() {
    let d = tempdir().unwrap();
    engine(d.path(), 1).run(Action::Install, &pass).unwrap();
    for fail in [77, 90, 98] {
        let e = engine(d.path(), 2);
        let result = e.run(Action::Upgrade, &|p, _| {
            if p == fail {
                bail!("Simulated failure")
            }
            Ok(())
        });
        assert!(result.unwrap_err().to_string().contains("rolled back"));
        assert_eq!(e.run(Action::Verify, &pass).unwrap()["healthy"], true);
        assert_eq!(
            e.run(Action::Status, &pass).unwrap()["installed_version"],
            "1.1.0"
        );
        assert_eq!(fs::read(e.dir.join("Demo.exe")).unwrap(), vec![1; 1500]);
    }
}
#[test]
fn interrupted_upgrade_is_recovered_on_retry() {
    let d = tempdir().unwrap();
    engine(d.path(), 1).run(Action::Install, &pass).unwrap();
    let stopped = std::panic::catch_unwind(|| {
        let e = engine(d.path(), 2);
        let _ = e.run(Action::Upgrade, &|n, _| {
            assert_ne!(n, 77, "simulated interruption");
            Ok(())
        });
    });
    assert!(stopped.is_err());
    let e = engine(d.path(), 2);
    assert!(e.run(Action::Verify, &pass).is_err());
    e.run(Action::Upgrade, &pass).unwrap();
    assert_eq!(e.run(Action::Verify, &pass).unwrap()["healthy"], true);
    assert_eq!(
        e.run(Action::Status, &pass).unwrap()["installed_version"],
        "1.2.0"
    );
}
#[test]
fn existing_files_and_mismatched_receipts_are_protected() {
    let d = tempdir().unwrap();
    let e = engine(d.path(), 1);
    fs::create_dir_all(&e.dir).unwrap();
    let user = e.dir.join("Demo.exe");
    fs::write(&user, "unrelated").unwrap();
    assert!(e.run(Action::Install, &pass).is_err());
    fs::create_dir(e.dir.join(".setup")).unwrap();
    fs::write(e.dir.join(RECEIPT), "invalid").unwrap();
    assert!(e.run(Action::Uninstall, &pass).is_err());
    assert_eq!(fs::read_to_string(user).unwrap(), "unrelated");
}
#[test]
fn reject_corrupt_packages_and_unsafe_folders() {
    let d = tempdir().unwrap();
    let src = fixture(d.path(), 1);
    let mut bytes = fs::read(&src).unwrap();
    bytes[4] ^= 1;
    fs::write(&src, bytes).unwrap();
    assert!(Engine::open(src, Host::new(Some(d.path())).unwrap(), None).is_err());
    for f in [
        r"C:\",
        r"..\demo",
        r"\\host\share\demo",
        r"C:\a\..\demo",
        r"C:\x:file",
    ] {
        assert!(safe_dir(Path::new(f)).is_err());
    }
}
#[test]
fn lock_excludes_competing_operations() {
    let d = tempdir().unwrap();
    let e = engine(d.path(), 1);
    fs::create_dir_all(e.work()).unwrap();
    let f = File::create(e.work().join("operation.lock")).unwrap();
    f.try_lock().unwrap();
    assert!(e.run(Action::Install, &pass).is_err());
    assert!(!e.dir.exists());
}
#[test]
fn selection_migrates_and_rolls_back_with_the_installation() {
    let d = tempdir().unwrap();
    let v1 = engine(d.path(), 1);
    v1.run(Action::Install, &pass).unwrap();
    let bytes = fs::read_to_string(v1.dir.join(RECEIPT)).unwrap();
    assert!(
        !bytes.contains("selected") && !bytes.contains("default_icon") && !bytes.contains("groups")
    );
    drop(v1);

    let mut e = engine(d.path(), 3);
    assert_eq!(
        e.run(Action::Upgrade, &pass).unwrap()["registered_extensions"],
        json!(["demo"])
    );
    let types = &e.pkg.index.config.associations;
    e.options
        .select(types, &["log".into(), "alt".into()])
        .unwrap();
    assert_eq!(
        e.run(Action::Repair, &pass).unwrap()["registered_extensions"],
        json!(["alt", "log"])
    );
    drop(e);
    let mut newer = engine(d.path(), 4);
    assert_eq!(newer.options.selected, ["alt", "log"]);
    newer
        .options
        .select(&newer.pkg.index.config.associations, &[])
        .unwrap();
    assert!(
        newer
            .run(Action::Upgrade, &|p, _| if p == 98 {
                bail!("stop")
            } else {
                Ok(())
            })
            .is_err()
    );
    assert_eq!(newer.run(Action::Verify, &pass).unwrap()["healthy"], true);
    assert_eq!(
        newer.run(Action::Status, &pass).unwrap()["registered_extensions"],
        json!(["alt", "log"])
    );
    newer.run(Action::Upgrade, &pass).unwrap();
    drop(newer);
    let e = engine(d.path(), 4);
    assert!(!e.options.associations);
    assert_eq!(
        e.run(Action::Status, &pass).unwrap()["registered_extensions"],
        json!([])
    );
    e.run(Action::Uninstall, &pass).unwrap();
}

#[test]
fn reject_unknown_duplicates_and_invalid_icon_configuration() {
    let d = tempdir().unwrap();
    let mut e = engine(d.path(), 3);
    let cfg = &mut e.pkg.index.config;
    assert!(
        e.options
            .select(&cfg.associations, &["unknown".into()])
            .is_err()
    );
    assert!(
        e.options
            .select(&cfg.associations, &["alt".into(), "alt".into()])
            .is_err()
    );
    cfg.associations.icons.insert("missing".into(), 4);
    assert!(cfg.validate().is_err());
    cfg.associations.icons.clear();
    cfg.associations.groups[0].extensions.push("demo".into());
    assert!(cfg.validate().is_err());
    cfg.associations.groups[0].extensions.pop();
    cfg.associations.default_icon = Some(0);
    assert!(cfg.validate().is_err());
    cfg.associations.default_icon = None;
    cfg.schema_version = 1;
    assert!(cfg.validate().is_err());
}
