//! Local backups (M1.28): `VACUUM INTO` snapshots of the database, and
//! restoring one.
//!
//! Backups live in `backups/` next to the database file (so `<data
//! dir>/backups`, and wherever a test or `ORRE_DATA_DIR` puts the
//! database). The directory is `0700` when Orre creates it; every backup
//! is `0600`.
//!
//! **Metadata lives in the file name only**: the UTC time and the
//! [`Reason`], as in `orre-20261111T153012.345Z-import.db`. There is no
//! table for them, because restoring would roll the table back. Names sort
//! by time and parse back ([`parse_file_name`]); anything else in the
//! directory isn't a backup and is never touched.
//!
//! **Rotation.** Automatic backups (before an import commit, a migration or
//! a restore) rotate: the [`KEEP_RECENT`] most recent are kept, plus the
//! newest of each of the [`KEEP_MONTHS`] calendar months (UTC) before the
//! current one; older monthly backups are deleted. Manual backups (`orre
//! backup`, "Back up now") are never deleted automatically: they stay until
//! the user deletes them ([`delete`]). Backups hold what the database held,
//! deleted reports and undone imports included, so the user can see their
//! total size and delete any of them.
//!
//! **Restore** checks a copy of the backup (SQLite's `integrity_check`,
//! Orre's migration history, a schema no newer than this build's) before
//! anything is swapped, backs the current database up (reason
//! [`Reason::Restore`]), swaps the checked copy in with a rename, and opens
//! it with [`Database::open`], which migrates an older schema. A refused
//! restore leaves the current database as it was. The AI access log isn't
//! rolled back: rows newer than the backup's are carried over from the
//! database it replaced ([`access_log::carry_forward`]).
//!
//! **Running MCP servers during a restore.** From the moment the backup has
//! passed its checks until the restored database is open (and migrated),
//! [`restore`] holds the restore lock: the operating system's exclusive
//! lock (`File::try_lock`) on `<database>-restoring`, next to the database
//! ([`restore_lock_path`]). An MCP server keeps no connection open between
//! calls, and nor do the app's views: each opens the database for a call
//! through [`gate::open`], which checks [`restoring`] before and after
//! opening and refuses the call while the lock is held. So the swap never
//! races a reader, and the next call after the restore opens the restored
//! file. A call already running when the lock is taken finishes
//! first: the restore waits up to [`RELEASE_WAIT`] for its connection to
//! close. A second restore can't take the lock, so it is refused
//! ([`Error::RestoreLocked`]). No network, no messages between processes.
//! The calls refused meanwhile are recorded outside the database, in the
//! access log's pending file ([`access_log::pending`]); [`restore`] moves
//! them into the restored database's log once it's open.
//!
//! **What the lock guarantees.** It is the lock that says a restore is
//! running, not the file: the file is created by the first restore and
//! then stays, empty between restores. While a restore holds the lock,
//! every [`restoring`] check returns `true`. A check made before the lock
//! is taken (the file missing, or there but not yet locked) returns
//! `false`, and that's sound: [`restore`] changes nothing (the database,
//! its `-wal`/`-shm`, the backups) until it holds the lock, and then waits
//! for connections opened earlier to close, so such a check is the same as
//! one made before the restore started. The file is never deleted, so a
//! process can't lock a file that has already left the directory while
//! another locks a new one under the same name.
//!
//! **A restore that stops part-way** (crash, kill, power loss) can't leave a
//! lock behind: the operating system releases it with the process. MCP
//! calls go ahead at once, through [`Database::open_existing`]'s checks;
//! the database is complete at every step (see [`restore`]). The restore
//! writes a marker (its start time and the backup) into the file while it
//! holds the lock and empties the file when it ends, so a marker in a file
//! nobody holds means it stopped: [`check`] reports it ([`Interrupted`]),
//! and [`restore`] goes ahead over it.
//!
//! The lock relies on the file system's locks (`flock` on Unix,
//! `LockFileEx` on Windows). Local file systems have them; on a network
//! file system they may be missing or apply only within one machine. Where
//! locking fails, [`restoring`] returns the error and [`restore`] refuses.
//!
//! Nothing here reads or logs transaction contents; errors name files,
//! versions and SQLite's own messages only.

pub mod detail;
pub mod gate;
mod schema;
#[cfg(test)]
mod tests;

use std::collections::HashSet;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use chrono::{DateTime, Datelike, NaiveDateTime, TimeDelta, Utc};
use rusqlite::Connection;

use crate::access_log;
use crate::db::{self, Database, SchemaVersion};
use crate::inert::{MESSAGE_CAP, NAME_CAP, printable, shown};
use crate::setting;

/// The backups directory's name, next to the database file.
pub const BACKUPS_DIR: &str = "backups";

/// How many of the most recent automatic backups rotation keeps (besides
/// one per earlier month in [`KEEP_MONTHS`]). A default, not an invariant (`ARCHITECTURE.md`
/// → "Decision record: feature research", point 4).
pub const KEEP_RECENT: usize = 10;

/// How many calendar months before the current one (UTC) rotation keeps the
/// newest automatic backup of. Older monthly backups are deleted.
pub const KEEP_MONTHS: i32 = 12;

const NAME_PREFIX: &str = "orre-";
const NAME_SUFFIX: &str = ".db";
/// UTC, to the millisecond: `20261111T153012.345Z`.
const STAMP_FORMAT: &str = "%Y%m%dT%H%M%S%.3fZ";

