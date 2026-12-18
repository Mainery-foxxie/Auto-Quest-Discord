use std::{
    fs,
    process::Command,
    sync::atomic::{AtomicUsize, Ordering},
};

static NEXT: AtomicUsize = AtomicUsize::new(0);

fn config_file(content: &str) -> std::path::PathBuf {
    let path = std::env::temp_dir().join(format!(
        "auto-quest-cli-{}-{}.json",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::write(&path, content).unwrap();
    path
}

#[test]
fn help_does_not_require_config_or_network() {
    let output = Command::new(env!("CARGO_BIN_EXE_auto-quest"))
        .arg("--help")
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains("--check-config"));
    assert!(String::from_utf8_lossy(&output.stdout).contains("AUTO_LAUNCH"));
}

#[test]
fn config_check_preserves_credentials_and_reports_schedule() {
    let content = r#"{"TOKENS":["offline-fixture-secret"],"POLL_INTERVAL":60}"#;
    let file = config_file(content);
    let output = Command::new(env!("CARGO_BIN_EXE_auto-quest"))
        .args(["--config", file.to_str().unwrap(), "--check-config"])
        .output()
        .unwrap();
    let unchanged = fs::read_to_string(&file).unwrap();
    fs::remove_file(file).unwrap();
    assert!(output.status.success());
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(text.contains("1 account(s), scans every 60s"));
    assert!(!text.contains("offline-fixture-secret"));
    assert_eq!(unchanged, content);
}

#[test]
fn invalid_config_has_failure_exit_and_credential_safe_error() {
    let file = config_file(r#"{"TOKENS":["offline-fixture-secret"],"POLL_INTERVAL":0}"#);
    let output = Command::new(env!("CARGO_BIN_EXE_auto-quest"))
        .args(["--config", file.to_str().unwrap(), "--check-config"])
        .output()
        .unwrap();
    fs::remove_file(file).unwrap();
    assert!(!output.status.success());
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(error.contains("POLL_INTERVAL"));
    assert!(!error.contains("offline-fixture-secret"));
}
