//! Undoing approvals (SLI-224): each kind put back, parts changed since
//! kept, a second undo refused, old approval records, and failures that
//! leave everything as it was.

use rusqlite::params;
use rusqlite::types::Value as SqlValue;
use serde_json::json;

use super::super::testing::{Fixture, day};
use super::super::{
    Applied, ApproveError, ApproveOptions, Error, Payload, SuggestionId, SuggestionKind,
    SuggestionStatus, approve, counts, get, reject,
};
use super::*;
use crate::change::BatchStatus;
use crate::id::{LinkId, MerchantAliasId, RuleId, TransactionId, TransferGroupId};
use crate::link::{self, LinkKind, LinkTarget, NewLink};
use crate::merchant::{AliasDefinition, AliasKind, DisplayName};
use crate::money::{Currency, Money};

const HISTORY: ApproveOptions = ApproveOptions {
    apply_to_history: true,
};

/// Every row of every table, as text, sorted: equal means nothing changed.
fn dump(f: &Fixture) -> Vec<String> {
    let tables: Vec<String> = f
        .conn()
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    let mut rows = Vec::new();
    for table in tables {
        let mut statement = f
            .conn()
            .prepare(&format!("SELECT * FROM \"{table}\""))
            .unwrap();
        let columns = statement.column_count();
        let mut table_rows: Vec<String> = statement
            .query_map([], |row| {
                let values = (0..columns)
                    .map(|i| row.get::<_, SqlValue>(i).map(|value| format!("{value:?}")))
                    .collect::<Result<Vec<_>, _>>()?;
                Ok(format!("{table}: {}", values.join(" | ")))
            })
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        table_rows.sort();
        rows.extend(table_rows);
    }
    rows
}

fn approve_it(f: &mut Fixture, id: SuggestionId, options: ApproveOptions) -> Applied {
    approve(&mut f.db, id, options).unwrap().applied
}

/// The suggestion is still approved, and the Inbox's counts are as given.
fn assert_still_approved(f: &Fixture, id: SuggestionId, pending: usize) {
    assert_eq!(get(&f.db, id).unwrap().status, SuggestionStatus::Approved);
    let counts = counts(&f.db).unwrap();
    assert_eq!(counts.pending, pending, "not back in to review");
}

/// A second undo is refused and changes nothing.
fn assert_second_undo_refused(f: &mut Fixture, id: SuggestionId) {
    let before = dump(f);
    let error = undo_approval(&mut f.db, id).unwrap_err();
    assert!(
        matches!(error, ApproveError::AlreadyUndone(undone) if undone == id),
        "{error:?}"
    );
    assert_eq!(dump(f), before);
}

fn reversed(what: Part, count: usize) -> UndonePart {
    UndonePart {
        what,
        outcome: Outcome::Reversed { count },
    }
}

fn kept(what: Part, count: usize, why: Kept) -> UndonePart {
    UndonePart {
        what,
        outcome: Outcome::Kept { count, why },
    }
}

fn source_of(f: &Fixture, transaction: TransactionId) -> Option<String> {
    f.conn()
        .query_row(
            "SELECT category_source FROM \"transaction\" WHERE id = ?1",
            [transaction],
            |row| row.get(0),
        )
        .unwrap()
}