/// Why a backup couldn't be taken, listed or restored. Messages name files
/// and schema versions, never anything stored in the database.
/// Paths and SQLite's message are shown through [`crate::inert`] (SLI-82).
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("couldn't {action} {}: {source}", shown(path))]
    Io {
        action: &'static str,
        path: PathBuf,
        #[source]
        source: io::Error,
    },

    #[error("database error: {}", printable(&.0.to_string(), MESSAGE_CAP))]
    Sqlite(#[from] rusqlite::Error),

    #[error(transparent)]
    Database(#[from] db::Error),

    #[error("{} isn't a SQLite database", shown(path))]
    NotADatabase { path: PathBuf },

    #[error("{} isn't an Orre database: it has no migration history", shown(path))]
    NotOrre { path: PathBuf },

    #[error(
        "{} failed SQLite's integrity check ({count} {}; the first: {})",
        shown(path),
        if *count == 1 { "problem" } else { "problems" },
        printable(first, MESSAGE_CAP)
    )]
    Integrity {
        path: PathBuf,
        count: usize,
        first: String,
    },

    /// From a newer Orre ([`db::Error::SchemaTooNew`]), or with a migration
    /// history that differs from this build's ([`db::Error::MigrationHistory`]).
    #[error("{} can't be restored: {source}", shown(path))]
    Incompatible {
        path: PathBuf,
        #[source]
        source: db::Error,
    },

    /// The backup's schema isn't what this build's migrations create at its
    /// version: a table, index, view or trigger they don't create, one they
    /// create that it lacks, or one with a different definition. `name` is
    /// the first such object's name, capped and quoted; its SQL isn't
    /// shown.
    #[error(
        "{} can't be restored: its schema {problem} {object_type} {name:?} (compared with \
         Orre's migrations at version {version}); nothing was restored and the current \
         database is unchanged",
        shown(path),
        object_type = printable(object_type, NAME_CAP)
    )]
    Schema {
        path: PathBuf,
        version: SchemaVersion,
        problem: SchemaProblem,
        object_type: String,
        name: String,
    },

    #[error(
        "the current database {} couldn't be backed up, so nothing was restored ({source}); \
         if it is damaged, move it and its -wal and -shm files aside first",
        shown(path)
    )]
    PreRestoreBackup {
        path: PathBuf,
        #[source]
        source: Box<Error>,
    },

    #[error(
        "{} is still open in another program (its -wal file remains); \
         close Orre and anything else using it, then restore again",
        shown(path)
    )]
    InUse { path: PathBuf },

    /// The backup is in place, but opening (and migrating) it failed. It is
    /// at its old version: migrations run in one transaction.
    #[error(
        "the backup was restored to {}, but it couldn't be opened ({source}){}",
        shown(path),
        match pre_restore {
            Some(backup) => format!("; the database it replaced is in {}", shown(backup)),
            None => String::new(),
        }
    )]
    RestoredButNotOpened {
        path: PathBuf,
        pre_restore: Option<PathBuf>,
        #[source]
        source: db::Error,
    },

    #[error(
        "{} exists without its database {}; it may hold changes, so move it aside \
         before restoring",
        shown(sidecar),
        shown(database)
    )]
    OrphanSidecar { sidecar: PathBuf, database: PathBuf },

    /// Another process holds the restore lock: a restore is running. A
    /// lock file nobody holds (one a crash left) doesn't cause this.
    #[error(
        "another restore is running (it holds the lock on {}); wait for it to finish, \
         then restore again",
        shown(lock)
    )]
    RestoreLocked { lock: PathBuf },

    /// The backup's AI clients couldn't all be switched off, or its kill
    /// switch kept off, before it replaced the database: nothing was
    /// restored ([`restore`]).
    #[error(
        "{} wasn't restored: AI access in it couldn't be switched off{}; \
         the current database is unchanged",
        shown(path),
        match source {
            Some(source) => format!(" ({source})"),
            None => String::new(),
        }
    )]
    AiAccessNotOff {
        path: PathBuf,
        #[source]
        source: Option<rusqlite::Error>,
    },

    /// [`delete`] was given something that isn't a backup in the backups
    /// directory.
    #[error("{} isn't a backup in {}", shown(name), shown(dir))]
    NotABackup { name: PathBuf, dir: PathBuf },
}

/// How a backup's schema differs from the migrations' ([`Error::Schema`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SchemaProblem {
    /// An object the migrations don't create.
    Extra,
    /// An object the migrations create, absent from the backup.
    Missing,
    /// An object both have, with a different definition.
    Changed,
}

impl std::fmt::Display for SchemaProblem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            SchemaProblem::Extra => "has an extra",
            SchemaProblem::Missing => "is missing the",
            SchemaProblem::Changed => "has a changed",
        })
    }
}

fn io_error(action: &'static str, path: &Path) -> impl FnOnce(io::Error) -> Error {
    let path = path.to_path_buf();
    move |source| Error::Io {
        action,
        path,
        source,
    }
}

/// Why a backup was taken. Its [`key`](Reason::key) is in the file name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Reason {
    /// Before an import commit.
    Import,
    /// Before pending migrations ran on an existing database.
    Migration,
    /// Before a restore replaced the database.
    Restore,
    /// Asked for: `orre backup`, the app's "Back up now".
    Manual,
}

impl Reason {
    pub const ALL: [Reason; 4] = [
        Reason::Import,
        Reason::Migration,
        Reason::Restore,
        Reason::Manual,
    ];

    /// The stable key in the file name.
    pub fn key(self) -> &'static str {
        match self {
            Reason::Import => "import",
            Reason::Migration => "migration",
            Reason::Restore => "restore",
            Reason::Manual => "manual",
        }
    }

    pub fn from_key(key: &str) -> Option<Reason> {
        Self::ALL.into_iter().find(|reason| reason.key() == key)
    }

    /// Whether Orre took it by itself. Only automatic backups rotate.
    pub fn is_automatic(self) -> bool {
        self != Reason::Manual
    }
}

/// A backup file in the backups directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Backup {
    pub path: PathBuf,
    pub reason: Reason,
    /// When it was taken (UTC, to the millisecond), from its name.
    pub taken_at: DateTime<Utc>,
    /// Its size in bytes.
    pub size: u64,
}

/// The backups directory for the database at `db_path`: `backups/` next
/// to it.
pub fn backups_dir(db_path: &Path) -> PathBuf {
    db_path
        .parent()
        .unwrap_or_else(|| Path::new(""))
        .join(BACKUPS_DIR)
}

/// A backup's file name: `orre-20261111T153012.345Z-import.db`.
/// `taken_at` is written to the millisecond.
pub fn file_name(reason: Reason, taken_at: DateTime<Utc>) -> String {
    format!(
        "{NAME_PREFIX}{}-{}{NAME_SUFFIX}",
        taken_at.format(STAMP_FORMAT),
        reason.key()
    )
}

/// The reason and time in a backup's file name, or `None` when `name` isn't
/// exactly one [`file_name`] writes.
pub fn parse_file_name(name: &str) -> Option<(Reason, DateTime<Utc>)> {
    let rest = name.strip_prefix(NAME_PREFIX)?.strip_suffix(NAME_SUFFIX)?;
    let (stamp, key) = rest.split_once('-')?;
    let reason = Reason::from_key(key)?;
    let taken_at = NaiveDateTime::parse_from_str(stamp, STAMP_FORMAT)
        .ok()?
        .and_utc();
    // Only the canonical spelling: no other digit counts or forms.
    (file_name(reason, taken_at) == name).then_some((reason, taken_at))
}

