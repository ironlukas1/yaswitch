use std::fs;
use std::path::PathBuf;

#[path = "support/evidence.rs"]
mod evidence;

use yaswitch::core::transaction::Transaction;

#[test]
fn e2e_atomic_recovery() {
    let root = temp_test_root("e2e-atomic-recovery");
    let state_root = root.join("state");
    let target_file = root.join("config").join("kitty.conf");

    fs::create_dir_all(target_file.parent().expect("target should have parent"))
        .expect("expected target parent creation");
    fs::write(&target_file, "before-apply").expect("expected baseline write");

    let mut tx = Transaction::begin(&state_root).expect("expected transaction begin");
    tx.write_file_atomic(&target_file, "during-apply")
        .expect("expected write during transaction");

    // Dropping without a commit is what a killed process leaves behind.
    drop(tx);
    Transaction::begin(&state_root).expect("expected the next run to recover");

    let after = fs::read_to_string(&target_file).expect("expected restored target content");
    assert_eq!(after, "before-apply");

    let proof = format!(
        "atomic_recovery_ok target={} restored={}",
        target_file.display(),
        after
    );
    let _ = evidence::write_evidence("task-22-e2e-reliability.txt", &proof)
        .expect("expected evidence write for atomic recovery");
}

fn temp_test_root(suffix: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "yaswitch-e2e-tests-{}-{}",
        std::process::id(),
        suffix
    ));

    if dir.exists() {
        fs::remove_dir_all(&dir).expect("expected stale dir removal");
    }
    fs::create_dir_all(&dir).expect("expected test root creation");
    dir
}
