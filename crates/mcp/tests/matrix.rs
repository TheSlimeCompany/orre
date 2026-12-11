//! The tool × level matrix (ROADMAP M2.9): every registered tool at every
//! access level, on the fixture database.
//!
//! For each tool and level:
//!
//! - it is registered (and listed over the wire) at its level and above,
//!   and absent below;
//! - called below its level, it is refused with `refused_level`;
//! - called at or above it, its whole response passes [`assert_no_pii`]
//!   (the fixture includes recurring payments, one a standing order whose
//!   merchant holds account details),
//!   and at `pseudonymous` [`assert_no_display_merchants`]; below
//!   `standard` no account name or person's name in bank text appears;
//! - each call writes exactly one access-log row, for that tool, level and
//!   outcome;
//! - no tool writes outside `suggestion` and `report`, and only the tools
//!   registered as writing add to them, filed as the calling client;
//! - no tool changes or deletes a suggestion or report that was already
//!   there (reports from the calling client and another one are seeded):
//!   deleting a report is the user's, in `orre inbox delete-report`, and
//!   [`no_server_code_deletes_reports`] checks the server never calls it.
//!
//! [`MATRIX`] must list exactly the registered tools: a new tool fails
//! [`the_matrix_lists_every_registered_tool`] until it is added here with
//! its level and valid arguments.

use crate::support;

use std::collections::BTreeSet;
use std::hash::{DefaultHasher, Hash, Hasher};

use orre_core::access_log::Outcome;
use orre_mcp::registry::Writes;
use serde_json::{Value, json};
use support::inbox::{InboxIds, inbox_counts, inbox_rows, outside_inbox, seed, suggestions};
use support::reports::{add_report, add_report_at};
use support::*;

const CLIENT: &str = "matrix-client";

/// One registered tool: its level, whether it writes, and valid arguments.
struct Entry {
    tool: &'static str,
    level: AccessLevel,
    writes: Writes,
    args: fn(&InboxIds) -> Value,
}

const fn entry(
    tool: &'static str,
    level: AccessLevel,
    writes: Writes,
    args: fn(&InboxIds) -> Value,
) -> Entry {
    Entry {
        tool,
        level,
        writes,
        args,
    }
}

use AccessLevel::{Aggregate, Pseudonymous, Standard};
use Writes::{Inbox, Nothing};

/// Every tool Orre registers.
const MATRIX: &[Entry] = &[
    // Reference data.
    entry("list_categories", Aggregate, Nothing, |_| json!({})),
    entry("list_reports", Aggregate, Nothing, |_| json!({})),
    entry("list_accounts", Pseudonymous, Nothing, |_| json!({})),
    entry("list_rules", Standard, Nothing, |_| json!({})),
    // Totals.
    entry(
        "monthly_summary",
        Aggregate,
        Nothing,
        |_| json!({ "from": "2026-09", "to": "2026-11" }),
    ),
    entry(
        "spending_by_category",
        Aggregate,
        Nothing,
        |_| json!({ "period": "2026-10" }),
    ),
    entry(
        "budget_status",
        Aggregate,
        Nothing,
        |_| json!({ "month": "2026-10" }),
    ),
    entry(
        "net_worth_history",
        Aggregate,
        Nothing,
        |_| json!({ "from": "2026-09", "to": "2026-11" }),
    ),
    // Rows.
    entry(
        "search_transactions",
        Pseudonymous,
        Nothing,
        |_| json!({ "limit": 200 }),
    ),
    entry(
        "uncategorized_transactions",
        Pseudonymous,
        Nothing,
        |_| json!({ "limit": 200 }),
    ),
    entry(
        "merchant_history",
        Standard,
        Nothing,
        |_| json!({ "merchant": "Bean There" }),
    ),
    entry("recurring_payments", Pseudonymous, Nothing, |_| json!({})),
    // The inbox.
    entry(
        "save_report",
        Aggregate,
        Inbox,
        |_| json!({ "period": "2026-10", "title": "Matrix", "body_markdown": "A review." }),
    ),
    entry("propose_categorizations", Standard, Inbox, |ids| {
        json!({ "items": [
            { "transaction_id": ids.money_out.get(), "category": "food.groceries" }
        ] })
    }),
    entry("propose_rule", Standard, Inbox, |_| {
        json!({
            "match_field": "merchant",
            "match_kind": "is",
            "pattern": "Bean There",
            "actions": [{ "kind": "set_category", "value": "food.eating_out" }],
        })
    }),
    entry(
        "propose_transfer_pair",
        Standard,
        Inbox,
        |ids| json!({ "outflow_id": ids.transfer_out.get(), "inflow_id": ids.transfer_in.get() }),
    ),
    entry(
        "propose_merchant_alias",
        Standard,
        Inbox,
        |_| json!({ "pattern": "BEAN THERE", "display_name": "Bean There", "match_kind": "prefix" }),
    ),
    entry("propose_refund_link", Standard, Inbox, |ids| {
        json!({
            "refund_id": ids.money_in.get(),
            "purchase_id": ids.money_out.get(),
            "link_kind": "refund",
        })
    }),
];