/// Takes a backup of `db` now, and rotates the automatic ones when
/// `reason` is automatic.
///
/// `VACUUM INTO` can't run inside an open transaction: callers take the
/// backup before they `BEGIN` (`import::commit` takes it before its
/// transaction). The snapshot is written to a hidden temporary file in the
/// backups directory, synced, and only then given its backup name, so a
/// half-written file never looks like a backup.
///
/// A failed rotation doesn't fail the backup: the new backup is there, and
/// the files rotation couldn't delete are logged and tried again next time.
pub fn create(db: &Database, reason: Reason) -> Result<Backup, Error> {
    let backup = snapshot(db.conn(), db.path(), reason)?;
    rotate_after(db.path(), reason, &backup.path);
    Ok(backup)
}

/// Takes a backup of the database file at `db_path` through a connection of
/// its own, for when there is no [`Database`] to pass to [`create`]:
///
/// - **before migrations** (the intended call site is `Database::open`, on
///   an existing database whose schema is older than this build's, after
///   `migrations::check` and before `migrations::run`), with
///   [`Reason::Migration`]: it reads the file at its old version and
///   changes nothing in it;
/// - before a restore ([`restore`] does this).
///
/// The file must exist and be a SQLite database. Nobody may hold a write
/// transaction open on it for longer than the busy timeout.
pub fn create_from_path(db_path: &Path, reason: Reason) -> Result<Backup, Error> {
    let conn = db::connect(db_path)?;
    conn.busy_timeout(db::BUSY_TIMEOUT)?;
    conn.pragma_update(None, "trusted_schema", false)?;
    let backup = snapshot(&conn, db_path, reason)?;
    drop(conn);
    rotate_after(db_path, reason, &backup.path);
    Ok(backup)
}

/// Like [`create_from_path`], on a connection the caller already has open
/// to `db_path` (e.g. `Database::open`'s, before it runs migrations). No
/// transaction may be open on `conn`.
// Unused until `Database::open` calls it before migrations (M1.28 wiring).
pub(crate) fn create_with_connection(
    conn: &Connection,
    db_path: &Path,
    reason: Reason,
) -> Result<Backup, Error> {
    let backup = snapshot(conn, db_path, reason)?;
    rotate_after(db_path, reason, &backup.path);
    Ok(backup)
}

/// Rotates after an automatic backup, never deleting `new_backup`, the one
/// just taken: with ten or more automatic backups dated after now (a clock
/// set back, or planted files) it would rank past the recent ones.
fn rotate_after(db_path: &Path, reason: Reason, new_backup: &Path) {
    if !reason.is_automatic() {
        return;
    }
    if let Err(err) = rotate_keeping(db_path, now(), Some(new_backup)) {
        tracing::warn!(error = %err, "couldn't rotate old backups");
    }
}

fn snapshot(conn: &Connection, db_path: &Path, reason: Reason) -> Result<Backup, Error> {
    let dir = backups_dir(db_path);
    db::create_private_dir(&dir).map_err(io_error("create", &dir))?;

    let partial = Scratch::create(&dir, "partial")?;
    let target = partial.path.to_str().ok_or_else(|| Error::Io {
        action: "write a backup to",
        path: dir.clone(),
        source: io::Error::new(io::ErrorKind::InvalidInput, "the path isn't valid UTF-8"),
    })?;
    // Into the empty `0600` file `Scratch::create` made: SQLite writes into
    // an existing empty file and keeps its mode.
    conn.execute("VACUUM INTO ?1", [target])?;
    finish_file(&partial.path)?;

    let (path, taken_at) = partial.publish(&dir, reason)?;
    sync_dir(&dir).map_err(io_error("sync", &dir))?;
    let size = fs::metadata(&path).map_err(io_error("read", &path))?.len();
    tracing::debug!(backup = %path.display(), "took a backup");
    Ok(Backup {
        path,
        reason,
        taken_at,
        size,
    })
}

/// The backups of the database at `db_path`, newest first. Files in the
/// backups directory whose names don't parse ([`parse_file_name`]) aren't
/// listed. No directory means no backups.
pub fn list(db_path: &Path) -> Result<Vec<Backup>, Error> {
    let dir = backups_dir(db_path);
    let entries = match fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(io_error("read", &dir)(err)),
    };
    let mut backups = Vec::new();
    for entry in entries {
        let entry = entry.map_err(io_error("read", &dir))?;
        let Some((reason, taken_at)) = entry.file_name().to_str().and_then(parse_file_name) else {
            continue;
        };
        let path = entry.path();
        // Not through symlinks: a link named like a backup isn't one.
        let metadata = fs::symlink_metadata(&path).map_err(io_error("read", &path))?;
        if !metadata.is_file() {
            continue;
        }
        backups.push(Backup {
            path,
            reason,
            taken_at,
            size: metadata.len(),
        });
    }
    backups.sort_by(newest_first);
    Ok(backups)
}

fn newest_first(a: &Backup, b: &Backup) -> std::cmp::Ordering {
    (b.taken_at, &b.path).cmp(&(a.taken_at, &a.path))
}

/// Which of `backups` rotation deletes at `now`: the automatic backups
/// [`kept`] finds [`Kept::Not`], newest first. Manual backups are never
/// selected. Equal times are ordered by path, so the choice doesn't depend
/// on the order of `backups`.
pub fn to_delete(backups: &[Backup], now: DateTime<Utc>) -> Vec<&Backup> {
    let mut delete: Vec<&Backup> = backups
        .iter()
        .zip(kept(backups, now))
        .filter(|(_, kept)| *kept == Kept::Not)
        .map(|(backup, _)| backup)
        .collect();
    delete.sort_by(|a, b| newest_first(a, b));
    delete
}

/// Why rotation keeps a backup at a given time, or that it doesn't: the
/// one rule behind [`to_delete`] and Settings' groups (`DESIGN.md` →
/// "Backups and restore": Recent, then One a month).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kept {
    /// One the user took, or among the [`KEEP_RECENT`] most recent
    /// automatic ones.
    Recent,
    /// Past the recent ones, the newest automatic backup of one of the
    /// [`KEEP_MONTHS`] calendar months before now's.
    Monthly,
    /// Neither: rotation deletes it the next time it runs.
    Not,
}

