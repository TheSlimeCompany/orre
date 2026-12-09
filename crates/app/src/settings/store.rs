//! Reading and changing what Settings shows (`docs/ARCHITECTURE.md` →
//! "Decision record: Settings, AI access and backups (built)").
//!
//! As [`crate::accounts::store::AccountStore`]: the app holds no
//! connection, so each call opens the database at the path it was given,
//! creating and migrating it as the CLI does, through [`gate::open`], which
//! checks the restore lock. The rules are core's: [`orre_core::setting`]
//! (the kill switch and the month start), [`orre_core::mcp_client`],
//! [`orre_core::access_log`], [`orre_core::backup`] and
//! [`orre_core::export`]. The CLI's
//! `ai-access`, `backup`, `restore` and `export` are the reference
//! behaviour; this shows nothing they don't (no result hash).
//!
//! Backing up, checking a backup and restoring run on a background thread
//! (the store is `Send`), and so does [`SettingsStore::load_ai`] when the
//! live updates read the clients again (`SettingsView::reload_clients`: its
//! cost grows with the access log, 129 ms with a year of heavy use, LU.6).
//! The rest is small and runs on the main thread.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use chrono::{DateTime, Duration, Utc};
use orre_core::access_log::activity::{self, Cursor, Query};
use orre_core::access_log::{self, Outcome};
use orre_core::backup::detail::{self, Assessment, Contents, Since};
use orre_core::backup::{self, Backup, Reason, Restored, gate};
use orre_core::clock;
use orre_core::db::Database;
use orre_core::export::{self, Counts, Format, Options};
use orre_core::mcp_client::{self, AccessLevel, ClientName, ClientStatus, Enabling};
use orre_core::reporting::period::MonthStart;
use orre_core::{account, schedule, setting, tag};

use super::data::{
    AiData, BackupRow, BackupsData, ClientRow, Clock, ExportChoices, LogFilter, LogPage, LogRow,
    Period, RequestRow,
};
use crate::accounts::store::StoreError;

/// How many calls a page of the access log holds.
pub const LOG_PAGE: u32 = 100;

/// The tools that write to the Inbox, from the MCP server's registry (core
/// doesn't know which tools exist).
fn writing_tools() -> &'static HashSet<&'static str> {
    static TOOLS: OnceLock<HashSet<&'static str>> = OnceLock::new();
    TOOLS.get_or_init(|| {
        orre_mcp::tools::registry()
            .all()
            .filter(|tool| tool.spec().writes != orre_mcp::registry::Writes::Nothing)
            .map(|tool| tool.spec().name)
            .collect()
    })
}

/// Whether `tool` writes to the Inbox.
pub fn writes(tool: &str) -> bool {
    writing_tools().contains(tool)
}

/// `time` in the computer's time zone; UTC when that can't be read.
pub fn local(time: DateTime<Utc>) -> chrono::NaiveDateTime {
    clock::local(&[time])
        .ok()
        .and_then(|times| times.into_iter().next())
        .unwrap_or_else(|| time.naive_utc())
}

/// Where the access log's Today starts: today's date at 00:00, local, as
/// a stored UTC timestamp.
fn start_of_today(clock: &Clock) -> String {
    let local_midnight = clock.today.and_hms_opt(0, 0, 0).unwrap_or_default();
    // Local midnight's own offset, not the offset now: on a day the clocks
    // change, the two differ once they have.
    let midnight = clock::utc_of_local(local_midnight).unwrap_or_else(|_| local_midnight.and_utc());
    activity::timestamp(midnight)
}

#[cfg(test)]
thread_local! {
    /// A fixed [`now`] for a test, so what it shows doesn't hang on the
    /// date it runs.
    pub(crate) static FIXED_NOW: std::cell::Cell<Option<Clock>> =
        const { std::cell::Cell::new(None) };
}

/// The time now, and today's local date.
pub fn now() -> Result<Clock, StoreError> {
    #[cfg(test)]
    if let Some(clock) = FIXED_NOW.with(std::cell::Cell::get) {
        return Ok(clock);
    }
    Ok(Clock {
        now: clock::now()?,
        today: schedule::local_today()?,
    })
}