/// The change log entries for `field` with no batch: `(transaction,
/// source)`, oldest first.
fn unbatched_log(f: &Fixture, field: &str) -> Vec<(TransactionId, String)> {
    f.conn()
        .prepare(
            "SELECT transaction_id, source FROM transaction_log \
             WHERE field = ?1 AND batch_id IS NULL ORDER BY id",
        )
        .unwrap()
        .query_map([field], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

/// Marks pending suggestion `id` approved with `applied` as written before
/// SLI-224 (the trigger allows deciding a pending suggestion).
fn approve_as_before(f: &Fixture, id: SuggestionId, applied: serde_json::Value) {
    f.conn()
        .execute(
            "UPDATE suggestion SET status = 'approved', \
             decided_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now'), applied_json = ?1 \
             WHERE id = ?2 AND status = 'pending'",
            params![applied.to_string(), id],
        )
        .unwrap();
}

fn grocery_rule(pattern: &str) -> serde_json::Value {
    json!({"match_field": "merchant", "match_kind": "is", "pattern": pattern,
           "actions": [{"kind": "set_category", "value": "food.groceries"}]})
}

fn rule_id(applied: &Applied) -> RuleId {
    match applied {
        Applied::Rule { rule, .. } => *rule,
        other => panic!("expected a rule, got {other:?}"),
    }
}

fn rule_count(f: &Fixture) -> i64 {
    f.count("rule")
}

// Categorisations -----------------------------------------------------------------

#[test]
fn undoing_a_categorization_restores_the_categories_and_logs_it() {
    let mut f = Fixture::new();
    let coffee = f.row(day(1), -350, "Coffee", None);
    let lunch = f.row(day(2), -900, "Lunch", Some("food.groceries"));
    let id = f.file(
        SuggestionKind::Categorization,
        json!({"items": [
            {"transaction_id": coffee.get(), "category": "food.eating_out"},
            {"transaction_id": lunch.get(), "category": "food.eating_out"},
        ]}),
    );
    let Applied::Categorized {
        batch: Some(batch), ..
    } = approve_it(&mut f, id, ApproveOptions::default())
    else {
        panic!("expected a batch");
    };
    assert!(unbatched_log(&f, "category").is_empty());

    let undone = undo_approval(&mut f.db, id).unwrap();

    assert_eq!(
        undone,
        UndoneApproval {
            id,
            kind: SuggestionKind::Categorization,
            parts: vec![reversed(Part::Categories, 2)],
        }
    );
    assert_eq!(f.category_of(coffee), None);
    assert_eq!(f.category_of(lunch).as_deref(), Some("food.groceries"));
    assert_eq!(source_of(&f, lunch).as_deref(), Some("user"));
    assert_eq!(
        crate::change::get(&f.db, batch).unwrap().status,
        BatchStatus::Undone
    );
    // `change::undo_in` logged each restore, with no batch.
    assert_eq!(
        unbatched_log(&f, "category"),
        [(lunch, "app".to_owned()), (coffee, "app".to_owned())]
    );
    assert_still_approved(&f, id, 0);
    assert_second_undo_refused(&mut f, id);
}

#[test]
fn a_category_changed_since_the_approval_is_kept() {
    let mut f = Fixture::new();
    let coffee = f.row(day(1), -350, "Coffee", None);
    let tea = f.row(day(2), -250, "Tea", None);
    let id = f.file(
        SuggestionKind::Categorization,
        json!({"items": [
            {"transaction_id": coffee.get(), "category": "food.eating_out"},
            {"transaction_id": tea.get(), "category": "food.eating_out"},
        ]}),
    );
    approve_it(&mut f, id, ApproveOptions::default());
    f.conn()
        .execute(
            "UPDATE \"transaction\" SET category_id = (SELECT id FROM category WHERE key = \
             'shopping'), category_source = 'user' WHERE id = ?1",
            [tea],
        )
        .unwrap();

    let undone = undo_approval(&mut f.db, id).unwrap();

    assert_eq!(
        undone.parts,
        [
            reversed(Part::Categories, 1),
            kept(Part::Categories, 1, Kept::ChangedSince)
        ]
    );
    assert_eq!(f.category_of(coffee), None);
    assert_eq!(f.category_of(tea).as_deref(), Some("shopping"));
}

#[test]
fn a_part_of_no_rows_is_left_out() {
    let mut f = Fixture::new();
    let coffee = f.row(day(1), -350, "Coffee", None);
    let id = f.file(
        SuggestionKind::Categorization,
        json!({"items": [{"transaction_id": coffee.get(), "category": "food.eating_out"}]}),
    );
    approve_it(&mut f, id, ApproveOptions::default());
    f.conn()
        .execute(
            "UPDATE \"transaction\" SET category_id = (SELECT id FROM category WHERE key = \
             'shopping'), category_source = 'user' WHERE id = ?1",
            [coffee],
        )
        .unwrap();

    let undone = undo_approval(&mut f.db, id).unwrap();

    // No `Reversed { count: 0 }`: the only row changed since.
    assert_eq!(
        undone.parts,
        [kept(Part::Categories, 1, Kept::ChangedSince)]
    );
    assert_second_undo_refused(&mut f, id);
}

#[test]
fn a_categorization_that_changed_nothing_undoes_as_nothing() {
    let mut f = Fixture::new();
    let coffee = f.row(day(1), -350, "Coffee", Some("food.eating_out"));
    let id = f.file(
        SuggestionKind::Categorization,
        json!({"items": [{"transaction_id": coffee.get(), "category": "food.eating_out"}]}),
    );
    approve_it(&mut f, id, ApproveOptions::default());
    let before = dump(&f);

    // No batch, so nothing tells a second undo apart: both succeed.
    for _ in 0..2 {
        assert!(undo_approval(&mut f.db, id).unwrap().parts.is_empty());
    }
    assert_eq!(dump(&f), before);
}

// Rules ---------------------------------------------------------------------------

#[test]
fn undoing_a_rule_reverses_its_history_and_deletes_it() {
    let mut f = Fixture::new();
    let a = f.row(day(1), -1200, "Tesco", None);
    let b = f.row(day(2), -800, "Tesco", None);
    let id = f.file(SuggestionKind::Rule, grocery_rule("Tesco"));
    let applied = approve_it(&mut f, id, HISTORY);
    let Applied::Rule {
        history: Some(batch),
        ..
    } = applied
    else {
        panic!("expected a history batch, got {applied:?}");
    };
    assert_eq!(f.category_of(a).as_deref(), Some("food.groceries"));

    let undone = undo_approval(&mut f.db, id).unwrap();

    assert_eq!(
        undone.parts,
        [reversed(Part::HistoryBatch, 2), reversed(Part::Rule, 1)]
    );
    for row in [a, b] {
        assert_eq!(f.category_of(row), None);
        assert_eq!(source_of(&f, row), None);
    }
    assert_eq!(rule_count(&f), 0);
    assert_eq!(f.count("rule_action"), 0);
    assert_eq!(
        crate::change::get(&f.db, batch).unwrap().status,
        BatchStatus::Undone
    );
    // New rows are no longer categorised by it.
    assert!(crate::rule::list(&f.db).unwrap().is_empty());
    assert_still_approved(&f, id, 0);
    assert_second_undo_refused(&mut f, id);
}

#[test]
fn undoing_a_rule_without_history_deletes_only_the_rule() {
    let mut f = Fixture::new();
    let a = f.row(day(1), -1200, "Tesco", Some("shopping"));
    let id = f.file(SuggestionKind::Rule, grocery_rule("Tesco"));
    approve_it(&mut f, id, ApproveOptions::default());

    let undone = undo_approval(&mut f.db, id).unwrap();

    assert_eq!(undone.parts, [reversed(Part::Rule, 1)]);
    assert_eq!(rule_count(&f), 0);
    assert_eq!(f.category_of(a).as_deref(), Some("shopping"));
    assert_second_undo_refused(&mut f, id);
}

#[test]
fn a_rule_edited_since_keeps_the_rule_and_its_history() {
    let mut f = Fixture::new();
    let a = f.row(day(1), -1200, "Tesco", None);
    let id = f.file(SuggestionKind::Rule, grocery_rule("Tesco"));
    let applied = approve_it(&mut f, id, HISTORY);
    let Applied::Rule {
        history: Some(batch),
        ..
    } = applied
    else {
        panic!("expected a history batch");
    };
    let Payload::Rule(edited) =
        Payload::parse(SuggestionKind::Rule, &grocery_rule("Tesco Extra")).unwrap()
    else {
        unreachable!();
    };
    crate::rule::update(&mut f.db, rule_id(&applied), &edited).unwrap();
    let before = dump(&f);

    let undone = undo_approval(&mut f.db, id).unwrap();

    assert_eq!(
        undone.parts,
        [
            kept(Part::HistoryBatch, 1, Kept::EditedByUser),
            kept(Part::Rule, 1, Kept::EditedByUser)
        ]
    );
    assert_eq!(dump(&f), before);
    assert_eq!(f.category_of(a).as_deref(), Some("food.groceries"));
    assert_eq!(
        crate::change::get(&f.db, batch).unwrap().status,
        BatchStatus::Applied
    );
}

#[test]
fn a_rule_edited_since_without_history_is_kept() {
    let mut f = Fixture::new();
    let id = f.file(SuggestionKind::Rule, grocery_rule("Tesco"));
    let applied = approve_it(&mut f, id, ApproveOptions::default());
    let Payload::Rule(edited) =
        Payload::parse(SuggestionKind::Rule, &grocery_rule("Aldi")).unwrap()
    else {
        unreachable!();
    };
    crate::rule::update(&mut f.db, rule_id(&applied), &edited).unwrap();

    let undone = undo_approval(&mut f.db, id).unwrap();

    assert_eq!(undone.parts, [kept(Part::Rule, 1, Kept::EditedByUser)]);
    assert_eq!(rule_count(&f), 1);
}

#[test]
fn a_rule_whose_history_was_undone_on_its_own_is_still_deleted() {
    let mut f = Fixture::new();
    let a = f.row(day(1), -1200, "Tesco", None);
    let id = f.file(SuggestionKind::Rule, grocery_rule("Tesco"));
    let Applied::Rule {
        history: Some(batch),
        ..
    } = approve_it(&mut f, id, HISTORY)
    else {
        panic!("expected a history batch");
    };
    crate::change::undo(&mut f.db, batch).unwrap();
    assert_eq!(f.category_of(a), None);

    let undone = undo_approval(&mut f.db, id).unwrap();

    assert_eq!(
        undone.parts,
        [
            kept(Part::HistoryBatch, 1, Kept::AlreadyReversed),
            reversed(Part::Rule, 1)
        ]
    );
    assert_eq!(rule_count(&f), 0);
    assert_still_approved(&f, id, 0);
    assert_second_undo_refused(&mut f, id);
}

#[test]
fn a_rule_the_user_deleted_is_gone_and_its_history_still_reversed() {
    let mut f = Fixture::new();
    let a = f.row(day(1), -1200, "Tesco", None);
    let id = f.file(SuggestionKind::Rule, grocery_rule("Tesco"));
    let applied = approve_it(&mut f, id, HISTORY);
    // Deleting a rule keeps the categories it set.
    crate::rule::delete(&mut f.db, rule_id(&applied)).unwrap();
    assert_eq!(f.category_of(a).as_deref(), Some("food.groceries"));

    let undone = undo_approval(&mut f.db, id).unwrap();

    assert_eq!(
        undone.parts,
        [
            reversed(Part::HistoryBatch, 1),
            kept(Part::Rule, 1, Kept::Gone)
        ]
    );
    assert_eq!(f.category_of(a), None);
    assert_second_undo_refused(&mut f, id);
}

#[test]
fn a_row_the_user_deleted_leaves_nothing_to_undo() {
    let mut f = Fixture::new();
    f.row(day(1), -350, "COFFEE", None);
    let alias = f.file(
        SuggestionKind::MerchantAlias,
        json!({"pattern": "COFFEE", "display_name": "Corner Café"}),
    );
    let applied = approve_it(&mut f, alias, ApproveOptions::default());
    crate::merchant::delete(&mut f.db, alias_id(&applied)).unwrap();
    let rule = f.file(SuggestionKind::Rule, grocery_rule("Tesco"));
    let applied = approve_it(&mut f, rule, ApproveOptions::default());
    crate::rule::delete(&mut f.db, rule_id(&applied)).unwrap();

    // Each approval's only part is gone: nothing is left to reverse.
    assert_second_undo_refused(&mut f, alias);
    assert_second_undo_refused(&mut f, rule);
}

#[test]
fn a_failure_late_in_a_rules_undo_changes_nothing() {
    let mut f = Fixture::new();
    f.row(day(1), -1200, "Tesco", None);
    let id = f.file(SuggestionKind::Rule, grocery_rule("Tesco"));
    approve_it(&mut f, id, HISTORY);
    // After the history batch is undone (and logged), deleting the rule fails.
    f.conn()
        .execute_batch(
            "CREATE TEMP TRIGGER fail_late BEFORE DELETE ON main.rule \
             BEGIN SELECT RAISE(ABORT, 'injected'); END;",
        )
        .unwrap();
    let before = dump(&f);

    assert!(undo_approval(&mut f.db, id).is_err());

    assert_eq!(dump(&f), before);
    assert_still_approved(&f, id, 0);
}

// Transfer pairs ------------------------------------------------------------------

fn free_pair(f: &Fixture) -> (TransactionId, TransactionId) {
    let out = f.row(day(2), -5000, "To savings", None);
    let inn = f.row_on(f.savings, day(2), 5000, "From current", None);
    (out, inn)
}

fn pair_suggestion(f: &mut Fixture, out: TransactionId, inn: TransactionId) -> SuggestionId {
    f.file(
        SuggestionKind::TransferPair,
        json!({"outflow_id": out.get(), "inflow_id": inn.get()}),
    )
}

fn group_of(f: &Fixture, transaction: TransactionId) -> Option<TransferGroupId> {
    f.conn()
        .query_row(
            "SELECT transfer_group_id FROM \"transaction\" WHERE id = ?1",
            [transaction],
            |row| row.get(0),
        )
        .unwrap()
}

fn group_status(f: &Fixture, group: TransferGroupId) -> crate::transfer::TransferStatus {
    crate::transfer::group(&f.db, group).unwrap().status
}

#[test]
fn undoing_a_pair_the_approval_made_dissolves_it() {
    let mut f = Fixture::new();
    let (out, inn) = free_pair(&f);
    let id = pair_suggestion(&mut f, out, inn);
    approve_it(&mut f, id, ApproveOptions::default());
    assert_eq!(
        get(&f.db, id).unwrap().applied.unwrap()["created_group"],
        json!("created")
    );

    let undone = undo_approval(&mut f.db, id).unwrap();

    assert_eq!(undone.parts, [reversed(Part::TransferPair, 1)]);
    assert_eq!((group_of(&f, out), group_of(&f, inn)), (None, None));
    assert_eq!(f.count("transfer_group"), 0);
    assert_still_approved(&f, id, 0);
    assert_second_undo_refused(&mut f, id);
}

#[test]
fn undoing_detections_pair_suggests_it_again() {
    let mut f = Fixture::new();
    let (out, inn) = free_pair(&f);
    f.transfer(out, inn, false);
    let group = group_of(&f, out).unwrap();
    let id = pair_suggestion(&mut f, out, inn);
    approve_it(&mut f, id, ApproveOptions::default());
    assert_eq!(
        get(&f.db, id).unwrap().applied.unwrap()["created_group"],
        json!("confirmed")
    );

    let undone = undo_approval(&mut f.db, id).unwrap();

    assert_eq!(undone.parts, [reversed(Part::TransferPair, 1)]);
    assert_eq!(
        group_status(&f, group),
        crate::transfer::TransferStatus::Suggested
    );
    assert_eq!(group_of(&f, inn), Some(group));
    assert_second_undo_refused(&mut f, id);
}

#[test]
fn a_pair_unpaired_since_is_kept() {
    let mut f = Fixture::new();
    let (out, inn) = free_pair(&f);
    let id = pair_suggestion(&mut f, out, inn);
    let Applied::TransferPair { group } = approve_it(&mut f, id, ApproveOptions::default()) else {
        panic!("expected a pair");
    };
    crate::transfer::unpair(&mut f.db, group).unwrap();
    let before = dump(&f);

    let undone = undo_approval(&mut f.db, id).unwrap();

    assert_eq!(
        undone.parts,
        [kept(Part::TransferPair, 1, Kept::ChangedSince)]
    );
    assert_eq!(dump(&f), before);
    assert_eq!(
        group_status(&f, group),
        crate::transfer::TransferStatus::Rejected
    );
}

#[test]
fn an_old_pair_record_without_created_group_suggests_the_pair_again() {
    let mut f = Fixture::new();
    let (out, inn) = free_pair(&f);
    let id = pair_suggestion(&mut f, out, inn);
    // As an approval before SLI-224 left it: a new group, no flag.
    let group = crate::transfer::record_confirmed_pair(f.conn(), out, inn).unwrap();
    approve_as_before(&f, id, json!({"transfer_group_id": group.get()}));

    let undone = undo_approval(&mut f.db, id).unwrap();

    assert_eq!(undone.parts, [reversed(Part::TransferPair, 1)]);
    assert_eq!(
        group_status(&f, group),
        crate::transfer::TransferStatus::Suggested
    );
    assert_second_undo_refused(&mut f, id);
}

#[test]
fn an_earlier_record_with_a_true_flag_dissolves_the_group() {
    let mut f = Fixture::new();
    let (out, inn) = free_pair(&f);
    let id = pair_suggestion(&mut f, out, inn);
    // As an earlier build of SLI-224 wrote it: `created_group` a bool.
    let group = crate::transfer::record_confirmed_pair(f.conn(), out, inn).unwrap();
    approve_as_before(
        &f,
        id,
        json!({"transfer_group_id": group.get(), "created_group": true}),
    );

    let undone = undo_approval(&mut f.db, id).unwrap();

    assert_eq!(undone.parts, [reversed(Part::TransferPair, 1)]);
    assert_eq!(f.count("transfer_group"), 0);
}

// Merchant names ------------------------------------------------------------------

fn display_of(f: &Fixture, transaction: TransactionId) -> String {
    f.conn()
        .query_row(
            "SELECT merchant_display FROM \"transaction\" WHERE id = ?1",
            [transaction],
            |row| row.get(0),
        )
        .unwrap()
}

fn alias_id(applied: &Applied) -> MerchantAliasId {
    match applied {
        Applied::MerchantAlias { alias, .. } => *alias,
        other => panic!("expected an alias, got {other:?}"),
    }
}

#[test]
fn undoing_an_alias_deletes_it_and_keeps_names_the_user_set() {
    let mut f = Fixture::new();
    let a = f.row(day(1), -350, "COFFEE", None);
    let b = f.row(day(2), -350, "coffee", None);
    crate::merchant::recompute_all(f.conn()).unwrap();
    let derived = display_of(&f, a);
    let id = f.file(
        SuggestionKind::MerchantAlias,
        json!({"pattern": "COFFEE", "display_name": "Corner Café"}),
    );
    approve_it(&mut f, id, ApproveOptions::default());
    assert_eq!(display_of(&f, a), "Corner Café");
    f.conn()
        .execute(
            "UPDATE \"transaction\" SET merchant_display = 'Mine', \
             merchant_display_source = 'user' WHERE id = ?1",
            [b],
        )
        .unwrap();

    let undone = undo_approval(&mut f.db, id).unwrap();

    assert_eq!(undone.parts, [reversed(Part::MerchantAlias, 1)]);
    assert_eq!(f.count("merchant_alias"), 0);
    assert_eq!(display_of(&f, a), derived);
    assert_eq!(display_of(&f, b), "Mine");
    // The result names no text.
    let shown = format!("{undone:?}");
    assert!(
        !shown.contains("Corner") && !shown.contains("COFFEE"),
        "{shown}"
    );
    assert_second_undo_refused(&mut f, id);
}

#[test]
fn an_alias_edited_since_is_kept() {
    let mut f = Fixture::new();
    let a = f.row(day(1), -350, "COFFEE", None);
    let id = f.file(
        SuggestionKind::MerchantAlias,
        json!({"pattern": "COFFEE", "display_name": "Corner Café"}),
    );
    let applied = approve_it(&mut f, id, ApproveOptions::default());
    let renamed = AliasDefinition::new(
        AliasKind::Exact,
        "COFFEE",
        DisplayName::new("The Corner").unwrap(),
    )
    .unwrap();
    crate::merchant::edit(&mut f.db, alias_id(&applied), &renamed).unwrap();
    let before = dump(&f);

    let undone = undo_approval(&mut f.db, id).unwrap();

    assert_eq!(
        undone.parts,
        [kept(Part::MerchantAlias, 1, Kept::EditedByUser)]
    );
    assert_eq!(dump(&f), before);
    assert_eq!(display_of(&f, a), "The Corner");
}

// Refund links --------------------------------------------------------------------

fn link_id(applied: &Applied) -> LinkId {
    match applied {
        Applied::RefundLink { link } => *link,
        other => panic!("expected a link, got {other:?}"),
    }
}

fn refund_suggestion(
    f: &mut Fixture,
    refund: TransactionId,
    purchase: TransactionId,
    amount: Option<i64>,
) -> SuggestionId {
    let mut payload = json!({"refund_id": refund.get(), "purchase_id": purchase.get(),
                             "link_kind": "refund"});
    if let Some(amount) = amount {
        payload["amount_minor"] = json!(amount);
    }
    f.file(SuggestionKind::RefundLink, payload)
}

fn links_on(f: &Fixture, inflow: TransactionId) -> Vec<(i64, String)> {
    f.conn()
        .prepare(
            "SELECT amount_minor, status FROM transaction_link WHERE inflow_id = ?1 ORDER BY id",
        )
        .unwrap()
        .query_map([inflow], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

/// A purchase of 60.00, its refund of 60.00, and another payment in of
/// 30.00 that detection suggested as a refund of it: linking the whole
/// refund drops that suggestion.
fn shoes(f: &Fixture) -> (TransactionId, TransactionId, TransactionId) {
    let shoes = f.row(day(3), -6000, "Shoes", None);
    let back = f.row(day(9), 6000, "Shoes", None);
    let other = f.row(day(5), 3000, "Shoes", None);
    f.refund(other, shoes, 3000, false);
    (shoes, back, other)
}

#[test]
fn undoing_a_refund_link_puts_back_what_it_replaced_and_logs_the_links() {
    let mut f = Fixture::new();
    let (shoes, back, other) = shoes(&f);
    let id = refund_suggestion(&mut f, back, shoes, None);
    approve_it(&mut f, id, ApproveOptions::default());
    assert!(links_on(&f, other).is_empty(), "the approval dropped it");
    let logged = unbatched_log(&f, "links").len();

    let undone = undo_approval(&mut f.db, id).unwrap();

    assert_eq!(
        undone.parts,
        [reversed(Part::Link, 1), reversed(Part::ReplacedLinks, 1)]
    );
    assert!(links_on(&f, back).is_empty());
    assert_eq!(links_on(&f, other), [(3000, "suggested".to_owned())]);
    // One `links` entry per money in the undo changed, from the app, with
    // no batch.
    assert_eq!(
        unbatched_log(&f, "links")[logged..],
        [(back, "app".to_owned()), (other, "app".to_owned())]
    );
    assert_still_approved(&f, id, 0);
    assert_second_undo_refused(&mut f, id);
}

#[test]
fn a_suggested_link_confirmed_in_place_is_suggested_again() {
    let mut f = Fixture::new();
    let shoes = f.row(day(3), -6000, "Shoes", None);
    let back = f.row(day(9), 4000, "Shoes", None);
    f.refund(back, shoes, 2500, false);
    let suggested = f.conn().last_insert_rowid();
    let before = dump(&f);
    let id = refund_suggestion(&mut f, back, shoes, Some(4000));
    let applied = approve_it(&mut f, id, ApproveOptions::default());
    assert_eq!(link_id(&applied).get(), suggested, "confirmed in place");

    let undone = undo_approval(&mut f.db, id).unwrap();

    assert_eq!(
        undone.parts,
        [reversed(Part::Link, 1), reversed(Part::ReplacedLinks, 1)]
    );
    assert_eq!(links_on(&f, back), [(2500, "suggested".to_owned())]);
    // The link table is as before the approval, the row under its own ID.
    let links = |rows: Vec<String>| -> Vec<String> {
        rows.into_iter()
            .filter(|row| row.starts_with("transaction_link:"))
            .collect()
    };
    assert_eq!(links(dump(&f)), links(before));
    assert_second_undo_refused(&mut f, id);
}

#[test]
fn a_link_changed_since_is_kept_with_what_it_replaced() {
    let mut f = Fixture::new();
    let (shoes, back, _) = shoes(&f);
    let id = refund_suggestion(&mut f, back, shoes, None);
    let applied = approve_it(&mut f, id, ApproveOptions::default());
    // The user unlinks it.
    link::reject(&mut f.db, link_id(&applied)).unwrap();
    let before = dump(&f);

    let undone = undo_approval(&mut f.db, id).unwrap();

    assert_eq!(
        undone.parts,
        [
            kept(Part::Link, 1, Kept::ChangedSince),
            kept(Part::ReplacedLinks, 1, Kept::ChangedSince)
        ]
    );
    assert_eq!(dump(&f), before);
}

#[test]
fn an_old_link_record_without_replaced_only_deletes_the_link() {
    let mut f = Fixture::new();
    let (shoes, back, other) = shoes(&f);
    let id = refund_suggestion(&mut f, back, shoes, None);
    // As an approval before SLI-224 left it: no record of what it replaced.
    let link = link::create(
        &mut f.db,
        &NewLink {
            kind: LinkKind::Refund,
            inflow: back,
            target: LinkTarget::Purchase(shoes),
            amount: Money::new(6000, Currency::GBP),
        },
    )
    .unwrap();
    approve_as_before(&f, id, json!({"link_id": link.get(), "amount_minor": 6000}));

    let undone = undo_approval(&mut f.db, id).unwrap();

    assert_eq!(undone.parts, [reversed(Part::Link, 1)]);
    assert!(links_on(&f, back).is_empty());
    assert!(
        links_on(&f, other).is_empty(),
        "nothing recorded to put back"
    );
    assert_second_undo_refused(&mut f, id);
}

#[test]
fn a_replaced_settlement_suggestion_stays_dropped() {
    let mut f = Fixture::new();
    let shoes = f.row(day(3), -6000, "Shoes", None);
    let back = f.row(day(9), 6000, "Shoes", None);
    f.conn()
        .execute(
            "INSERT INTO transaction_link (kind, inflow_id, share_label, amount_minor, status) \
             VALUES ('settlement', ?1, 'Sam Jones', 1000, 'suggested')",
            [back],
        )
        .unwrap();
    let id = refund_suggestion(&mut f, back, shoes, None);
    approve_it(&mut f, id, ApproveOptions::default());
    // The record keeps the dropped settlement, but not whose it was.
    let record = get(&f.db, id).unwrap().applied.unwrap();
    assert_eq!(record["replaced"][0]["kind"], json!("settlement"));
    assert!(!record.to_string().contains("Sam"), "{record}");

    let undone = undo_approval(&mut f.db, id).unwrap();

    // Without its label the schema refuses it, so it stays dropped
    // (`link::suggest` derives it again).
    assert_eq!(
        undone.parts,
        [
            reversed(Part::Link, 1),
            kept(Part::ReplacedLinks, 1, Kept::ChangedSince)
        ]
    );
    assert!(links_on(&f, back).is_empty());
    assert_second_undo_refused(&mut f, id);
}

#[test]
fn a_replaced_row_touching_neither_side_is_corrupt() {
    let mut f = Fixture::new();
    let (shoes, back, _) = shoes(&f);
    let elsewhere = f.row(day(4), -900, "Hat", None);
    let elsewhere_in = f.row(day(6), 900, "Hat", None);
    let id = refund_suggestion(&mut f, back, shoes, None);
    let link = link::create(
        &mut f.db,
        &NewLink {
            kind: LinkKind::Refund,
            inflow: back,
            target: LinkTarget::Purchase(shoes),
            amount: Money::new(6000, Currency::GBP),
        },
    )
    .unwrap();
    approve_as_before(
        &f,
        id,
        json!({"link_id": link.get(), "amount_minor": 6000, "replaced": [{
            "id": 999, "kind": "refund", "inflow": elsewhere_in.get(),
            "target": elsewhere.get(), "amount_minor": 900, "status": "suggested",
            "created_at": "2026-10-06T00:00:00.000Z"}]}),
    );
    let before = dump(&f);

    assert_corrupt(&mut f, id);
    assert_eq!(dump(&f), before);
}

#[test]
fn a_failure_late_in_a_links_undo_changes_nothing() {
    let mut f = Fixture::new();
    let (shoes, back, _) = shoes(&f);
    let id = refund_suggestion(&mut f, back, shoes, None);
    approve_it(&mut f, id, ApproveOptions::default());
    // The link is deleted and the replaced row put back; logging fails.
    f.conn()
        .execute_batch(
            "CREATE TEMP TRIGGER fail_late BEFORE INSERT ON main.transaction_log \
             BEGIN SELECT RAISE(ABORT, 'injected'); END;",
        )
        .unwrap();
    let before = dump(&f);

    assert!(undo_approval(&mut f.db, id).is_err());

    assert_eq!(dump(&f), before);
    assert_still_approved(&f, id, 0);
}

// Refusals ------------------------------------------------------------------------

/// Undoing `id` is refused as corrupt, and the suggestion stays approved.
fn assert_corrupt(f: &mut Fixture, id: SuggestionId) {
    let error = undo_approval(&mut f.db, id).unwrap_err();
    assert!(
        matches!(error, ApproveError::Inbox(Error::Corrupt(corrupt)) if corrupt == id),
        "{error:?}"
    );
    let status: String = f
        .conn()
        .query_row("SELECT status FROM suggestion WHERE id = ?1", [id], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(status, "approved");
}

#[test]
fn an_approval_record_that_does_not_read_is_corrupt() {
    let mut f = Fixture::new();
    let (out, inn) = free_pair(&f);
    let (shoes, back, _) = shoes(&f);

    // Not JSON at all (the schema's check is switched off to store it).
    let garbled = pair_suggestion(&mut f, out, inn);
    f.conn()
        .execute_batch("PRAGMA ignore_check_constraints = ON")
        .unwrap();
    f.conn()
        .execute(
            "UPDATE suggestion SET status = 'approved', \
             decided_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now'), applied_json = '{not json' \
             WHERE id = ?1",
            [garbled],
        )
        .unwrap();
    f.conn()
        .execute_batch("PRAGMA ignore_check_constraints = OFF")
        .unwrap();
    // JSON, but not a record's shape.
    let malformed = refund_suggestion(&mut f, back, shoes, None);
    approve_as_before(
        &f,
        malformed,
        json!({"link_id": "seven", "amount_minor": 6000}),
    );
    let before = dump(&f);

    for id in [garbled, malformed] {
        assert_corrupt(&mut f, id);
    }
    assert_eq!(dump(&f), before);
}

#[test]
fn a_record_of_another_kind_is_corrupt() {
    let mut f = Fixture::new();
    let (out, inn) = free_pair(&f);
    let id = pair_suggestion(&mut f, out, inn);
    // A merchant name's record on a transfer pair.
    approve_as_before(&f, id, json!({"merchant_alias_id": 1, "renamed": 0}));
    let before = dump(&f);

    assert_corrupt(&mut f, id);
    assert_eq!(dump(&f), before);
}

#[test]
fn an_approval_without_a_record_is_corrupt() {
    let mut f = Fixture::new();
    let (out, inn) = free_pair(&f);
    let id = pair_suggestion(&mut f, out, inn);
    f.conn()
        .execute(
            "UPDATE suggestion SET status = 'approved', \
             decided_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ?1",
            [id],
        )
        .unwrap();
    let before = dump(&f);

    assert_corrupt(&mut f, id);
    assert_eq!(dump(&f), before);
}

#[test]
fn only_an_approval_is_undone() {
    let mut f = Fixture::new();
    let coffee = f.row(day(1), -350, "Coffee", None);
    let pending = f.file(
        SuggestionKind::Categorization,
        json!({"items": [{"transaction_id": coffee.get(), "category": "food.eating_out"}]}),
    );
    let rejected = f.file(
        SuggestionKind::Categorization,
        json!({"items": [{"transaction_id": coffee.get(), "category": "shopping"}]}),
    );
    reject(&mut f.db, rejected, None).unwrap();
    let before = dump(&f);

    for (id, status) in [
        (pending, SuggestionStatus::Pending),
        (rejected, SuggestionStatus::Rejected),
    ] {
        let error = undo_approval(&mut f.db, id).unwrap_err();
        assert!(
            matches!(error, ApproveError::NotApproved { id: refused, status: found }
                if refused == id && found == status),
            "{error:?}"
        );
    }
    let missing = SuggestionId::new(999);
    assert!(matches!(
        undo_approval(&mut f.db, missing).unwrap_err(),
        ApproveError::Inbox(Error::NotFound(id)) if id == missing
    ));
    assert_eq!(dump(&f), before);
    assert_eq!(
        get(&f.db, pending).unwrap().status,
        SuggestionStatus::Pending
    );
}

#[test]
fn a_suggestion_another_decision_approved_is_refused() {
    let mut f = Fixture::new();
    let tesco = f.row(day(1), -1200, "Tesco", None);
    let covered = f.file(
        SuggestionKind::Categorization,
        json!({"items": [{"transaction_id": tesco.get(), "category": "food.groceries"}]}),
    );
    let rule = f.file(SuggestionKind::Rule, grocery_rule("Tesco"));
    assert_eq!(
        approve(&mut f.db, rule, HISTORY).unwrap().settled,
        [covered]
    );
    let before = dump(&f);

    let error = undo_approval(&mut f.db, covered).unwrap_err();

    assert!(
        matches!(error, ApproveError::Settled(id) if id == covered),
        "{error:?}"
    );
    assert_eq!(dump(&f), before);
}