/// For each of `backups`, in their order, why rotation keeps it at `now`
/// ([`Kept`]): manual backups always; of the automatic ones, the
/// [`KEEP_RECENT`] most recent, and past them the newest of each of the
/// [`KEEP_MONTHS`] calendar months (UTC) before `now`'s (so at
/// `2026-11-19`, November 2025 to October 2026; November 2026's own
/// backups only count among the recent ones). A month whose newest backup
/// is a recent one has no monthly backup besides it. Equal times are
/// ordered by path.
pub fn kept(backups: &[Backup], now: DateTime<Utc>) -> Vec<Kept> {
    let mut automatic: Vec<usize> = (0..backups.len())
        .filter(|&index| backups[index].reason.is_automatic())
        .collect();
    automatic.sort_by(|&a, &b| newest_first(&backups[a], &backups[b]));

    let this_month = month_number(now);
    let mut months_kept = HashSet::new();
    let mut kept = vec![Kept::Recent; backups.len()];
    for (rank, index) in automatic.into_iter().enumerate() {
        let month = month_number(backups[index].taken_at);
        // Newest first, so the first one seen in a month is its newest.
        let monthly =
            (this_month - KEEP_MONTHS..this_month).contains(&month) && months_kept.insert(month);
        kept[index] = if rank < KEEP_RECENT {
            Kept::Recent
        } else if monthly {
            Kept::Monthly
        } else {
            Kept::Not
        };
    }
    kept
}

/// Months counted from year 0, so a January follows a December.
fn month_number(at: DateTime<Utc>) -> i32 {
    at.year() * 12 + at.month0() as i32
}

/// Deletes the automatic backups [`to_delete`] selects at `now`, and
/// returns their paths. Only files that parse as backup names are ever
/// considered. One that is already gone (another process rotated) is
/// skipped; if others can't be deleted, the rest still are and the first
/// error is returned.
pub fn rotate(db_path: &Path, now: DateTime<Utc>) -> Result<Vec<PathBuf>, Error> {
    rotate_keeping(db_path, now, None)
}

/// [`rotate`], leaving `keep` in place even when [`to_delete`] selects it.
fn rotate_keeping(
    db_path: &Path,
    now: DateTime<Utc>,
    keep: Option<&Path>,
) -> Result<Vec<PathBuf>, Error> {
    let backups = list(db_path)?;
    let mut deleted = Vec::new();
    let mut first_error = None;
    for backup in to_delete(&backups, now) {
        if Some(backup.path.as_path()) == keep {
            continue;
        }
        match fs::remove_file(&backup.path) {
            Ok(()) => deleted.push(backup.path.clone()),
            Err(err) if err.kind() == io::ErrorKind::NotFound => {}
            Err(err) => {
                first_error.get_or_insert_with(|| io_error("delete", &backup.path)(err));
            }
        }
    }
    match first_error {
        Some(err) => Err(err),
        None => Ok(deleted),
    }
}

/// Deletes one backup, named by its file name or by its path in the backups
/// directory, and returns it. Only a regular file in the backups directory
/// whose name parses ([`parse_file_name`]) is deleted: any other name, a path
/// into another directory, a directory or a symlink is refused
/// ([`Error::NotABackup`]) and nothing is touched. Manual backups can be
/// deleted this way; rotation never does.
pub fn delete(db_path: &Path, name_or_path: &Path) -> Result<Backup, Error> {
    let dir = backups_dir(db_path);
    let refuse = || Error::NotABackup {
        name: name_or_path.to_path_buf(),
        dir: dir.clone(),
    };
    let name = name_or_path.file_name().ok_or_else(refuse)?;
    let in_dir = match name_or_path.parent() {
        None => true,
        Some(parent) => parent.as_os_str().is_empty() || parent == dir,
    };
    let (reason, taken_at) = name
        .to_str()
        .and_then(parse_file_name)
        .filter(|_| in_dir)
        .ok_or_else(refuse)?;
    let path = dir.join(name);
    let metadata = match fs::symlink_metadata(&path) {
        Ok(metadata) if metadata.is_file() => metadata,
        Ok(_) => return Err(refuse()),
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Err(refuse()),
        Err(err) => return Err(io_error("read", &path)(err)),
    };
    fs::remove_file(&path).map_err(io_error("delete", &path))?;
    Ok(Backup {
        path,
        reason,
        taken_at,
        size: metadata.len(),
    })
}

/// The total size in bytes of `backups`.
pub fn total_size(backups: &[Backup]) -> u64 {
    backups.iter().map(|backup| backup.size).sum()
}

/// What restoring a backup would do: [`check`]'s answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RestoreCheck {
    /// The backup file as given.
    pub path: PathBuf,
    /// The reason and time in its name, when it has a backup name.
    pub named: Option<(Reason, DateTime<Utc>)>,
    /// The backup's schema version.
    pub schema_version: SchemaVersion,
    /// This build's schema version: a backup below it is migrated after
    /// restoring.
    pub supported_version: SchemaVersion,
    /// The database a restore would replace.
    pub current: Current,
    /// An earlier restore that stopped before it finished, if the lock file
    /// records one. The current database is then either the one that
    /// restore replaced or its backup (complete either way); a restore goes
    /// ahead over it and backs it up first.
    pub interrupted: Option<Interrupted>,
}

/// The database a restore replaces.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Current {
    /// No file (or an empty one): nothing to back up first.
    Missing,
    /// A database at this schema version.
    At(SchemaVersion),
    /// A file that SQLite can't read. A restore would fail to back it up.
    Unreadable,
}

/// What a restore did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Restored {
    /// The restored backup's schema version.
    pub from_version: SchemaVersion,
    /// The version it was migrated to, when it was older than this build's.
    pub migrated_to: Option<SchemaVersion>,
    /// The backup of the database it replaced, when there was one.
    pub pre_restore: Option<Backup>,
    /// How many access-log rows newer than the backup's were carried over
    /// from the database it replaced ([`access_log::carry_forward`]);
    /// `None` when that failed (they're still in [`Restored::pre_restore`]).
    pub log_rows_carried: Option<usize>,
}

/// Checks `backup` as [`restore`] would, without restoring it, and reports
/// the database it would replace. Changes nothing: the checks run on a
/// temporary copy next to the database, which is removed again. (The data
/// directory is created, `0700`, if it doesn't exist.)
pub fn check(db_path: &Path, backup: &Path) -> Result<RestoreCheck, Error> {
    let (staged, schema_version) = stage(db_path, backup)?;
    drop(staged);
    let current = if is_non_empty_file(db_path)? {
        match db::peek_schema_version(db_path) {
            Ok(version) => Current::At(version),
            Err(db::Error::Sqlite(_)) => Current::Unreadable,
            Err(err) => return Err(err.into()),
        }
    } else {
        Current::Missing
    };
    Ok(RestoreCheck {
        path: backup.to_path_buf(),
        named: backup
            .file_name()
            .and_then(|name| name.to_str())
            .and_then(parse_file_name),
        schema_version,
        supported_version: Database::supported_schema_version(),
        current,
        interrupted: interrupted(db_path)?,
    })
}