/// Settings' reads and writes on the database at `database`.
#[derive(Clone, Debug)]
pub struct SettingsStore {
    database: PathBuf,
}

impl SettingsStore {
    pub fn new(database: PathBuf) -> Self {
        Self { database }
    }

    /// The database file.
    pub fn database(&self) -> &Path {
        &self.database
    }

    fn open(&self) -> Result<Database, StoreError> {
        Ok(gate::open(&self.database, Database::open)?)
    }

    /// The kill switch, the clients and the requests, with what each did
    /// in the 7 days before `clock`. First moves any calls refused while
    /// the database couldn't be opened into the log, as `orre ai-access`
    /// does (a failure leaves them for next time).
    pub fn load_ai(&self, clock: &Clock) -> Result<AiData, StoreError> {
        let mut db = self.open()?;
        if let Err(error) = access_log::pending::flush(&mut db) {
            tracing::warn!(%error, "couldn't move refused calls into the access log");
        }
        let reader = db.reader()?;
        let week = activity::timestamp(clock.now - Duration::days(7));
        let recent = activity::activity(&reader, Some(&week), writes)?;
        let ever = activity::activity(&reader, None, writes)?;
        let written = activity::written(&reader, &week)?;
        let calls_week = activity::count(
            &reader,
            &Query {
                since: Some(week),
                ..Query::default()
            },
        )?;
        let midnight = start_of_today(clock);
        let refused_today: u64 = activity::activity(&reader, Some(&midnight), writes)?
            .values()
            .map(activity::ClientActivity::refused_total)
            .sum();
        let seen = |at: &Option<String>| at.as_deref().and_then(clock::parse_stored).map(local);
        let mut clients = Vec::new();
        let mut requests = Vec::new();
        for info in mcp_client::list(&reader)? {
            let name = info.name.as_str().to_owned();
            match info.status {
                ClientStatus::Known => clients.push(ClientRow {
                    last_seen: seen(&info.last_seen_at),
                    week: recent.get(&name).cloned().unwrap_or_default(),
                    written: written.get(&name).copied().unwrap_or_default(),
                    enabled: info.enabled,
                    level: info.level,
                    name: info.name,
                }),
                ClientStatus::Requested => requests.push(RequestRow {
                    last_tried: seen(&info.last_seen_at),
                    refused: ever
                        .get(&name)
                        .map_or(0, |activity| activity.refused_total()),
                    name: info.name,
                }),
                ClientStatus::Ignored => {}
            }
        }
        Ok(AiData {
            on: setting::mcp_enabled(&reader)?,
            clients,
            requests,
            calls_week,
            refused_today,
            log_clients: ever.into_keys().collect(),
        })
    }

    /// A page of the access log: the calls `filter` selects before `clock`'s
    /// period starts, older than `after` when given.
    pub fn load_log(
        &self,
        filter: &LogFilter,
        clock: &Clock,
        after: Option<Cursor>,
    ) -> Result<LogPage, StoreError> {
        let db = self.open()?;
        let reader = db.reader()?;
        let since = match filter.period {
            Period::Today => Some(start_of_today(clock)),
            Period::Week => Some(activity::timestamp(clock.now - Duration::days(7))),
            Period::Month => Some(activity::timestamp(clock.now - Duration::days(30))),
            Period::All => None,
        };
        let query = Query {
            client: filter.client.clone(),
            since,
            after,
        };
        let mut calls = activity::page(&reader, &query, LOG_PAGE + 1)?;
        let more = calls.len() > LOG_PAGE as usize;
        calls.truncate(LOG_PAGE as usize);
        let times: Vec<DateTime<Utc>> = calls
            .iter()
            .map(|call| clock::parse_stored(&call.at).unwrap_or(clock.now))
            .collect();
        let locals = clock::local(&times)?;
        let rows = calls
            .into_iter()
            .zip(locals)
            .map(|(call, local)| LogRow {
                writes: writes(&call.tool),
                local,
                call,
            })
            .collect();
        Ok(LogPage { rows, more })
    }