/// Account names in the fixture database that no other output contains,
/// which no tool shows below `standard`
/// (`Bills` is also a category label).
const ACCOUNT_NAMES: &[&str] = &["Everyday", "Rainy Day", "Holiday Fund"];

fn contains_ignoring_case(value: &Value, needle: &str) -> bool {
    value
        .to_string()
        .to_lowercase()
        .contains(&needle.to_lowercase())
}

#[test]
fn the_matrix_lists_every_registered_tool() {
    let registry = orre_mcp::tools::registry();
    let registered: BTreeSet<&str> = registry.all().map(|tool| tool.spec().name).collect();
    let listed: BTreeSet<&str> = MATRIX.iter().map(|entry| entry.tool).collect();
    assert_eq!(
        registered, listed,
        "every registered tool needs a MATRIX entry, and every entry a tool"
    );
    assert_eq!(listed.len(), MATRIX.len(), "a tool is listed twice");
    for entry in MATRIX {
        let spec = registry.get(entry.tool).unwrap().spec();
        assert_eq!(spec.level, entry.level, "{}'s level", entry.tool);
        assert_eq!(spec.writes, entry.writes, "{}'s writes", entry.tool);
    }
}

/// The server's code never reaches core's report deletion, nor deletes
/// from `report` itself. A source check, beside the matrix's check of
/// every tool's effect, so a deletion path added for some other reason
/// (a cleanup, a new store method) fails here too.
#[test]
fn no_server_code_deletes_reports() {
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = vec![src];
    let mut checked = 0;
    while let Some(path) = files.pop() {
        if path.is_dir() {
            files.extend(
                std::fs::read_dir(&path)
                    .unwrap()
                    .map(|entry| entry.unwrap().path()),
            );
            continue;
        }
        if path.extension().is_none_or(|ext| ext != "rs") {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        let folded = text.to_ascii_lowercase();
        for needle in [
            "delete_reports",
            "reports_to_delete",
            "reportselection",
            "delete from report",
        ] {
            assert!(
                !folded.contains(needle),
                "{} mentions {needle}",
                path.display()
            );
        }
        checked += 1;
    }
    assert!(checked > 5, "only {checked} source files found");
}

#[tokio::test]
async fn every_tool_at_every_level() {
    let fixture = Fixture::new();
    let ids = seed(&fixture);
    fixture.add_name_only_row();
    // Recurring payments, one of them a standing order whose merchant holds
    // a sort code and an account number, also confirmed as a schedule.
    let recurring = support::recurring::seed(&fixture);
    support::recurring::seed_rent_schedule(&mut fixture.open(), recurring.account);
    // Enabling is the user's step, and creates the pseudonym key: compare
    // the database after it.
    fixture.set_client(CLIENT, Aggregate);
    add_report(&fixture, CLIENT, "Seeded mine", "", None);
    add_report(&fixture, "other-client", "Seeded theirs", "", None);
    add_report_at(
        &fixture,
        CLIENT,
        Some(Standard),
        "Seeded standard",
        "",
        None,
    );
    let untouched = outside_inbox(&fixture);

    for &level in LEVELS {
        let client = fixture.connect(CLIENT, level).await;
        let listed = client.tool_names().await;
        let registered = registered_tools(level);
        for entry in MATRIX {
            let expected = entry.level <= level;
            let at = format!("{} at {level}", entry.tool);
            assert_eq!(registered.iter().any(|t| t == entry.tool), expected, "{at}");
            assert_eq!(listed.iter().any(|t| t == entry.tool), expected, "{at}");

            let logged = fixture.access_log().len();
            let (suggestions_before, reports_before) = inbox_counts(&fixture);
            let inbox_before = inbox_rows(&fixture);
            let args = (entry.args)(&ids);

            if expected {
                let result = client.call_ok(entry.tool, args).await;
                if level == Pseudonymous {
                    assert_no_display_merchants(&fixture, &result);
                }
                if entry.tool == "list_reports" {
                    // Only the caller's own reports, saved at its level or
                    // below.
                    let text = result.to_string();
                    assert!(text.contains("Seeded mine"), "{at}");
                    assert!(!text.contains("Seeded theirs"), "{at}");
                    assert_eq!(text.contains("Seeded standard"), level == Standard, "{at}");
                }
                if level < Standard {
                    assert!(!contains_ignoring_case(&result, PAYEE_NAME), "{at}");
                }
                if level < Standard {
                    for name in ACCOUNT_NAMES {
                        assert!(!contains_ignoring_case(&result, name), "{name} in {at}");
                    }
                }
            } else {
                let result = client.call(entry.tool, args).await;
                assert_eq!(result.is_error, Some(true), "{at} ran");
                assert_no_pii(&serde_json::to_value(&result).unwrap());
            }

            // Exactly one access-log row, for this call.
            let log = fixture.access_log();
            assert_eq!(log.len(), logged + 1, "{at}: {log:#?}");
            let row = log.last().unwrap();
            assert_eq!(row.tool, entry.tool, "{at}");
            assert_eq!(row.client, CLIENT, "{at}");
            assert_eq!(row.access_level, Some(level), "{at}");
            let outcome = if expected {
                Outcome::Ok
            } else {
                Outcome::RefusedLevel
            };
            assert_eq!(row.outcome, outcome, "{at}");
            if !expected {
                assert_eq!(row.row_count, 0, "{at}");
            }

            // Writes: only the inbox, only by writing tools that ran.
            assert_eq!(
                outside_inbox(&fixture),
                untouched,
                "{at} wrote outside the inbox"
            );
            let inbox_after = inbox_rows(&fixture);
            for (key, row) in &inbox_before {
                assert_eq!(
                    inbox_after.get(key),
                    Some(row),
                    "{at} changed or deleted {key:?}"
                );
            }
            let (suggestions_after, reports_after) = inbox_counts(&fixture);
            let wrote = (suggestions_after - suggestions_before) + (reports_after - reports_before);
            match (entry.writes, expected) {
                (Inbox, true) => assert_eq!(wrote, 1, "{at} filed nothing"),
                _ => assert_eq!(wrote, 0, "{at} wrote to the inbox"),
            }
        }
        client.close().await;
    }

    // Every suggestion was filed as the calling client.
    let filed = suggestions(&fixture);
    assert_eq!(filed.len(), 5);
    assert!(
        filed.iter().all(|s| s.source_client == CLIENT),
        "{filed:#?}"
    );
}

/// The tables an edit writes: a transaction, its split, tags and links,
/// the change batches and the change log (SLI-174 F3).
const EDIT_TABLES: [&str; 6] = [
    "transaction",
    "transaction_split",
    "transaction_tag",
    "transaction_link",
    "change_item",
    "transaction_log",
];

/// Each of [`EDIT_TABLES`]: its row count and a hash of its rows.
fn edit_table_hashes(fixture: &Fixture) -> Vec<(&'static str, usize, u64)> {
    let all = outside_inbox(fixture);
    EDIT_TABLES
        .iter()
        .map(|table| {
            let rows = &all[*table];
            let mut hasher = DefaultHasher::new();
            rows.hash(&mut hasher);
            (*table, rows.len(), hasher.finish())
        })
        .collect()
}

/// SLI-174 F3: no tool, at the highest level, changes a transaction, its
/// split, tags or links, a change batch or the change log. The fixture's
/// own edits are logged, so a tool that touched the log would show.
#[tokio::test]
async fn no_tool_changes_a_transaction_or_its_log() {
    let fixture = Fixture::new();
    let ids = seed(&fixture);
    fixture.set_client(CLIENT, Standard);
    let before = edit_table_hashes(&fixture);
    for (table, rows, _) in &before {
        assert!(*rows > 0, "the fixture has no {table} row to protect");
    }

    let client = fixture.connect(CLIENT, Standard).await;
    for entry in MATRIX {
        client.call_ok(entry.tool, (entry.args)(&ids)).await;
        assert_eq!(edit_table_hashes(&fixture), before, "{} wrote", entry.tool);
    }
    client.close().await;
}

/// The core modules the server names today. A new one fails
/// [`the_server_names_no_edit_path_or_the_change_log`] until it is checked
/// for writes and added here.
const CORE_MODULES: &[&str] = &[
    "access_log",
    "account",
    "backup",
    "budget",
    "category",
    "db",
    "envelope",
    "id",
    "inbox",
    "link",
    "mcp_client",
    "merchant",
    "money",
    "recurring",
    "reporting",
    "rule",
    "schedule",
    "setting",
    "tag",
];

/// What the server must never name: the change log, and every path that
/// edits a transaction.
const NEVER_NAMED: &[&str] = &[
    "change_log",
    "transaction_log",
    "edit::",
    "change::",
    "manual::",
    "exclusion::",
    "removal::",
    "import::",
    "duplicate::",
    "split::",
    "note::",
    "rule::apply",
    "commit_apply",
    "inbox::approve",
    "inbox::own",
    "approve(",
    "approve_all",
    "recategorize",
    "link_as_refund",
    "undo_refund_linked",
    "undo_approval",
    "unlink_and_restore",
    "link::create",
    "link::confirm",
    "link::reject",
    "link::set_sharing",
    "link::rename_label",
    "link::delete",
];

/// The server's `.rs` files with their comments taken out.
fn server_code() -> Vec<(std::path::PathBuf, String)> {
    let mut files = vec![std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src")];
    let mut code = Vec::new();
    while let Some(path) = files.pop() {
        if path.is_dir() {
            files.extend(
                std::fs::read_dir(&path)
                    .unwrap()
                    .map(|entry| entry.unwrap().path()),
            );
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            let text = std::fs::read_to_string(&path).unwrap();
            let lines: Vec<&str> = text
                .lines()
                .map(|line| line.find("//").map_or(line, |at| &line[..at]))
                .collect();
            code.push((path, lines.join("\n")));
        }
    }
    code
}

/// SLI-174 F3: the server reaches core only through the modules it reads
/// and files suggestions with, and never names the change log or an edit.
#[test]
fn the_server_names_no_edit_path_or_the_change_log() {
    let ident = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let code = server_code();
    assert!(code.len() > 5, "only {} source files found", code.len());
    let mut found = Vec::new();
    for (path, text) in &code {
        for (at, _) in text.match_indices("orre_core::") {
            let module: String = text[at + "orre_core::".len()..]
                .chars()
                .take_while(|c| ident(*c))
                .collect();
            if !CORE_MODULES.contains(&module.as_str()) {
                found.push(format!("{}: orre_core::{module}", path.display()));
            }
        }
        for never in NEVER_NAMED {
            for (at, _) in text.match_indices(never) {
                if !text[..at].chars().next_back().is_some_and(ident) {
                    found.push(format!("{}: {never}", path.display()));
                }
            }
        }
    }
    assert!(found.is_empty(), "{found:#?}");
}