/// Restores `backup` over the database at `db_path`, then opens it with
/// [`Database::open`] so an older schema is migrated.
///
/// In order:
///
/// 1. `backup` is copied next to the database (`0600`), and the copy is
///    checked: a SQLite database that passes `PRAGMA integrity_check`, with
///    Orre's migration history matching this build's and a schema no
///    newer. The user's file is only ever read, so the check can't change
///    it (or leave `-wal`/`-shm` files beside it).
/// 2. The current database, if there is one, is checkpointed and closed:
///    if its `-wal` or `-shm` stays, another program has it open and
///    nothing is restored. Then it is backed up ([`Reason::Restore`]). If
///    it can't be (e.g. it's damaged), nothing is restored: move it aside
///    to restore over it.
/// 3. It is checkpointed again and its sidecar files go.
/// 4. The checked copy is renamed over the database, and the directory
///    synced.
///
/// Any failure up to step 4 leaves the current database untouched and no
/// temporary file behind. If [`Database::open`] then fails (e.g. a
/// migration), the error is [`Error::RestoredButNotOpened`]: the backup is
/// in place at its old version (migrations are one transaction) and the
/// pre-restore backup holds what it replaced.
///
/// If the process stops part-way (crash, kill, power loss), the database
/// is still complete. Up to step 4 it is the current one, untouched (a
/// `-wal` left by step 2 is SQLite's to recover). The copy is synced before
/// step 4's rename, which is atomic, so after it the database is the
/// backup. A migration in [`Database::open`] is one transaction, so the
/// backup is then at its old version or migrated. A hidden
/// `.orre-restore-…` copy may be left next to the database, or a
/// `.orre-partial-…` in the backups directory; nothing reads them, and
/// they can be deleted.
///
/// AI access is switched off. Before step 4, every MCP client in the
/// staged copy is switched off at `aggregate`, and its kill switch is set
/// off if the current database's is off (or can't be read); both are read
/// back. If that fails, or doesn't hold when read back, nothing is
/// restored ([`Error::AiAccessNotOff`]); the user turns clients back on
/// afterwards. A backup whose triggers, views, tables or indexes differ
/// from the migrations' is refused before this, when the copy is checked
/// (`schema::check`, in `check_copy`); the read-back is the second layer,
/// for a write that doesn't take effect.
///
/// No other Orre process may hold the database open during a restore:
/// one that does keeps reading the replaced file. MCP servers and the app's
/// views open it per call through [`gate::open`], so they don't; step 2
/// notices any other open connection in WAL mode (after waiting
/// [`RELEASE_WAIT`]), but it can't rule one out.
///
/// Once it's open (and migrated), the access-log rows the replaced database
/// has that are newer than the backup's newest are copied in from the
/// pre-restore backup, and rows past the log's 12-month retention deleted
/// ([`access_log::carry_forward`]). Then the calls MCP servers refused while
/// the lock was held, waiting in the access log's pending file, are moved
/// in ([`access_log::pending`]). Neither can fail the restore: a failed
/// carry is [`Restored::log_rows_carried`] `None`.
///
/// From step 2 until the restored database is open, the restore lock
/// ([`restore_lock_path`]) is held: MCP servers refuse calls while it is,
/// and a call already running gets [`RELEASE_WAIT`] to finish. Another
/// restore holding it is [`Error::RestoreLocked`]. A lock file that a
/// stopped restore left (nobody holds it) is taken over: whichever step
/// that restore stopped at, the database is complete, and it is backed up
/// before it is replaced. [`check`] reports it as [`Interrupted`].
pub fn restore(db_path: &Path, backup: &Path) -> Result<Restored, Error> {
    let exists = is_non_empty_file(db_path)?;
    if !db_path.exists() {
        for suffix in ["-wal", "-journal"] {
            let sidecar = db::sidecar(db_path, suffix);
            if sidecar.exists() {
                return Err(Error::OrphanSidecar {
                    sidecar,
                    database: db_path.to_path_buf(),
                });
            }
        }
    }

    let (staged, from_version) = stage(db_path, backup)?;
    // Held until the restored database is open; emptied and released on
    // every return.
    let _lock = RestoreLock::acquire(db_path, backup)?;

    // Refuse an open database before backing it up, and again after (the
    // backup's own connection has come and gone).
    let pre_restore = if exists {
        let backup = release_waiting(db_path)
            .and_then(|()| create_from_path(db_path, Reason::Restore))
            .map_err(|source| match source {
                Error::InUse { .. } => source,
                source => Error::PreRestoreBackup {
                    path: db_path.to_path_buf(),
                    source: Box::new(source),
                },
            })?;
        Some(backup)
    } else {
        None
    };
    // Read under the lock, before the final check that nothing has the
    // database open (reading it may leave a `-wal` behind until it closes).
    let keep_switch_off = exists && !kill_switch_on(db_path);
    switch_ai_access_off(&staged.path, backup, keep_switch_off)?;
    if db_path.exists() {
        release_waiting(db_path)?;
    }
    // A leftover `-shm` without a `-wal` holds nothing; SQLite rebuilds it.
    remove_if_exists(&db::sidecar(db_path, "-shm"))?;

    fs::rename(&staged.path, db_path).map_err(io_error("replace", db_path))?;
    staged.disarm();
    if let Some(dir) = db_path.parent().filter(|dir| !dir.as_os_str().is_empty()) {
        sync_dir(dir).map_err(io_error("sync", dir))?;
    }

    let opened =
        Database::open(db_path).and_then(|db| db.schema_version().map(|version| (db, version)));
    let (mut db, version) = opened.map_err(|source| Error::RestoredButNotOpened {
        path: db_path.to_path_buf(),
        pre_restore: pre_restore.as_ref().map(|backup| backup.path.clone()),
        source,
    })?;
    // The access-log rows written since the backup was taken stay in the
    // log: the backup's copy stops at the backup. A failure is reported, not
    // an error: the restore itself is done, and the rows are in the
    // pre-restore backup.
    let log_rows_carried = match &pre_restore {
        None => Some(0),
        Some(replaced) => match access_log::carry_forward(&mut db, &replaced.path) {
            Ok(carried) => Some(carried),
            Err(error) => {
                tracing::warn!("couldn't carry the access log forward after a restore");
                tracing::debug!(%error, "access log carry error");
                None
            }
        },
    };
    // Calls MCP servers refused while the lock was held (and any still
    // waiting from before) go into the restored database's log. A failure
    // leaves them waiting for the next call: the restore itself is done.
    match access_log::pending::flush(&mut db) {
        Ok(flushed) => tracing::debug!(?flushed, "moved refused calls into the access log"),
        Err(error) => {
            tracing::warn!("couldn't move refused MCP calls into the access log after a restore");
            tracing::debug!(%error, "pending access log error");
        }
    }
    drop(db);
    Ok(Restored {
        from_version,
        migrated_to: (version != from_version).then_some(version),
        pre_restore,
        log_rows_carried,
    })
}