    /// Every backup, newest first, with what each holds, why it was taken
    /// and which group lists it at `clock`'s time (`backup::kept`).
    pub fn load_backups(&self, clock: &Clock) -> Result<BackupsData, StoreError> {
        let db = self.open()?;
        let backups = backup::list(db.path())?;
        let contents: Vec<Option<Contents>> = backups
            .iter()
            .map(|backup| match detail::contents(&backup.path) {
                Ok(contents) => Some(contents),
                Err(error) => {
                    tracing::warn!(%error, "couldn't read a backup");
                    None
                }
            })
            .collect();
        let versions: Vec<_> = contents
            .iter()
            .map(|contents| contents.map(|contents| contents.schema_version))
            .collect();
        let details = detail::details(&db, &backups, &versions)?;
        let kept = backup::kept(&backups, clock.now);
        let locals = clock::local(
            &backups
                .iter()
                .map(|backup| backup.taken_at)
                .collect::<Vec<_>>(),
        )?;
        let rows = backups
            .into_iter()
            .zip(contents)
            .zip(details)
            .zip(kept)
            .zip(locals)
            .map(|((((backup, contents), detail), kept), local)| BackupRow {
                backup,
                local,
                contents,
                detail,
                kept,
            })
            .collect();
        Ok(BackupsData {
            rows,
            supported: Database::supported_schema_version(),
        })
    }

    /// What restoring `backup`, taken at `taken_at`, would undo.
    pub fn since(&self, backup: &Path, taken_at: DateTime<Utc>) -> Result<Since, StoreError> {
        let db = self.open()?;
        Ok(detail::since(&db, backup, taken_at)?)
    }

    /// Switches AI access on or off for every client.
    pub fn set_ai_on(&self, on: bool) -> Result<(), StoreError> {
        Ok(setting::set_mcp_enabled(&mut self.open()?, on)?)
    }

    /// Enables a client at `level`, answering its request or adding it
    /// (`how`; core refuses a name that is already a client).
    pub fn enable(
        &self,
        name: &ClientName,
        level: AccessLevel,
        how: Enabling,
    ) -> Result<(), StoreError> {
        mcp_client::enable_at(&mut self.open()?, name, level, how)?;
        Ok(())
    }

    pub fn set_level(&self, name: &ClientName, level: AccessLevel) -> Result<(), StoreError> {
        Ok(mcp_client::set_level(&mut self.open()?, name, level)?)
    }

    /// Turns a client on (at its kept level) or off.
    pub fn turn(&self, name: &ClientName, on: bool) -> Result<(), StoreError> {
        let mut db = self.open()?;
        if on {
            mcp_client::turn_on(&mut db, name)?;
        } else {
            mcp_client::turn_off(&mut db, name)?;
        }
        Ok(())
    }

    pub fn ignore(&self, name: &ClientName) -> Result<(), StoreError> {
        Ok(mcp_client::ignore(&mut self.open()?, name)?)
    }

    pub fn remove(&self, name: &ClientName) -> Result<(), StoreError> {
        Ok(mcp_client::remove(&mut self.open()?, name)?)
    }

    /// The month start: the rule every report cuts months by (M4.11).
    pub fn load_month_start(&self) -> Result<MonthStart, StoreError> {
        Ok(setting::month_start(&self.open()?.reader()?)?)
    }

    /// Saves the month start. Every report re-cuts its months by it from
    /// the next read on, past months included.
    pub fn set_month_start(&self, start: MonthStart) -> Result<(), StoreError> {
        Ok(setting::set_month_start(&mut self.open()?, start)?)
    }

    /// Takes a manual backup ("Back up now"), and reads what it holds.
    pub fn back_up(&self) -> Result<(Backup, Option<Contents>), StoreError> {
        let db = self.open()?;
        let backup = backup::create(&db, Reason::Manual)?;
        drop(db);
        let contents = detail::contents(&backup.path).ok();
        Ok((backup, contents))
    }

    /// Deletes a backup for good ([`backup::delete`]: only a backup in the
    /// backups directory).
    pub fn delete_backup(&self, file: &Path) -> Result<Backup, StoreError> {
        Ok(backup::delete(&self.database, file)?)
    }

    /// The restore checks on `file`, without restoring it.
    pub fn assess(&self, file: &Path) -> Result<Assessment, StoreError> {
        Ok(detail::assess(&self.database, file)?)
    }

