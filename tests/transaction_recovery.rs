use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use yaswitch::core::transaction::Transaction;

#[test]
fn transaction_writes_are_atomic() {
    let root = temp_test_root("atomic");
    let state_root = root.join("state");
    let target_file = root.join("config").join("kitty.conf");

    fs::create_dir_all(target_file.parent().expect("expected parent directory"))
        .expect("expected target parent directory creation");
    fs::write(&target_file, "old-content").expect("expected initial file to be written");

    let mut tx = Transaction::begin(&state_root).expect("expected transaction to begin");
    tx.write_file_atomic(&target_file, "new-content")
        .expect("expected transaction write to succeed");
    tx.commit(true).expect("expected transaction commit");

    let file_content = fs::read_to_string(&target_file).expect("expected target to be readable");
    assert_eq!(file_content, "new-content");
}

#[test]
fn transaction_rolls_back_on_mid_apply_failure() {
    let root = temp_test_root("rollback-failure");
    let state_root = root.join("state");
    let target_file = root.join("config").join("waybar.css");

    fs::create_dir_all(target_file.parent().expect("expected parent directory"))
        .expect("expected target parent directory creation");
    fs::write(&target_file, "before-apply").expect("expected initial file content");

    let mut tx = Transaction::begin(&state_root).expect("expected transaction to begin");
    tx.write_file_atomic(&target_file, "partially-applied")
        .expect("expected in-transaction write");

    tx.rollback().expect("expected rollback to succeed");

    let restored = fs::read_to_string(&target_file).expect("expected rollback-restored file");
    assert_eq!(restored, "before-apply");
}

/// Dropping a transaction without committing leaves exactly what a killed
/// process does: the journal on disk and the lock released.
fn crash_after_writing(state_root: &Path, target: &Path, content: &str) {
    let mut tx = Transaction::begin(state_root).expect("expected transaction to begin");
    tx.write_file_atomic(target, content)
        .expect("expected write before the crash");
}

#[test]
fn the_next_run_undoes_an_interrupted_one() {
    let root = temp_test_root("crash-recovery");
    let state_root = root.join("state");
    let existing = root.join("existing.conf");
    let created = root.join("created.conf");
    fs::write(&existing, "stable-before").expect("expected baseline");
    fs::set_permissions(&existing, fs::Permissions::from_mode(0o440)).expect("expected chmod");

    let mut tx = Transaction::begin(&state_root).expect("expected transaction to begin");
    tx.write_file_atomic(&existing, "in-flight")
        .expect("expected write");
    tx.write_file_atomic(&created, "in-flight")
        .expect("expected write");
    drop(tx);

    Transaction::begin(&state_root).expect("expected recovery");

    assert_eq!(
        fs::read_to_string(&existing).expect("expected restored file"),
        "stable-before"
    );
    let mode = fs::metadata(&existing)
        .expect("expected metadata")
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o440);
    assert!(!created.exists());
}

#[test]
fn recovery_never_reverts_an_edit_made_since_the_crash() {
    let root = temp_test_root("crash-then-edit");
    let state_root = root.join("state");
    let target = root.join("kitty.conf");
    fs::write(&target, "before").expect("expected baseline");

    crash_after_writing(&state_root, &target, "in-flight");
    fs::write(&target, "edited by hand").expect("expected user edit");
    Transaction::begin(&state_root).expect("expected recovery");

    // Recovery runs once; matching content later on is a coincidence.
    fs::write(&target, "in-flight").expect("expected user edit");
    Transaction::begin(&state_root).expect("expected a clean start");
    assert_eq!(
        fs::read_to_string(&target).expect("expected target"),
        "in-flight"
    );
}

#[test]
fn an_uncommitted_journal_from_an_older_version_changes_nothing() {
    let root = temp_test_root("legacy-journal");
    let state_root = root.join("state");
    let tx_root = state_root.join("transactions/tx-1");
    let target = root.join("kitty.conf");
    fs::create_dir_all(tx_root.join("backups")).expect("expected dirs");
    fs::write(&target, "current").expect("expected target");
    fs::write(tx_root.join("backups/old.bak"), "ancient").expect("expected backup");
    // Older versions left this behind after every rolled back apply.
    let journal = serde_json::json!({
        "id": "tx-1",
        "backup_root": tx_root.join("backups"),
        "entries": [{
            "target_path": target,
            "backup_path": tx_root.join("backups/old.bak"),
        }],
        "committed": false,
        "lock_path": state_root.join("locks/apply.lock"),
    });
    fs::write(tx_root.join("journal.json"), journal.to_string()).expect("expected journal");

    Transaction::begin(&state_root).expect("expected a clean start");

    assert_eq!(
        fs::read_to_string(&target).expect("expected target"),
        "current"
    );
    assert!(tx_root.join("backups/old.bak").exists());
}

#[test]
fn a_damaged_journal_does_not_block_new_transactions() {
    let root = temp_test_root("damaged-journal");
    let tx_root = root.join("state/transactions/tx-1");
    fs::create_dir_all(&tx_root).expect("expected dirs");
    fs::write(tx_root.join("journal.json"), "{ nope").expect("expected journal");

    Transaction::begin(&root.join("state")).expect("expected a clean start");
    assert!(tx_root.exists());
}

#[test]
fn a_journal_copied_with_its_state_directory_is_not_replayed() {
    let root = temp_test_root("copied-journal");
    let state_root = root.join("state");
    let target = root.join("kitty.conf");
    fs::write(&target, "before").expect("expected baseline");
    crash_after_writing(&state_root, &target, "in-flight");

    // What `cp -a ~ sandbox` leaves: absolute paths that still name the original.
    let copy = root.join("copy");
    let copied = std::process::Command::new("cp")
        .arg("-a")
        .args([&state_root, &copy])
        .status()
        .expect("expected cp");
    assert!(copied.success());

    Transaction::begin(&copy).expect("expected a clean start");
    assert_eq!(
        fs::read_to_string(&target).expect("expected target"),
        "in-flight"
    );

    Transaction::begin(&state_root).expect("expected recovery");
    assert_eq!(
        fs::read_to_string(&target).expect("expected target"),
        "before"
    );
}

#[test]
fn one_file_that_cannot_be_restored_blocks_neither_the_others_nor_later_runs() {
    let root = temp_test_root("missing-backup");
    let state_root = root.join("state");
    let (first, second) = (root.join("first.conf"), root.join("second.conf"));
    let mut tx = Transaction::begin(&state_root).expect("expected transaction to begin");
    for target in [&first, &second] {
        fs::write(target, "before").expect("expected baseline");
        tx.write_file_atomic(target, "in-flight")
            .expect("expected write");
    }
    drop(tx);
    let tx_root = fs::read_dir(state_root.join("transactions"))
        .expect("expected transactions")
        .flatten()
        .next()
        .expect("expected one transaction")
        .path();
    fs::remove_file(tx_root.join("backups/1.bak")).expect("expected backup removal");

    Transaction::begin(&state_root).expect("expected a clean start");

    assert_eq!(
        fs::read_to_string(&first).expect("expected target"),
        "before"
    );
    assert!(tx_root.join("backups/0.bak").exists());
}

fn temp_test_root(suffix: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "yaswitch-transaction-tests-{}-{}",
        std::process::id(),
        suffix
    ));

    if dir.exists() {
        fs::remove_dir_all(&dir).expect("expected previous test directory removal");
    }
    fs::create_dir_all(&dir).expect("expected test directory creation");
    dir
}