/// Copies `backup` next to the database and checks the copy. Returns the
/// copy (removed on drop unless disarmed), self-contained in rollback
/// journal mode with no sidecar files, and its schema version.
fn stage(db_path: &Path, backup: &Path) -> Result<(Scratch, SchemaVersion), Error> {
    let dir = db_path
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    db::create_private_dir(dir).map_err(io_error("create", dir))?;

    let staged = Scratch::create(dir, "restore")?;
    copy_into(backup, &staged.path)?;
    // A copied live database may have committed pages in its -wal only.
    let wal = db::sidecar(backup, "-wal");
    if wal.exists() {
        let staged_wal = db::sidecar(&staged.path, "-wal");
        create_private_file(&staged_wal)?;
        copy_into(&wal, &staged_wal)?;
    }

    let version = check_copy(&staged.path, backup)?;
    for suffix in ["-wal", "-shm", "-journal"] {
        remove_if_exists(&db::sidecar(&staged.path, suffix))?;
    }
    finish_file(&staged.path)?;
    Ok((staged, version))
}

/// Whether the kill switch of the database at `db_path` is on. `false`
/// when it can't be read: a restore then keeps AI access off.
fn kill_switch_on(db_path: &Path) -> bool {
    let read = db::inspect(db_path)
        .map_err(|err| err.to_string())
        .and_then(|conn| setting::mcp_enabled_on(&conn).map_err(|err| err.to_string()));
    read.unwrap_or_else(|error| {
        tracing::debug!(%error, "couldn't read the kill switch before a restore");
        false
    })
}

/// Switches every MCP client in the staged copy at `copy` off, back at
/// `aggregate`, and its kill switch off when `switch_off`, in one
/// transaction. Both are read back after both writes, before committing:
/// a trigger in the backup's schema could turn a write into a no-op, or
/// undo one when the other fires it. `check_copy` has already refused a
/// schema that isn't the migrations', so this is the second layer. A copy
/// older than the clients' tables
/// has none to switch off. The copy is synced again.
fn switch_ai_access_off(copy: &Path, backup: &Path, switch_off: bool) -> Result<(), Error> {
    let refused = |source: Option<rusqlite::Error>| Error::AiAccessNotOff {
        path: backup.to_path_buf(),
        source,
    };
    let mut conn = db::connect(copy)?;
    conn.busy_timeout(db::BUSY_TIMEOUT)?;
    conn.pragma_update(None, "trusted_schema", false)?;
    let tx = conn.transaction()?;
    // Any object by that name, so a view standing in for a table is
    // written to (and read back) too.
    let has = |name: &str| -> rusqlite::Result<bool> {
        tx.query_row(
            "SELECT EXISTS (SELECT 1 FROM sqlite_schema WHERE name = ?1)",
            [name],
            |row| row.get(0),
        )
    };
    let clients = has("mcp_client")?;
    let switch = switch_off && has("setting")?;

    if clients {
        tx.execute(
            "UPDATE mcp_client SET enabled = 0, access_level = 'aggregate'",
            [],
        )
        .map_err(|err| refused(Some(err)))?;
    }
    if switch {
        setting::set_mcp_enabled_on(&tx, false).map_err(|err| match err {
            setting::Error::Database(err) => refused(Some(err)),
            _ => refused(None),
        })?;
    }

    if clients {
        let left_on: bool = tx
            .query_row(
                "SELECT EXISTS (SELECT 1 FROM mcp_client \
                 WHERE enabled IS NOT 0 OR access_level IS NOT 'aggregate')",
                [],
                |row| row.get(0),
            )
            .map_err(|err| refused(Some(err)))?;
        if left_on {
            return Err(refused(None));
        }
    }
    if switch {
        match setting::mcp_enabled_on(&tx) {
            Ok(false) => {}
            Ok(true) | Err(setting::Error::Invalid { .. } | setting::Error::Rejected { .. }) => {
                return Err(refused(None));
            }
            Err(setting::Error::Database(err)) => return Err(refused(Some(err))),
        }
    }
    tx.commit().map_err(|err| refused(Some(err)))?;
    drop(conn);
    if db::sidecar(copy, "-journal").exists() {
        return Err(Error::Io {
            action: "finish",
            path: copy.to_path_buf(),
            source: io::Error::other("its rollback journal remains"),
        });
    }
    finish_file(copy)
}

/// The checks on the staged copy at `copy` of `backup` (named in errors).
fn check_copy(copy: &Path, backup: &Path) -> Result<SchemaVersion, Error> {
    let not_a_database = |err: rusqlite::Error| match err.sqlite_error_code() {
        Some(rusqlite::ErrorCode::NotADatabase) => Error::NotADatabase {
            path: backup.to_path_buf(),
        },
        Some(rusqlite::ErrorCode::DatabaseCorrupt) => Error::Integrity {
            path: backup.to_path_buf(),
            count: 1,
            first: err.to_string(),
        },
        _ => Error::Sqlite(err),
    };

    let conn = db::connect(copy)?;
    conn.busy_timeout(db::BUSY_TIMEOUT)?;
    conn.pragma_update(None, "trusted_schema", false)
        .map_err(not_a_database)?;

    let problems: Vec<String> = conn
        .prepare("PRAGMA integrity_check")
        .and_then(|mut statement| {
            statement
                .query_map([], |row| row.get(0))?
                .collect::<Result<_, _>>()
        })
        .map_err(not_a_database)?;
    if problems != ["ok"] {
        return Err(Error::Integrity {
            path: backup.to_path_buf(),
            count: problems.len(),
            first: problems.into_iter().next().unwrap_or_default(),
        });
    }

    let version = db::check_schema(&conn).map_err(|err| match err {
        db::Error::SchemaTooNew { .. } | db::Error::MigrationHistory { .. } => {
            Error::Incompatible {
                path: backup.to_path_buf(),
                source: err,
            }
        }
        db::Error::Sqlite(err) => not_a_database(err),
        other => Error::Database(other),
    })?;
    if version == 0 {
        return Err(Error::NotOrre {
            path: backup.to_path_buf(),
        });
    }
    schema::check(&conn, version, backup)?;

    // Fold any -wal into the file; `Database::open` switches it back.
    let mode: String =
        conn.pragma_update_and_check(None, "journal_mode", "delete", |row| row.get(0))?;
    if !mode.eq_ignore_ascii_case("delete") {
        return Err(Error::Io {
            action: "fold the -wal into",
            path: copy.to_path_buf(),
            source: io::Error::other(format!("SQLite kept it in {mode} mode")),
        });
    }
    Ok(version)
}