    /// Restores `file` over the database (`backup::restore`: checked again,
    /// the current database backed up first, MCP servers refused meanwhile).
    pub fn restore(&self, file: &Path) -> Result<Restored, StoreError> {
        Ok(backup::restore(&self.database, file)?)
    }

    /// Saves a copy of a backup where the user chose.
    pub fn save_copy(&self, from: &Path, to: &Path) -> Result<(), StoreError> {
        Ok(detail::save_copy(&self.database, from, to)?)
    }

    /// What the export dialog's selects offer.
    pub fn export_choices(&self) -> Result<ExportChoices, StoreError> {
        let db = self.open()?;
        let accounts = account::list(&db)?
            .into_iter()
            .filter(|account| account.closed_on.is_none())
            .map(|account| (account.id, account.name))
            .collect();
        let categories = db
            .categories()?
            .iter()
            .map(|category| {
                (
                    category.key().to_string(),
                    category.label().to_owned(),
                    category.is_group(),
                )
            })
            .collect();
        let tags = tag::list(&db)?
            .into_iter()
            .map(|tag| (tag.name.as_str().to_owned(), tag.private))
            .collect();
        Ok(ExportChoices {
            accounts,
            categories,
            tags,
            span: export::date_span(&db)?,
            today: schedule::local_today().ok(),
        })
    }

    /// How many transactions and rows an export with `options` holds.
    pub fn export_count(&self, options: &Options) -> Result<Counts, StoreError> {
        Ok(export::count(&self.open()?, options)?)
    }

    /// Exports to `path`, which the save dialog chose (so an existing file
    /// is replaced). Returns the rows written.
    pub fn export(
        &self,
        format: Format,
        options: &Options,
        path: &Path,
    ) -> Result<usize, StoreError> {
        Ok(export::to_file(&self.open()?, format, options, path, true)?)
    }
}

/// Whether `outcome` is a refusal.
pub fn refused(outcome: Outcome) -> bool {
    !matches!(outcome, Outcome::Ok | Outcome::Error)
}

#[cfg(test)]
mod tests {
    use orre_core::access_log::NewEntry;
    use tempfile::TempDir;

    use super::*;

    fn store() -> (TempDir, SettingsStore) {
        let dir = TempDir::new().unwrap();
        let store = SettingsStore::new(dir.path().join("orre.db"));
        (dir, store)
    }

    fn name(name: &str) -> ClientName {
        ClientName::new(name).unwrap()
    }

    #[test]
    fn the_registry_says_which_tools_write() {
        assert!(writes("propose_categorizations"));
        assert!(writes("save_report"));
        assert!(!writes("search_transactions"));
        assert!(!writes("not_a_tool"));
    }

    #[test]
    fn clients_and_requests_are_listed_apart() {
        let (_dir, store) = store();
        let clock = now().unwrap();
        {
            let mut db = Database::open(store.database()).unwrap();
            mcp_client::record_requested(&mut db, &name("my-agent")).unwrap();
            access_log::append(
                &mut db,
                &NewEntry {
                    client: name("my-agent"),
                    tool: "list_accounts".into(),
                    access_level: None,
                    outcome: Outcome::RefusedNotEnabled,
                    purpose: None,
                    args_redacted_json: "{}".into(),
                    row_count: 0,
                    result_hash: None,
                    withheld_count: 0,
                },
            )
            .unwrap();
        }
        store
            .enable(&name("claude-code"), AccessLevel::Standard, Enabling::Added)
            .unwrap();
        let ai = store.load_ai(&clock).unwrap();
        assert!(ai.on);
        assert_eq!(ai.clients.len(), 1);
        assert_eq!(ai.clients[0].level, AccessLevel::Standard);
        assert_eq!(ai.requests.len(), 1);
        assert_eq!(ai.requests[0].refused, 1);
        assert_eq!(ai.calls_week, 1);

        store.turn(&name("claude-code"), false).unwrap();
        store.set_ai_on(false).unwrap();
        let ai = store.load_ai(&clock).unwrap();
        assert!(!ai.on);
        assert!(!ai.clients[0].enabled);
        // Turned off, it keeps its level.
        assert_eq!(ai.clients[0].level, AccessLevel::Standard);

        store.ignore(&name("my-agent")).unwrap();
        store.remove(&name("claude-code")).unwrap();
        let ai = store.load_ai(&clock).unwrap();
        assert!(ai.clients.is_empty() && ai.requests.is_empty());

        let log = store.load_log(&LogFilter::default(), &clock, None).unwrap();
        assert_eq!(log.rows.len(), 1);
        assert!(!log.more);
    }

