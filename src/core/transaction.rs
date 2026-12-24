use serde::{Deserialize, Serialize};
use std::fs::{self, DirBuilder, File, OpenOptions, Permissions, TryLockError};
use std::io::{self, ErrorKind, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::core::result::{ReasonCode, YaswitchError};

#[derive(Debug, Serialize, Deserialize)]
struct JournalEntry {
    target_path: PathBuf,
    /// `None` when the file did not exist before.
    backup_path: Option<PathBuf>,
    /// What this transaction wrote. Undo only touches a file that still holds
    /// it, so an edit made since an interrupted run is never reverted. Journals
    /// from older versions lack it and are left alone.
    #[serde(default)]
    written: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct TransactionJournal {
    /// Where this journal was written. A copy of the state directory still names
    /// the original's files, so a journal found elsewhere is not acted on.
    #[serde(default)]
    root: PathBuf,
    entries: Vec<JournalEntry>,
    /// Set once nothing is left to undo.
    committed: bool,
}

/// A set of file writes that either all land or are all undone. Holds the apply
/// lock while it lives.
pub struct Transaction {
    root: PathBuf,
    journal: TransactionJournal,
    /// The kernel drops this lock with the process, so a killed apply never
    /// leaves a stale one behind.
    _lock: File,
}

impl Transaction {
    /// Take the apply lock, undo whatever an interrupted run left half done,
    /// and start a new transaction.
    pub fn begin(state_root: &Path) -> Result<Self, YaswitchError> {
        let lock = acquire_lock(state_root, "apply.lock", LOCK_WAIT)?;

        let transactions = state_root.join("transactions");
        fs::create_dir_all(&transactions).map_err(io_failed("creating", &transactions))?;
        recover_interrupted(&transactions)?;

        // Private, because backups and the journal copy the user's configs.
        let root = transactions.join(unique_id());
        DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(root.join("backups"))
            .map_err(io_failed("creating", &root))?;

        let tx = Self {
            journal: TransactionJournal {
                root: real_path(&root)?,
                entries: Vec::new(),
                committed: false,
            },
            root,
            _lock: lock,
        };
        persist_journal(&tx.root, &tx.journal)?;
        Ok(tx)
    }

    /// Replace `target_path` in one step, keeping its permissions. The path
    /// must already be resolved: renaming over a symlink would replace the link.
    pub fn write_file_atomic(
        &mut self,
        target_path: &Path,
        content: &str,
    ) -> Result<(), YaswitchError> {
        if let Some(parent) = target_path.parent() {
            fs::create_dir_all(parent).map_err(io_failed("creating", parent))?;
        }

        let permissions = match fs::metadata(target_path) {
            Ok(metadata) => Some(metadata.permissions()),
            Err(error) if error.kind() == ErrorKind::NotFound => None,
            Err(error) => return Err(io_failed("reading", target_path)(error)),
        };

        let backup_path = if permissions.is_some() {
            let backup = self
                .root
                .join("backups")
                .join(format!("{}.bak", self.journal.entries.len()));
            fs::copy(target_path, &backup)
                .and_then(|_| File::open(&backup)?.sync_all())
                .map_err(io_failed("backing up", target_path))?;
            Some(backup)
        } else {
            None
        };

        self.journal.entries.push(JournalEntry {
            target_path: target_path.to_path_buf(),
            backup_path,
            written: Some(content.to_string()),
        });
        persist_journal(&self.root, &self.journal)?;

        replace_file(target_path, content.as_bytes(), permissions)
            .map_err(io_failed("writing", target_path))
    }

    /// Make the writes final. `keep_backups` leaves copies of the originals in
    /// the state directory; without it the transaction leaves nothing behind.
    pub fn commit(&mut self, keep_backups: bool) -> Result<(), YaswitchError> {
        self.journal.committed = true;
        persist_journal(&self.root, &self.journal)?;
        if !keep_backups || self.journal.entries.is_empty() {
            self.discard();
        }
        Ok(())
    }

    pub fn rollback(&mut self) -> Result<(), YaswitchError> {
        undo(&self.journal).map_err(|error| {
            YaswitchError::new(
                error.code(),
                format!(
                    "{}; the originals are in {}",
                    error.message(),
                    self.root.join("backups").display()
                ),
            )
        })?;
        self.discard();
        Ok(())
    }

    /// Best effort: a leftover directory costs disk space, not correctness.
    fn discard(&self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// Undo runs that died before committing. Needs the apply lock, which proves
/// that whoever wrote an uncommitted journal is gone.
fn recover_interrupted(transactions: &Path) -> Result<(), YaswitchError> {
    let mut roots: Vec<PathBuf> = fs::read_dir(transactions)
        .map_err(io_failed("reading", transactions))?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .collect();
    roots.sort();

    for root in roots.into_iter().rev() {
        let Ok(content) = fs::read(root.join("journal.json")) else {
            continue;
        };
        let mut journal: TransactionJournal = match serde_json::from_slice(&content) {
            Ok(journal) => journal,
            Err(error) => {
                eprintln!(
                    "warning: ignoring damaged journal in {}: {error}",
                    root.display()
                );
                continue;
            }
        };
        if journal.committed || journal.root != real_path(&root)? {
            continue;
        }

        if let Err(error) = undo(&journal) {
            eprintln!(
                "warning: could not fully undo an interrupted run: {error}; the originals are in {}",
                root.join("backups").display()
            );
        }
        journal.committed = true;
        persist_journal(&root, &journal)?;
    }

    Ok(())
}

/// Restore every file that can be restored, then report the first failure.
fn undo(journal: &TransactionJournal) -> Result<(), YaswitchError> {
    let mut result = Ok(());
    for entry in journal.entries.iter().rev() {
        result = result.and(undo_entry(entry));
    }
    result
}

fn undo_entry(entry: &JournalEntry) -> Result<(), YaswitchError> {
    let target = &entry.target_path;
    let Some(written) = &entry.written else {
        return Ok(());
    };
    match fs::read(target) {
        Ok(current) if current == written.as_bytes() => {}
        Ok(_) => return Ok(()),
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(io_failed("reading", target)(error)),
    }

    match &entry.backup_path {
        Some(backup) => fs::read(backup).and_then(|original| {
            let permissions = fs::metadata(backup)?.permissions();
            replace_file(target, &original, Some(permissions))
        }),
        None => fs::remove_file(target),
    }
    .map_err(io_failed("restoring", target))
}

fn real_path(path: &Path) -> Result<PathBuf, YaswitchError> {
    fs::canonicalize(path).map_err(io_failed("resolving", path))
}

/// Write a sibling temporary file, then rename it into place.
fn replace_file(target: &Path, content: &[u8], permissions: Option<Permissions>) -> io::Result<()> {
    let name = target.file_name().unwrap_or_default().to_string_lossy();
    let tmp_path = target.with_file_name(format!(".{name}.yaswitch.tmp"));

    match fs::remove_file(&tmp_path) {
        Err(error) if error.kind() != ErrorKind::NotFound => return Err(error),
        _ => {}
    }

    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    if permissions.is_some() {
        // Never expose a private file's content, not even before the chmod.
        options.mode(0o600);
    }

    let result = options.open(&tmp_path).and_then(|mut file| {
        file.write_all(content)?;
        if let Some(permissions) = permissions {
            file.set_permissions(permissions)?;
        }
        file.sync_all()?;
        fs::rename(&tmp_path, target)
    });
    if result.is_err() {
        let _ = fs::remove_file(&tmp_path);
    }
    result
}

/// How long to wait for a concurrent apply to finish before giving up.
///
/// yaswitch is driven from a keybinding, so tapping the cycle key faster than
/// an apply completes is normal use. Failing the second press outright would
/// silently drop it; waiting briefly serialises the presses instead.
const LOCK_WAIT: Duration = Duration::from_millis(1500);
const LOCK_POLL: Duration = Duration::from_millis(20);

/// A cycle holds its lock while apps reload, and each reload may use up its own
/// timeout, so the next press has to outwait more than a plain apply.
const CYCLE_LOCK_WAIT: Duration = Duration::from_secs(10);

/// Held by a cycle from reading the active theme until it is done, so that
/// presses in quick succession each advance one theme.
pub fn lock_cycle(state_root: &Path) -> Result<File, YaswitchError> {
    acquire_lock(state_root, "cycle.lock", CYCLE_LOCK_WAIT)
}

fn acquire_lock(state_root: &Path, name: &str, wait: Duration) -> Result<File, YaswitchError> {
    let lock_root = state_root.join("locks");
    fs::create_dir_all(&lock_root).map_err(io_failed("creating", &lock_root))?;
    let lock_path = &lock_root.join(name);
    let file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(lock_path)
        .map_err(io_failed("opening", lock_path))?;
    let deadline = Instant::now() + wait;

    loop {
        match file.try_lock() {
            Ok(()) => return Ok(file),
            Err(TryLockError::WouldBlock) if Instant::now() < deadline => {
                std::thread::sleep(LOCK_POLL);
            }
            Err(TryLockError::WouldBlock) => {
                return Err(YaswitchError::new(
                    ReasonCode::TransactionLockBusy,
                    format!(
                        "another apply transaction is still in progress after {}ms (lock: {})",
                        wait.as_millis(),
                        lock_path.display()
                    ),
                ));
            }
            Err(TryLockError::Error(error)) => {
                return Err(io_failed("locking", lock_path)(error));
            }
        }
    }
}

fn persist_journal(root: &Path, journal: &TransactionJournal) -> Result<(), YaswitchError> {
    let path = root.join("journal.json");
    serde_json::to_vec_pretty(journal)
        .map_err(io::Error::from)
        .and_then(|content| replace_file(&path, &content, None))
        .map_err(io_failed("writing", &path))
}

fn io_failed(action: &str, path: &Path) -> impl FnOnce(io::Error) -> YaswitchError {
    let what = format!("failed {action} {}", path.display());
    move |error| YaswitchError::new(ReasonCode::TransactionIoFailed, format!("{what}: {error}"))
}

fn unique_id() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    format!("tx-{nanos}")
}