/// How long [`restore`] waits for connections to the database to close
/// once it holds the restore lock: a running MCP call finishes and closes
/// its connection, and new calls are refused. Core's own tests wait a
/// second: the refusals they check would otherwise each wait out the five.
pub const RELEASE_WAIT: Duration = Duration::from_secs(if cfg!(test) { 1 } else { 5 });

/// How long [`restore`] retries taking the restore lock before reporting
/// [`Error::RestoreLocked`]. An MCP server's check holds a shared lock for
/// an instant; a restore that is really running holds it for seconds.
const LOCK_WAIT: Duration = Duration::from_secs(1);

/// The restore lock for the database at `db_path`: `<database>-restoring`,
/// next to it. The file stays once a restore has created it; what counts
/// is whether a process holds the operating system's lock on it (see the
/// module docs).
pub fn restore_lock_path(db_path: &Path) -> PathBuf {
    db::sidecar(db_path, "-restoring")
}

/// Whether a restore is replacing the database at `db_path` now: a
/// running process holds the restore lock ([`restore_lock_path`]). A lock
/// file that nobody holds (one a crashed restore left, or the empty file a
/// finished one leaves) is `false`. [`gate::open`] checks this before and
/// after opening the database for a call, and refuses the call while it's
/// `true`.
///
/// The check takes a shared lock for an instant, so it never waits. An
/// error means the lock file exists but can't be opened or locked (its
/// permissions, or a file system without locks): whether a restore is
/// running is unknown.
pub fn restoring(db_path: &Path) -> io::Result<bool> {
    let file = match File::open(restore_lock_path(db_path)) {
        Ok(file) => file,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(err) => return Err(err),
    };
    match file.try_lock_shared() {
        // Released when `file` closes.
        Ok(()) => Ok(false),
        Err(TryLockError::WouldBlock) => Ok(true),
        Err(TryLockError::Error(err)) => Err(err),
    }
}

/// A restore that took the restore lock and never finished: the process
/// stopped (crashed, killed, lost power) before it released the lock.
/// [`check`] reports it; [`restore`] goes ahead over it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Interrupted {
    /// When that restore started, if the lock file says.
    pub started: Option<DateTime<Utc>>,
    /// The backup it was restoring, if the lock file says.
    pub backup: Option<PathBuf>,
}

impl Interrupted {
    /// Reads the marker a restore writes into its lock file: `None` when
    /// it's empty (no restore, or one that finished).
    fn parse(marker: &str) -> Option<Interrupted> {
        if marker.trim().is_empty() {
            return None;
        }
        let mut lines = marker.lines();
        let started = lines
            .next()
            .and_then(|line| DateTime::parse_from_rfc3339(line.trim()).ok())
            .map(|time| time.with_timezone(&Utc));
        let backup = lines
            .next()
            .filter(|line| !line.is_empty())
            .map(PathBuf::from);
        Some(Interrupted { started, backup })
    }
}

/// The interrupted restore the lock file records, if nobody holds the lock
/// now (a running restore isn't interrupted; [`restore`] refuses to run
/// beside it).
fn interrupted(db_path: &Path) -> Result<Option<Interrupted>, Error> {
    let path = restore_lock_path(db_path);
    let mut file = match File::open(&path) {
        Ok(file) => file,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(io_error("read", &path)(err)),
    };
    match file.try_lock_shared() {
        Ok(()) => {}
        Err(TryLockError::WouldBlock) => return Ok(None),
        Err(TryLockError::Error(err)) => return Err(io_error("lock", &path)(err)),
    }
    let mut marker = String::new();
    // A marker is two short lines; anything longer isn't Orre's.
    (&mut file)
        .take(4096)
        .read_to_string(&mut marker)
        .map_err(io_error("read", &path))?;
    Ok(Interrupted::parse(&marker))
}

/// The held restore lock. Dropping it empties the file and closes it, which
/// releases the lock; the file stays.
struct RestoreLock {
    file: File,
    path: PathBuf,
    /// Cleared only by tests, to leave the lock file as a crash would.
    clear_on_drop: bool,
}

impl RestoreLock {
    /// Takes the restore lock for the database at `db_path`, creating the
    /// file (`0600`) if needed, and writes a marker naming `backup`. A lock
    /// another process holds is retried for [`LOCK_WAIT`], then refused with
    /// [`Error::RestoreLocked`]. A file nobody holds is taken over, whatever
    /// it says.
    fn acquire(db_path: &Path, backup: &Path) -> Result<RestoreLock, Error> {
        let path = restore_lock_path(db_path);
        let mut options = OpenOptions::new();
        options.read(true).write(true).create(true).truncate(false);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut file = options.open(&path).map_err(io_error("create", &path))?;

        let started = Instant::now();
        loop {
            match file.try_lock() {
                Ok(()) => break,
                Err(TryLockError::WouldBlock) if started.elapsed() < LOCK_WAIT => {
                    std::thread::sleep(Duration::from_millis(20));
                }
                Err(TryLockError::WouldBlock) => return Err(Error::RestoreLocked { lock: path }),
                Err(TryLockError::Error(err)) => return Err(io_error("lock", &path)(err)),
            }
        }

        let mut previous = String::new();
        (&mut file)
            .take(4096)
            .read_to_string(&mut previous)
            .map_err(io_error("read", &path))?;
        if Interrupted::parse(&previous).is_some() {
            tracing::warn!(
                path = %path.display(),
                "a previous restore didn't finish; restoring over its lock"
            );
        }
        let marker = format!(
            "{}\n{}\n",
            now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
            backup.display()
        );
        file.set_len(0)
            .and_then(|()| file.seek(SeekFrom::Start(0)))
            .and_then(|_| file.write_all(marker.as_bytes()))
            .and_then(|()| file.sync_data())
            .map_err(io_error("write", &path))?;
        Ok(RestoreLock {
            file,
            path,
            clear_on_drop: true,
        })
    }

    /// Releases the lock the way the operating system does when the process
    /// dies: the file is closed with its marker still in it.
    #[cfg(test)]
    fn crash(mut self) {
        self.clear_on_drop = false;
    }
}

