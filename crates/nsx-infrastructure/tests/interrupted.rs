//! An abrupt exit after a checkpoint must release the OS lock. Use two
//! short-lived subprocesses so neither the desktop nor test runner shares the
//! profile, environment or lock with the writer.
use nsx_infrastructure as storage;
use std::process::Command;

#[test]
fn abrupt_exit_and_restart() {
    let mode = "NSX_TEST_EXIT_AFTER_CHECKPOINT";
    let stage = std::env::var(mode).unwrap_or_default();
    if matches!(stage.as_str(), "write" | "resume") {
        assert_eq!(
            std::env::current_dir().unwrap().canonicalize().unwrap(),
            storage::data_dir().unwrap().canonicalize().unwrap()
        );
        assert!(std::path::Path::new("disposable-test-profile").is_file());
        let _lock = storage::acquire_lock().unwrap();
        if stage == "write" {
            storage::persist(r#"{"n":1}"#).unwrap();
            storage::persist(r#"{"n":2}"#).unwrap();
            // Deliberately bypass lock destructors and normal window shutdown.
            std::process::exit(37);
        }
        assert_eq!(storage::restore().unwrap().as_deref(), Some(r#"{"n":2}"#));
        storage::persist(r#"{"n":3}"#).unwrap();
        assert_eq!(storage::restore().unwrap().as_deref(), Some(r#"{"n":3}"#));
        return;
    }
    let isolated = tempfile::tempdir().unwrap();
    std::fs::write(isolated.path().join("disposable-test-profile"), []).unwrap();
    for (stage, code) in [("write", 37), ("resume", 0)] {
        let result = Command::new(std::env::current_exe().unwrap())
            .current_dir(isolated.path())
            .env(mode, stage)
            .env("NSX_DATA_DIR", isolated.path())
            .args(["--exact", "abrupt_exit_and_restart"])
            .output()
            .unwrap();
        assert_eq!(result.status.code(), Some(code), "checkpoint stage {stage}");
    }
}

#[cfg(windows)]
#[test]
fn encrypted_history_survives_exit_and_resumes_under_the_same_account() {
    const STAGE: &str = "NSX_DPAPI_TEST_STAGE";
    const PAYLOAD: &str = r#"{"tabs":["draft sample"],"archive":["history sample"]}"#;
    let mode = std::env::var(STAGE).unwrap_or_default();
    if matches!(mode.as_str(), "store" | "read") {
        assert_eq!(
            std::env::current_dir().unwrap().canonicalize().unwrap(),
            storage::data_dir().unwrap().canonicalize().unwrap()
        );
        assert!(std::path::Path::new("disposable-test-profile").is_file());
        let _lock = storage::acquire_lock().unwrap();
        if mode == "store" {
            storage::persist_session(PAYLOAD, true).unwrap();
            std::process::exit(38);
        }
        let checkpoint = storage::restore_with_status().unwrap().unwrap();
        assert!(checkpoint.encrypted && !checkpoint.degraded);
        assert_eq!(checkpoint.json, PAYLOAD);
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("disposable-test-profile"), []).unwrap();
    for (mode, expected) in [("store", 38), ("read", 0)] {
        let output = Command::new(std::env::current_exe().unwrap())
            .current_dir(dir.path())
            .env(STAGE, mode)
            .env("NSX_DATA_DIR", dir.path())
            .args([
                "--exact",
                "encrypted_history_survives_exit_and_resumes_under_the_same_account",
            ])
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(expected), "DPAPI stage {mode}");
    }
}