    /// Logs a call by `client` at `at`; a row that sums up `summarised`
    /// calls the server couldn't log at once comes from the pending file.
    fn log_at(
        conn: &rusqlite::Connection,
        at: DateTime<Utc>,
        client: &str,
        outcome: &str,
        summarised: Option<i64>,
    ) {
        let pending = summarised.map(|_| "pending-1");
        conn.execute(
            "INSERT INTO mcp_access_log \
             (at, client, tool, outcome, pending_id, summarised_calls) \
             VALUES (?1, ?2, 'list_accounts', ?3, ?4, ?5)",
            rusqlite::params![
                activity::timestamp(at),
                client,
                outcome,
                pending,
                summarised
            ],
        )
        .unwrap();
    }

    /// The off banner's count: every kind of refusal since local midnight,
    /// by every client, a summary row as the calls it stands for; not
    /// yesterday's, and not calls that ran or failed.
    #[test]
    fn refused_today_counts_refusals_since_local_midnight() {
        use chrono::TimeZone as _;
        let (_dir, store) = store();
        let now = Utc.with_ymd_and_hms(2026, 11, 10, 12, 0, 0).unwrap();
        let clock = Clock {
            now,
            today: local(now).date(),
        };
        let midnight = clock::parse_stored(&start_of_today(&clock)).unwrap();
        drop(Database::open(store.database()).unwrap());
        {
            let conn = rusqlite::Connection::open(store.database()).unwrap();
            log_at(&conn, midnight, "claude-code", "refused_off", None);
            log_at(&conn, now, "codex", "refused_not_enabled", None);
            log_at(&conn, now, "codex", "refused_level", None);
            log_at(&conn, now, "pi", "refused_unavailable", Some(3));
            log_at(&conn, now, "claude-code", "ok", None);
            log_at(&conn, now, "claude-code", "error", None);
            let yesterday = midnight - Duration::milliseconds(1);
            log_at(&conn, yesterday, "claude-code", "refused_off", None);
        }
        let ai = store.load_ai(&clock).unwrap();
        assert_eq!(ai.refused_today, 6, "1 + 1 + 1 + 3, none from yesterday");

        // The log's Today starts at the same instant.
        let today = LogFilter {
            period: Period::Today,
            ..LogFilter::default()
        };
        let log = store.load_log(&today, &clock, None).unwrap();
        assert_eq!(log.rows.len(), 6, "today's six rows, not yesterday's");
    }

    /// Set in the child process that re-runs a test under Europe/London, so
    /// the child runs the checks instead of starting a child of its own.
    #[cfg(unix)]
    const LONDON_CHILD: &str = "ORRE_START_OF_TODAY_LONDON_CHILD";

    /// In the parent, re-runs the test `test` (a test in this module) in a
    /// child process, this same test binary, with `TZ=Europe/London`, and
    /// checks the child passed; returns `true`, so the parent stops there.
    /// In the child, returns `false`, so it runs the checks.
    #[cfg(unix)]
    fn rerun_in_london(test: &str) -> bool {
        if std::env::var_os(LONDON_CHILD).is_some() {
            return false;
        }
        let name = test_path(test);
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", &name])
            .env("TZ", "Europe/London")
            .env(LONDON_CHILD, "1")
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        // A name that matches nothing runs 0 tests and exits 0.
        assert!(
            output.status.success() && stdout.contains("running 1 test"),
            "{name} under Europe/London: {}\n{stdout}\n{stderr}",
            output.status
        );
        true
    }

    /// The name libtest knows a unit test in this module by: the module
    /// path without the crate name, then the test.
    #[cfg(unix)]
    fn test_path(test: &str) -> String {
        let module = module_path!()
            .split_once("::")
            .map_or(module_path!(), |(_, rest)| rest);
        format!("{module}::{test}")
    }