impl Drop for RestoreLock {
    fn drop(&mut self) {
        if !self.clear_on_drop {
            return;
        }
        // Emptied while still held; closing `file` then releases the lock.
        if let Err(error) = self.file.set_len(0).and_then(|()| self.file.sync_data()) {
            tracing::warn!(
                %error,
                path = %self.path.display(),
                "couldn't clear the restore lock; the next restore will report it as interrupted"
            );
        }
    }
}

/// [`release`], retried for up to [`RELEASE_WAIT`] while the database is
/// in use: a call that was running when the restore lock appeared closes
/// its connection when it finishes.
fn release_waiting(db_path: &Path) -> Result<(), Error> {
    let started = Instant::now();
    loop {
        match release(db_path) {
            Err(Error::InUse { .. }) if started.elapsed() < RELEASE_WAIT => {
                std::thread::sleep(Duration::from_millis(50));
            }
            result => return result,
        }
    }
}

/// Checkpoints the database at `db_path` and closes it again, so its
/// `-wal` and `-shm` go. If they remain, another connection has it open.
fn release(db_path: &Path) -> Result<(), Error> {
    let conn = db::connect(db_path)?;
    conn.busy_timeout(db::BUSY_TIMEOUT)?;
    conn.pragma_update(None, "trusted_schema", false)?;
    // Reading rolls back a hot journal; the checkpoint empties the -wal.
    conn.query_row("SELECT count(*) FROM sqlite_schema", [], |_| Ok(()))?;
    conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))?;
    drop(conn);
    for suffix in ["-wal", "-journal"] {
        if db::sidecar(db_path, suffix).exists() {
            return Err(Error::InUse {
                path: db_path.to_path_buf(),
            });
        }
    }
    Ok(())
}

/// A file Orre is writing that isn't a backup (or the database) yet:
/// hidden, `0600`, and removed with its sidecars when dropped unless
/// [`disarm`](Scratch::disarm)ed or published.
struct Scratch {
    path: PathBuf,
    armed: bool,
}

impl Scratch {
    /// Creates `.orre-<kind>-<pid>-<n>.db` in `dir`, empty, `0600`. The
    /// name never parses as a backup's.
    fn create(dir: &Path, kind: &str) -> Result<Scratch, Error> {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        loop {
            let n = COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = dir.join(format!(".orre-{kind}-{}-{n}.db", std::process::id()));
            match create_private_file(&path) {
                Ok(()) => return Ok(Scratch { path, armed: true }),
                // Left by a crashed process that had the same ID.
                Err(Error::Io { source, .. }) if source.kind() == io::ErrorKind::AlreadyExists => {}
                Err(err) => return Err(err),
            }
        }
    }

    fn disarm(mut self) {
        self.armed = false;
    }

    /// Gives the file its backup name in `dir`, without replacing a file
    /// that has that name: within a process times strictly increase, and a
    /// name another process took moves on to the next millisecond.
    fn publish(self, dir: &Path, reason: Reason) -> Result<(PathBuf, DateTime<Utc>), Error> {
        loop {
            let taken_at = next_stamp();
            let target = dir.join(file_name(reason, taken_at));
            match fs::hard_link(&self.path, &target) {
                Ok(()) => {
                    // `self` drops here and removes the temporary name.
                    return Ok((target, taken_at));
                }
                Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
                // A file system without hard links: rename, after checking.
                Err(_) => {
                    if target.try_exists().map_err(io_error("read", &target))? {
                        continue;
                    }
                    fs::rename(&self.path, &target).map_err(io_error("name", &target))?;
                    self.disarm();
                    return Ok((target, taken_at));
                }
            }
        }
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        for path in [
            self.path.clone(),
            db::sidecar(&self.path, "-wal"),
            db::sidecar(&self.path, "-shm"),
            db::sidecar(&self.path, "-journal"),
        ] {
            if let Err(err) = fs::remove_file(&path)
                && err.kind() != io::ErrorKind::NotFound
            {
                tracing::warn!(file = %path.display(), error = %err, "couldn't remove a temporary file");
            }
        }
    }
}

/// The current time, to the millisecond.
fn now() -> DateTime<Utc> {
    let now = DateTime::<Utc>::from(SystemTime::now());
    DateTime::from_timestamp_millis(now.timestamp_millis()).unwrap_or(now)
}

/// A backup time: now, or a millisecond after the last one this process
/// gave out, so two backups never get the same name.
fn next_stamp() -> DateTime<Utc> {
    static LAST: Mutex<Option<DateTime<Utc>>> = Mutex::new(None);
    let now = now();
    let mut last = LAST.lock().unwrap_or_else(PoisonError::into_inner);
    let stamp = match *last {
        Some(previous) if now <= previous => previous + TimeDelta::milliseconds(1),
        _ => now,
    };
    *last = Some(stamp);
    stamp
}

fn create_private_file(path: &Path) -> Result<(), Error> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path).map_err(io_error("create", path))?;
    Ok(())
}

/// Copies `from` into the existing file `to` (keeping `to`'s mode).
fn copy_into(from: &Path, to: &Path) -> Result<(), Error> {
    let mut source = File::open(from).map_err(io_error("read", from))?;
    let mut target = OpenOptions::new()
        .write(true)
        .truncate(true)
        .open(to)
        .map_err(io_error("write", to))?;
    io::copy(&mut source, &mut target).map_err(io_error("copy", from))?;
    Ok(())
}

/// Makes sure `file` is `0600` and on disk.
fn finish_file(file: &Path) -> Result<(), Error> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(file, fs::Permissions::from_mode(0o600))
            .map_err(io_error("protect", file))?;
    }
    File::open(file)
        .and_then(|file| file.sync_all())
        .map_err(io_error("sync", file))
}

/// Syncs a directory, so a rename in it survives a crash.
pub(crate) fn sync_dir(dir: &Path) -> io::Result<()> {
    #[cfg(unix)]
    File::open(dir)?.sync_all()?;
    #[cfg(not(unix))]
    let _ = dir;
    Ok(())
}

fn remove_if_exists(path: &Path) -> Result<(), Error> {
    match fs::remove_file(path) {
        Err(err) if err.kind() != io::ErrorKind::NotFound => Err(io_error("remove", path)(err)),
        _ => Ok(()),
    }
}

fn is_non_empty_file(path: &Path) -> Result<bool, Error> {
    match fs::metadata(path) {
        Ok(metadata) => Ok(metadata.is_file() && metadata.len() > 0),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(err) => Err(io_error("read", path)(err)),
    }
}