    /// A clock at 12:00 UTC on `day`, with that instant's local date.
    fn noon_utc(day: (i32, u32, u32)) -> Clock {
        use chrono::TimeZone as _;
        let now = Utc.with_ymd_and_hms(day.0, day.1, day.2, 12, 0, 0).unwrap();
        Clock {
            now,
            today: local(now).date(),
        }
    }

    /// `day` at 00:00 in the computer's time zone, as UTC, read straight
    /// from SQLite's `utc` modifier rather than through the code under test.
    fn local_midnight_utc(day: chrono::NaiveDate) -> DateTime<Utc> {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        let utc: String = conn
            .query_row(
                "SELECT strftime('%Y-%m-%dT%H:%M:%fZ', ?1, 'utc')",
                [format!("{day} 00:00:00")],
                |row| row.get(0),
            )
            .unwrap();
        clock::parse_stored(&utc).unwrap()
    }

    /// Checks where Today starts at `clock`: it is local midnight, in UTC;
    /// the refused-today count and the log's Today filter hold the refusals
    /// at local midnight and at noon, not the one 1 ms before local midnight
    /// and not a call that ran; and, when `london` is given, it is that
    /// stored timestamp.
    fn assert_today_starts_at_local_midnight(clock: &Clock, london: Option<&str>) {
        let (_dir, store) = store();
        let midnight = local_midnight_utc(clock.today);
        assert_eq!(start_of_today(clock), activity::timestamp(midnight));
        if let Some(london) = london {
            assert_eq!(start_of_today(clock), london);
        }
        drop(Database::open(store.database()).unwrap());
        {
            let conn = rusqlite::Connection::open(store.database()).unwrap();
            log_at(&conn, midnight, "claude-code", "refused_off", None);
            log_at(&conn, clock.now, "codex", "refused_not_enabled", None);
            log_at(&conn, clock.now, "claude-code", "ok", None);
            let yesterday = midnight - Duration::milliseconds(1);
            log_at(&conn, yesterday, "claude-code", "refused_off", None);
        }
        let ai = store.load_ai(clock).unwrap();
        assert_eq!(ai.refused_today, 2, "midnight and noon, not 1 ms before");

        let today = LogFilter {
            period: Period::Today,
            ..LogFilter::default()
        };
        let log = store.load_log(&today, clock, None).unwrap();
        assert_eq!(log.rows.len(), 3, "today's three rows, not 1 ms before");
    }

    /// The UK clocks go forward at 01:00 UTC: local midnight is GMT, noon
    /// BST. The offset at noon would put the start at 23:00 UTC the day
    /// before.
    #[cfg(unix)]
    #[test]
    fn start_of_today_is_local_midnight_on_the_spring_forward_day() {
        if rerun_in_london("start_of_today_is_local_midnight_on_the_spring_forward_day") {
            return;
        }
        assert_today_starts_at_local_midnight(
            &noon_utc((2026, 3, 29)),
            Some("2026-03-29T00:00:00.000Z"),
        );
    }

    /// The UK clocks go back at 01:00 UTC: local midnight is BST, noon GMT.
    /// The offset at noon would put the start at 00:00 UTC.
    #[cfg(unix)]
    #[test]
    fn start_of_today_is_local_midnight_on_the_fall_back_day() {
        if rerun_in_london("start_of_today_is_local_midnight_on_the_fall_back_day") {
            return;
        }
        assert_today_starts_at_local_midnight(
            &noon_utc((2026, 10, 25)),
            Some("2026-10-24T23:00:00.000Z"),
        );
    }

    /// A day with no clock change, in the computer's own time zone.
    #[test]
    fn start_of_today_is_local_midnight_on_a_normal_day() {
        assert_today_starts_at_local_midnight(&noon_utc((2026, 11, 10)), None);
    }

    #[test]
    fn backs_up_and_lists_backups() {
        let (_dir, store) = store();
        drop(Database::open(store.database()).unwrap());
        let (backup, contents) = store.back_up().unwrap();
        assert_eq!(contents.unwrap().transactions, 0);
        let data = store.load_backups(&now().unwrap()).unwrap();
        assert_eq!(data.rows.len(), 1);
        assert_eq!(data.rows[0].backup, backup);
        assert_eq!(data.rows[0].kept, backup::Kept::Recent);
        assert!(store.assess(&backup.path).unwrap().is_ready());
        assert!(
            store
                .since(&backup.path, backup.taken_at)
                .unwrap()
                .is_empty()
        );
    }

    /// SLI-41: a transaction added by hand since the backup is listed
    /// beside the edits, since restoring deletes it.
    #[test]
    fn since_lists_transactions_added_by_hand() {
        use orre_core::account::{AccountKind, NewAccount};
        use orre_core::category::CategoryKey;
        use orre_core::inbox::own;
        use orre_core::manual::{self, ManualTransaction};
        use orre_core::money::{Currency, Money};

        use crate::settings::backups::since_lines;
        use crate::settings::table::Run;

        let (_dir, store) = store();
        let mut db = Database::open(store.database()).unwrap();
        let account = account::create(
            &mut db,
            &NewAccount::new("Current", AccountKind::Current, Currency::GBP),
        )
        .unwrap();
        let entry = |description: &str| {
            ManualTransaction::new(
                account,
                chrono::NaiveDate::from_ymd_opt(2026, 11, 3).unwrap(),
                Money::new(-1250, Currency::GBP),
                description,
            )
        };
        let before = manual::create(&mut db, &entry("Corner shop")).unwrap();
        drop(db);
        let (backup, _) = store.back_up().unwrap();

        let mut db = Database::open(store.database()).unwrap();
        let groceries = CategoryKey::new("food.groceries").unwrap();
        own::recategorize(&mut db, &[(before, groceries)])
            .unwrap()
            .expect("a change batch");
        manual::create(&mut db, &entry("Market stall")).unwrap();
        drop(db);

        let since = store.since(&backup.path, backup.taken_at).unwrap();
        let lines: Vec<(String, String)> = since_lines(&since)
            .into_iter()
            .map(|(label, value)| (Run::joined(&label), value))
            .collect();
        assert_eq!(
            lines,
            [
                ("Your edits".to_owned(), "1".to_owned()),
                ("Added".to_owned(), "1 transaction".to_owned()),
            ]
        );
    }

    /// SLI-57: a transaction added by hand before the backup and deleted
    /// since is listed, since restoring brings it back.
    #[test]
    fn since_lists_transactions_deleted_by_hand() {
        use orre_core::account::{AccountKind, NewAccount};
        use orre_core::manual::{self, ManualTransaction};
        use orre_core::money::{Currency, Money};

        use crate::settings::backups::since_lines;
        use crate::settings::table::Run;

        let (_dir, store) = store();
        let mut db = Database::open(store.database()).unwrap();
        let account = account::create(
            &mut db,
            &NewAccount::new("Current", AccountKind::Current, Currency::GBP),
        )
        .unwrap();
        let entry = ManualTransaction::new(
            account,
            chrono::NaiveDate::from_ymd_opt(2026, 11, 3).unwrap(),
            Money::new(-1250, Currency::GBP),
            "QA Pre Backup",
        );
        let gone = manual::create(&mut db, &entry).unwrap();
        drop(db);
        let (backup, _) = store.back_up().unwrap();
        assert!(
            store
                .since(&backup.path, backup.taken_at)
                .unwrap()
                .is_empty()
        );

        let mut db = Database::open(store.database()).unwrap();
        manual::delete(&mut db, gone).unwrap();
        drop(db);

        let since = store.since(&backup.path, backup.taken_at).unwrap();
        let lines: Vec<(String, String)> = since_lines(&since)
            .into_iter()
            .map(|(label, value)| (Run::joined(&label), value))
            .collect();
        assert_eq!(lines, [("Deleted".to_owned(), "1 transaction".to_owned())]);
    }

    #[test]
    fn exports_where_asked() {
        let (dir, store) = store();
        drop(Database::open(store.database()).unwrap());
        let choices = store.export_choices().unwrap();
        assert!(choices.span.is_none());
        assert!(!choices.categories.is_empty());
        let options = Options::default();
        assert_eq!(store.export_count(&options).unwrap(), Counts::default());
        let path = dir.path().join("out.csv");
        assert_eq!(store.export(Format::Csv, &options, &path).unwrap(), 0);
        assert!(path.exists());
        assert!(
            store
                .export(Format::Csv, &options, store.database())
                .is_err()
        );
    }
}
