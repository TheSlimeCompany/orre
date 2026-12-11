use crate::budget::{self, BudgetGroup, NewBudget};
use crate::category::assign;
use crate::checks;
use crate::db::Database;
use crate::duplicate::{self, DuplicateWindow, MergeRequest};
use crate::exclusion::ExclusionReason;
use crate::id::{AccountId, DuplicateCandidateId, TransactionId};
use crate::inbox::{self, ApproveOptions, NewSuggestion, Payload, SuggestionId, SuggestionKind};
use crate::link;
use crate::mcp_client::ClientName;
use crate::money::Currency;
use crate::reporting::budget_status::budget_status;
use crate::reporting::overview::{OverviewQuery, landing_month, opening_overview, overview};
use crate::reporting::period::{StartDay, Weekends};
use crate::setting;

use super::super::test_ledger::{TestLedger, date};
use super::*;

fn period(text: &str) -> Period {
    text.parse().unwrap()
}

fn key(text: &str) -> CategoryKey {
    CategoryKey::new(text).unwrap()
}

fn gbp(minor: i64) -> Money {
    Money::new(minor, Currency::GBP)
}

fn on(day: u32) -> MonthStart {
    MonthStart::new(StartDay::day(day).unwrap(), Weekends::Keep)
}

fn state_of(
    today: &str,
    month: &str,
    earliest: Option<&str>,
    start: MonthStart,
) -> Option<HomeState> {
    state(date(today), period(month), earliest.map(date), start)
}

fn calendar(today: &str, month: &str, earliest: Option<&str>) -> Option<HomeState> {
    state_of(today, month, earliest, MonthStart::CALENDAR)
}

// The state, by the rule alone ----------------------------------------------

#[test]
fn first_run_when_rows_exist_and_no_period_has_ended() {
    // The earliest row is in today's period: nothing before it has ended.
    assert_eq!(
        calendar("2026-11-18", "2026-11", Some("2026-11-02")),
        Some(HomeState::FirstRun)
    );
    assert_eq!(
        calendar("2026-11-01", "2026-11", Some("2026-11-01")),
        Some(HomeState::FirstRun)
    );
}

#[test]
fn no_state_for_empty_books() {
    for month in ["2026-10", "2026-11", "2026-12"] {
        assert_eq!(calendar("2026-11-18", month, None), None, "{month}");
    }
}

#[test]
fn mid_month_when_an_earlier_period_has_ended() {
    assert_eq!(
        calendar("2026-11-18", "2026-11", Some("2026-10-31")),
        Some(HomeState::MidMonth)
    );
    assert_eq!(
        calendar("2026-11-18", "2026-11", Some("2020-01-05")),
        Some(HomeState::MidMonth)
    );
}

#[test]
fn month_close_when_the_period_in_view_has_ended() {
    assert_eq!(
        calendar("2026-11-18", "2026-10", Some("2026-10-02")),
        Some(HomeState::MonthClose)
    );
    // However recent the earliest row: the period in view decides.
    assert_eq!(
        calendar("2026-11-18", "2026-10", Some("2026-11-17")),
        Some(HomeState::MonthClose)
    );
}

#[test]
fn an_earlier_period_with_no_rows_is_still_a_close() {
    // Rows only in November; October and a year ago have none.
    for month in ["2026-10", "2025-11"] {
        assert_eq!(
            calendar("2026-11-18", month, Some("2026-11-02")),
            Some(HomeState::MonthClose),
            "{month}"
        );
    }
}

#[test]
fn a_future_period_follows_the_same_rule() {
    // First-run books: December hasn't ended, and no period has.
    assert_eq!(
        calendar("2026-11-18", "2026-12", Some("2026-11-02")),
        Some(HomeState::FirstRun)
    );
    assert_eq!(
        calendar("2026-11-18", "2027-06", Some("2026-11-02")),
        Some(HomeState::FirstRun)
    );
    // Mid-month books: an earlier period has ended.
    assert_eq!(
        calendar("2026-11-18", "2026-12", Some("2026-09-30")),
        Some(HomeState::MidMonth)
    );
    // A row dated in the future doesn't make an earlier period end.
    assert_eq!(
        calendar("2026-11-18", "2026-12", Some("2026-12-24")),
        Some(HomeState::FirstRun)
    );
}

#[test]
fn the_last_day_is_not_ended_and_the_next_day_is() {
    let earliest = Some("2026-10-05");
    assert_eq!(
        calendar("2026-10-31", "2026-10", earliest),
        Some(HomeState::FirstRun)
    );
    assert_eq!(
        calendar("2026-11-01", "2026-10", earliest),
        Some(HomeState::MonthClose)
    );
    // The day after October ends, November is mid-month: October has ended.
    assert_eq!(
        calendar("2026-11-01", "2026-11", earliest),
        Some(HomeState::MidMonth)
    );
}

#[test]
fn a_non_calendar_month_start_picks_the_right_state() {
    // The 15th: `2026-10` runs 15 Oct to 14 Nov.
    let fifteenth = on(15);
    assert_eq!(period("2026-10").first_day(fifteenth), date("2026-10-15"));
    assert_eq!(period("2026-10").last_day(fifteenth), date("2026-11-14"));
    assert_eq!(
        state_of("2026-11-14", "2026-10", Some("2026-10-20"), fifteenth),
        Some(HomeState::FirstRun)
    );
    assert_eq!(
        state_of("2026-11-15", "2026-10", Some("2026-10-20"), fifteenth),
        Some(HomeState::MonthClose)
    );
    // On 10 Nov the calendar's October has ended, the 15th's hasn't: the
    // name is the same, the dates are not.
    assert_eq!(
        calendar("2026-11-10", "2026-10", Some("2026-10-20")),
        Some(HomeState::MonthClose)
    );
    assert_eq!(
        state_of("2026-11-10", "2026-10", Some("2026-10-20"), fifteenth),
        Some(HomeState::FirstRun)
    );
    // A row on 14 Oct is in the 15th's September, which has ended.
    assert_eq!(
        state_of("2026-11-10", "2026-10", Some("2026-10-14"), fifteenth),
        Some(HomeState::MidMonth)
    );

    // The 25th names the next month: `2026-11` runs 25 Oct to 24 Nov.
    let twenty_fifth = on(25);
    assert_eq!(
        period("2026-11").first_day(twenty_fifth),
        date("2026-10-25")
    );
    assert_eq!(
        state_of("2026-11-24", "2026-11", Some("2026-10-26"), twenty_fifth),
        Some(HomeState::FirstRun)
    );
    assert_eq!(
        state_of("2026-11-25", "2026-11", Some("2026-10-26"), twenty_fifth),
        Some(HomeState::MonthClose)
    );
    assert_eq!(
        state_of("2026-11-25", "2026-12", Some("2026-10-26"), twenty_fifth),
        Some(HomeState::MidMonth)
    );

    // The 1st, moved to the Friday before: `2026-08` starts Fri 31 Jul, so
    // July ends on the 30th.
    let friday = MonthStart::new(StartDay::FIRST, Weekends::FridayBefore);
    assert_eq!(period("2026-07").last_day(friday), date("2026-07-30"));
    assert_eq!(
        state_of("2026-07-30", "2026-07", Some("2026-07-02"), friday),
        Some(HomeState::FirstRun)
    );
    assert_eq!(
        state_of("2026-07-31", "2026-07", Some("2026-07-02"), friday),
        Some(HomeState::MonthClose)
    );
    assert_eq!(
        state_of("2026-07-31", "2026-08", Some("2026-07-02"), friday),
        Some(HomeState::MidMonth)
    );
    // A row on 31 Jul is August's: no period has ended yet.
    assert_eq!(
        state_of("2026-07-31", "2026-08", Some("2026-07-31"), friday),
        Some(HomeState::FirstRun)
    );
}

// The state, from the database -------------------------------------------------

fn query(month: &str, today: &str) -> OverviewQuery {
    OverviewQuery {
        month: period(month),
        account: None,
        today: date(today),
    }
}

fn home(ledger: &TestLedger, month: &str, today: &str) -> HomeOverview {
    home_overview(&ledger.reader(), &query(month, today)).unwrap()
}

#[test]
fn the_state_is_read_from_the_books() {
    let mut ledger = TestLedger::new();
    let account = ledger.account("Current", Currency::GBP);
    assert_eq!(home(&ledger, "2026-11", "2026-11-18").home.state, None);

    ledger.row(account, "2026-11-03", -1_000, None);
    assert_eq!(
        home(&ledger, "2026-11", "2026-11-18").home.state,
        Some(HomeState::FirstRun)
    );
    assert_eq!(
        home(&ledger, "2026-10", "2026-11-18").home.state,
        Some(HomeState::MonthClose)
    );

    // An excluded row still means the books have rows.
    let older = ledger.row(account, "2026-09-28", -500, Some("food"));
    ledger.exclude(older, ExclusionReason::Disputed);
    assert_eq!(
        home(&ledger, "2026-11", "2026-11-18").home.state,
        Some(HomeState::MidMonth)
    );

    // The month start is read with the rest.
    setting::set_month_start(&mut ledger.db, on(15)).unwrap();
    assert_eq!(
        home(&ledger, "2026-10", "2026-11-10").home.state,
        Some(HomeState::MidMonth)
    );
}

#[test]
fn empty_books_with_accounts_have_no_state() {
    let mut ledger = TestLedger::new();
    ledger.account("Current", Currency::GBP);
    ledger.account("Euro", Currency::EUR);
    let read = home(&ledger, "2026-10", "2026-11-18");
    assert_eq!(read.home.state, None);
    assert_eq!(read.home.to_review, 0);
}

// Targets ----------------------------------------------------------------------

fn set_budget(ledger: &mut TestLedger, category: &str, month: Option<&str>, minor: i64) {
    budget::set(
        &mut ledger.db,
        &NewBudget {
            category: key(category),
            month: month.map(period),
            amount: gbp(minor),
            group: BudgetGroup::Flex,
        },
    )
    .unwrap();
}

fn target(ledger: &TestLedger, month: &str, category: &str) -> Option<Money> {
    targets(&ledger.reader(), period(month))
        .unwrap()
        .into_iter()
        .find(|entry| entry.category.as_str() == category)
        .unwrap_or_else(|| panic!("no entry for {category}"))
        .target
}

#[test]
fn every_spending_category_is_listed_in_tree_order() {
    let ledger = TestLedger::new();
    let tree = ledger.db.categories().unwrap();
    let spending: Vec<CategoryKey> = tree
        .iter()
        .filter(|category| category.kind() == CategoryKind::Spending)
        .map(|category| category.key().clone())
        .collect();
    let listed: Vec<CategoryKey> = targets(&ledger.reader(), period("2026-11"))
        .unwrap()
        .into_iter()
        .map(|entry| entry.category)
        .collect();
    assert_eq!(listed, spending);
    assert!(listed.iter().any(|key| key.as_str() == "food.groceries"));
    assert!(!listed.iter().any(|key| key.as_str().starts_with("income")));
    assert!(
        !listed
            .iter()
            .any(|key| key.as_str().starts_with("transfer"))
    );
}

#[test]
fn a_category_with_a_target_returns_it() {
    let mut ledger = TestLedger::new();
    set_budget(&mut ledger, "food.groceries", None, 25_000);
    assert_eq!(
        target(&ledger, "2026-11", "food.groceries"),
        Some(gbp(25_000))
    );
}

#[test]
fn a_category_without_one_returns_none() {
    let mut ledger = TestLedger::new();
    set_budget(&mut ledger, "food.groceries", None, 25_000);
    assert_eq!(target(&ledger, "2026-11", "shopping"), None);
    // A month's budget is that month's only.
    set_budget(&mut ledger, "shopping", Some("2026-12"), 9_000);
    assert_eq!(target(&ledger, "2026-11", "shopping"), None);
    assert_eq!(target(&ledger, "2026-12", "shopping"), Some(gbp(9_000)));
}

#[test]
fn a_zero_target_is_a_target_not_none() {
    let mut ledger = TestLedger::new();
    set_budget(&mut ledger, "shopping", None, 0);
    assert_eq!(target(&ledger, "2026-11", "shopping"), Some(gbp(0)));
    // A month's zero beats a standing amount too.
    set_budget(&mut ledger, "food", None, 50_000);
    set_budget(&mut ledger, "food", Some("2026-11"), 0);
    assert_eq!(target(&ledger, "2026-11", "food"), Some(gbp(0)));
}

#[test]
fn the_months_own_budget_beats_the_standing_one() {
    let mut ledger = TestLedger::new();
    set_budget(&mut ledger, "food.groceries", Some("2026-11"), 40_000);
    set_budget(&mut ledger, "food.groceries", None, 25_000);
    assert_eq!(
        target(&ledger, "2026-11", "food.groceries"),
        Some(gbp(40_000))
    );
    assert_eq!(
        target(&ledger, "2026-10", "food.groceries"),
        Some(gbp(25_000))
    );
    // By the month's name, under any month start.
    setting::set_month_start(&mut ledger.db, on(25)).unwrap();
    assert_eq!(
        target(&ledger, "2026-11", "food.groceries"),
        Some(gbp(40_000))
    );
    assert_eq!(
        target(&ledger, "2026-12", "food.groceries"),
        Some(gbp(25_000))
    );
}

#[test]
fn a_group_and_a_subcategory_keep_their_own_targets() {
    let mut ledger = TestLedger::new();
    set_budget(&mut ledger, "food", None, 60_000);
    set_budget(&mut ledger, "food.groceries", None, 25_000);
    assert_eq!(target(&ledger, "2026-11", "food"), Some(gbp(60_000)));
    assert_eq!(
        target(&ledger, "2026-11", "food.groceries"),
        Some(gbp(25_000))
    );
    // A group's children add nothing to it, and it gives them nothing.
    let mut ledger = TestLedger::new();
    set_budget(&mut ledger, "food.groceries", None, 25_000);
    assert_eq!(target(&ledger, "2026-11", "food"), None);
    let mut ledger = TestLedger::new();
    set_budget(&mut ledger, "food", None, 60_000);
    assert_eq!(target(&ledger, "2026-11", "food.groceries"), None);
}

#[test]
fn existing_budgets_are_read_unchanged() {
    let mut ledger = TestLedger::new();
    let account = ledger.account("Current", Currency::GBP);
    ledger.row(account, "2026-11-04", -1_234, Some("food.groceries"));
    set_budget(&mut ledger, "food", None, 60_000);
    set_budget(&mut ledger, "food.groceries", Some("2026-11"), 33_333);
    budget::set(
        &mut ledger.db,
        &NewBudget {
            category: key("shopping"),
            month: None,
            amount: Money::new(7_050, Currency::EUR),
            group: BudgetGroup::NonMonthly,
        },
    )
    .unwrap();
    let listed = budget::list(&ledger.db).unwrap();
    let status = budget_status(&ledger.reader(), period("2026-11")).unwrap();
    let before = snapshot(&ledger.db);

    let read = targets(&ledger.reader(), period("2026-11")).unwrap();
    let found = |category: &str| {
        read.iter()
            .find(|entry| entry.category.as_str() == category)
            .unwrap()
            .target
    };
    assert_eq!(found("food"), Some(gbp(60_000)));
    assert_eq!(found("food.groceries"), Some(gbp(33_333)));
    // In the budget's own currency, not converted.
    assert_eq!(found("shopping"), Some(Money::new(7_050, Currency::EUR)));
    // The same as budget_status says for each budget.
    for line in &status.budgets {
        assert_eq!(found(line.category.as_str()), Some(line.budget));
    }

    assert_eq!(snapshot(&ledger.db), before);
    assert_eq!(budget::list(&ledger.db).unwrap(), listed);
    assert_eq!(
        budget_status(&ledger.reader(), period("2026-11")).unwrap(),
        status
    );
}

// N to review ------------------------------------------------------------------

fn to_review_in(ledger: &TestLedger, month: &str) -> usize {
    to_review(&ledger.reader(), period(month)).unwrap()
}

#[test]
fn counts_uncategorised_rows_in_the_period() {
    let mut ledger = TestLedger::new();
    let account = ledger.account("Current", Currency::GBP);
    assert_eq!(to_review_in(&ledger, "2026-11"), 0);
    ledger.row(account, "2026-11-03", -1_000, None);
    ledger.row(account, "2026-11-30", 2_000, None);
    ledger.row(account, "2026-11-01", 0, None);
    assert_eq!(to_review_in(&ledger, "2026-11"), 3);
    // Imported rows count as manual ones do.
    ledger.start_importing();
    ledger.row(account, "2026-11-12", -700, None);
    ledger.stop_importing();
    assert_eq!(to_review_in(&ledger, "2026-11"), 4);
}

#[test]
fn ignores_categorised_rows() {
    let mut ledger = TestLedger::new();
    let account = ledger.account("Current", Currency::GBP);
    ledger.row(account, "2026-11-03", -1_000, Some("food"));
    ledger.row(account, "2026-11-04", 5_000, Some("income.salary"));
    ledger.row(account, "2026-11-05", -300, Some("transfer"));
    ledger.row(account, "2026-11-06", -200, None);
    assert_eq!(to_review_in(&ledger, "2026-11"), 1);
}

#[test]
fn leaves_out_every_split() {
    let mut ledger = TestLedger::new();
    let account = ledger.account("Current", Currency::GBP);
    let with_uncategorised_line = ledger.row(account, "2026-11-03", -1_000, None);
    ledger.split(
        with_uncategorised_line,
        &[(-600, None), (-400, Some("food.groceries"))],
    );
    let all_uncategorised = ledger.row(account, "2026-11-04", -1_000, None);
    ledger.split(all_uncategorised, &[(-500, None), (-500, None)]);
    let categorised = ledger.row(account, "2026-11-05", -1_000, None);
    ledger.split(
        categorised,
        &[(-300, Some("food")), (-700, Some("shopping"))],
    );
    assert_eq!(to_review_in(&ledger, "2026-11"), 0);
    ledger.row(account, "2026-11-06", -50, None);
    assert_eq!(to_review_in(&ledger, "2026-11"), 1);
}

#[test]
fn leaves_out_confirmed_transfer_legs() {
    let mut ledger = TestLedger::new();
    let current = ledger.account("Current", Currency::GBP);
    let savings = ledger.account("Savings", Currency::GBP);
    let out = ledger.row(current, "2026-11-03", -5_000, None);
    let into = ledger.row(savings, "2026-11-03", 5_000, None);
    assert_eq!(to_review_in(&ledger, "2026-11"), 2);
    ledger.transfer(out, into);
    assert_eq!(to_review_in(&ledger, "2026-11"), 0);
}

#[test]
fn leaves_out_the_money_in_of_a_confirmed_refund() {
    let mut ledger = TestLedger::new();
    let account = ledger.account("Current", Currency::GBP);
    let purchase = ledger.row(account, "2026-11-03", -4_000, None);
    let inflow = ledger.row(account, "2026-11-10", 4_000, None);
    assert_eq!(to_review_in(&ledger, "2026-11"), 2);
    ledger.refund(inflow, purchase, 4_000);
    // The purchase still needs one; its refund counts in it.
    assert_eq!(to_review_in(&ledger, "2026-11"), 1);
}

#[test]
fn pending_transfers_and_refunds_still_count() {
    let mut ledger = TestLedger::new();
    let current = ledger.account("Current", Currency::GBP);
    let savings = ledger.account("Savings", Currency::GBP);
    let out = ledger.row(current, "2026-11-03", -5_000, None);
    let into = ledger.row(savings, "2026-11-03", 5_000, None);
    ledger.suggested_transfer(out, into);
    let purchase = ledger.row(current, "2026-11-04", -4_000, Some("shopping"));
    let inflow = ledger.row(current, "2026-11-10", 4_000, None);
    ledger.suggested_refund(inflow, purchase, 4_000);
    assert_eq!(to_review_in(&ledger, "2026-11"), 3);
}

#[test]
fn leaves_out_excluded_rows() {
    let mut ledger = TestLedger::new();
    let account = ledger.account("Current", Currency::GBP);
    let disputed = ledger.row(account, "2026-11-03", -1_000, None);
    ledger.row(account, "2026-11-04", -1_000, None);
    assert_eq!(to_review_in(&ledger, "2026-11"), 2);
    ledger.exclude(disputed, ExclusionReason::Disputed);
    assert_eq!(to_review_in(&ledger, "2026-11"), 1);
}

#[test]
fn counts_the_period_in_view_only() {
    let mut ledger = TestLedger::new();
    let account = ledger.account("Current", Currency::GBP);
    for day in [
        "2026-10-14",
        "2026-10-15",
        "2026-10-31",
        "2026-11-01",
        "2026-11-14",
        "2026-11-15",
        "2026-12-01",
    ] {
        ledger.row(account, day, -100, None);
    }
    assert_eq!(to_review_in(&ledger, "2026-10"), 3);
    assert_eq!(to_review_in(&ledger, "2026-11"), 3);
    assert_eq!(to_review_in(&ledger, "2026-12"), 1);
    assert_eq!(to_review_in(&ledger, "2027-01"), 0);
    // The 15th: `2026-10` is 15 Oct to 14 Nov, `2026-11` from 15 Nov.
    setting::set_month_start(&mut ledger.db, on(15)).unwrap();
    assert_eq!(to_review_in(&ledger, "2026-09"), 1);
    assert_eq!(to_review_in(&ledger, "2026-10"), 4);
    assert_eq!(to_review_in(&ledger, "2026-11"), 2);
}

#[test]
fn is_not_flags() {
    let mut ledger = TestLedger::new();
    let account = ledger.account("Current", Currency::GBP);
    let flagged = |ledger: &TestLedger, a: TransactionId, b: TransactionId| {
        ledger
            .db
            .conn()
            .execute(
                "INSERT INTO duplicate_candidate (transaction_a, transaction_b, reason) \
                 VALUES (?1, ?2, 'manual_entry')",
                rusqlite::params![a, b],
            )
            .unwrap();
    };
    // A flagged pair of categorised rows: nothing to review.
    let a = ledger.row(account, "2026-11-03", -1_000, Some("food"));
    let b = ledger.row(account, "2026-11-03", -1_000, Some("food"));
    flagged(&ledger, a, b);
    assert_eq!(to_review_in(&ledger, "2026-11"), 0);
    // Flagging uncategorised rows doesn't change their count.
    let c = ledger.row(account, "2026-11-05", -2_000, None);
    let d = ledger.row(account, "2026-11-05", -2_000, None);
    assert_eq!(to_review_in(&ledger, "2026-11"), 2);
    flagged(&ledger, c, d);
    assert_eq!(to_review_in(&ledger, "2026-11"), 2);
}

#[test]
fn is_not_inbox_suggestions() {
    let mut ledger = TestLedger::new();
    let account = ledger.account("Current", Currency::GBP);
    let uncategorised = ledger.row(account, "2026-11-03", -1_000, None);
    let categorised = ledger.row(account, "2026-11-04", -1_000, Some("food"));
    assert_eq!(to_review_in(&ledger, "2026-11"), 1);
    let client = ClientName::new("claude-code").unwrap();
    for (row, category) in [(uncategorised, "food"), (categorised, "shopping")] {
        inbox::insert_suggestion(
            &mut ledger.db,
            &client,
            &NewSuggestion {
                kind: SuggestionKind::Categorization,
                payload: serde_json::json!({"items": [{"transaction_id": row, "category": category}]}),
                rationale: None,
            },
        )
        .unwrap();
    }
    assert_eq!(inbox::counts(&ledger.db).unwrap().pending, 2);
    assert_eq!(to_review_in(&ledger, "2026-11"), 1);
}

#[test]
fn differs_from_needs_category_on_a_split_with_an_uncategorised_line() {
    // The v0.1 Uncategorised chip and the import summary
    // (`CategoryFacts::needs_category`) count a split with a line left
    // without a category; N leaves every split out.
    let mut ledger = TestLedger::new();
    let account = ledger.account("Current", Currency::GBP);
    let row = ledger.row(account, "2026-11-03", -1_000, None);
    ledger.split(row, &[(-600, None), (-400, Some("food"))]);
    let facts = assign::facts_in(ledger.db.conn(), row).unwrap().unwrap();
    assert!(facts.needs_category());
    assert_eq!(to_review_in(&ledger, "2026-11"), 0);
}

#[test]
fn both_currencies_count() {
    let mut ledger = TestLedger::new();
    let pounds = ledger.account("Current", Currency::GBP);
    let euros = ledger.account("Euro", Currency::EUR);
    ledger.row(pounds, "2026-11-03", -1_000, None);
    ledger.row(euros, "2026-11-04", -1_000, None);
    ledger.row(euros, "2026-11-05", 3_000, None);
    assert_eq!(to_review_in(&ledger, "2026-11"), 3);
}

// The combined reads -------------------------------------------------------------

fn sample() -> TestLedger {
    let mut ledger = TestLedger::new();
    let current = ledger.account("Current", Currency::GBP);
    let savings = ledger.account("Savings", Currency::GBP);
    ledger.row(current, "2026-09-20", -2_000, Some("food"));
    ledger.row(current, "2026-10-02", -1_500, None);
    ledger.row(current, "2026-10-28", 250_000, Some("income.salary"));
    let out = ledger.row(current, "2026-11-01", -5_000, None);
    let into = ledger.row(savings, "2026-11-01", 5_000, None);
    ledger.transfer(out, into);
    let split = ledger.row(current, "2026-11-03", -1_000, None);
    ledger.split(split, &[(-600, None), (-400, Some("food"))]);
    ledger.row(current, "2026-11-05", -750, None);
    set_budget(&mut ledger, "food", None, 30_000);
    ledger
}

#[test]
fn the_home_read_agrees_with_its_parts() {
    let ledger = sample();
    let reader = ledger.reader();
    for (month, today) in [("2026-11", "2026-11-18"), ("2026-10", "2026-11-18")] {
        let query = query(month, today);
        let read = home_overview(&reader, &query).unwrap();
        assert_eq!(read.overview, overview(&reader, &query).unwrap());
        assert_eq!(read.home.period, read.overview.selected.period);
        assert_eq!(read.home.period, period(month));
        assert_eq!(read.home.targets, targets(&reader, period(month)).unwrap());
        assert_eq!(
            read.home.to_review,
            to_review(&reader, period(month)).unwrap()
        );
    }
    let november = home_overview(&reader, &query("2026-11", "2026-11-18")).unwrap();
    assert_eq!(november.home.state, Some(HomeState::MidMonth));
    assert_eq!(november.home.to_review, 1);
    let october = home_overview(&reader, &query("2026-10", "2026-11-18")).unwrap();
    assert_eq!(october.home.state, Some(HomeState::MonthClose));
    assert_eq!(october.home.to_review, 1);
}

#[test]
fn the_opening_home_read_is_for_the_landing_month() {
    let ledger = sample();
    let reader = ledger.reader();
    // December has no rows yet: the screen lands on November.
    let query = query("2026-12", "2026-12-03");
    let read = opening_home_overview(&reader, &query).unwrap();
    assert_eq!(read.overview, opening_overview(&reader, &query).unwrap());
    let landed = landing_month(&reader, None, query.today).unwrap();
    assert_eq!(landed, period("2026-11"));
    assert_eq!(read.home.period, landed);
    assert_eq!(read.home.state, Some(HomeState::MonthClose));
    assert_eq!(read.home.to_review, 1);
    assert_eq!(read.home.targets, targets(&reader, landed).unwrap());
}

#[test]
fn a_cancelled_home_read_says_so() {
    let ledger = sample();
    let cancel = Cancel::new();
    cancel.cancel();
    let query = query("2026-11", "2026-11-18");
    assert!(matches!(
        home_overview_cancellable(&ledger.reader(), &query, &cancel),
        Err(Error::Cancelled(_))
    ));
    assert!(matches!(
        opening_home_overview_cancellable(&ledger.reader(), &query, &cancel),
        Err(Error::Cancelled(_))
    ));
}

/// Every row of every table, as text, by table name.
fn snapshot(db: &Database) -> Vec<(String, Vec<String>)> {
    let conn = db.conn();
    let tables: Vec<String> = conn
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    tables
        .into_iter()
        .map(|table| {
            let mut statement = conn
                .prepare(&format!("SELECT * FROM \"{table}\" ORDER BY rowid"))
                .or_else(|_| conn.prepare(&format!("SELECT * FROM \"{table}\"")))
                .unwrap();
            let columns = statement.column_count();
            let rows = statement
                .query_map([], |row| {
                    let values: Vec<String> = (0..columns)
                        .map(|i| format!("{:?}", row.get_ref(i).unwrap()))
                        .collect();
                    Ok(values.join("|"))
                })
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap();
            (table, rows)
        })
        .collect()
}

#[test]
fn the_read_writes_nothing() {
    let ledger = sample();
    let reader = ledger.reader();
    let query_only: bool = reader
        .conn()
        .query_row("PRAGMA query_only", [], |row| row.get(0))
        .unwrap();
    assert!(query_only, "the reader is read-only");
    assert!(reader.conn().execute("DELETE FROM budget", []).is_err());

    let before = snapshot(&ledger.db);
    assert!(before.iter().any(|(table, _)| table == "transaction"));
    let query = query("2026-11", "2026-11-18");
    targets(&reader, period("2026-11")).unwrap();
    assert_eq!(snapshot(&ledger.db), before, "targets");
    to_review(&reader, period("2026-11")).unwrap();
    assert_eq!(snapshot(&ledger.db), before, "to_review");
    home_overview(&reader, &query).unwrap();
    assert_eq!(snapshot(&ledger.db), before, "home_overview");
    opening_home_overview(&reader, &query).unwrap();
    assert_eq!(snapshot(&ledger.db), before, "opening_home_overview");
}

// The review count -------------------------------------------------------------

fn review(ledger: &TestLedger, month: &str) -> ReviewCount {
    review_count(&ledger.reader(), period(month)).unwrap()
}

/// A pending suggestion from an AI client.
fn ai(ledger: &mut TestLedger, kind: SuggestionKind, payload: serde_json::Value) -> SuggestionId {
    inbox::file_suggestion(
        &mut ledger.db,
        &ClientName::new("claude-code").unwrap(),
        &NewSuggestion {
            kind,
            payload,
            rationale: None,
        },
    )
    .unwrap()
    .id
}

fn categorisation(row: TransactionId, category: &str) -> serde_json::Value {
    serde_json::json!({"items": [{"transaction_id": row, "category": category}]})
}

/// An AI client's pending suggestion to give `row` `category`.
fn ai_category(ledger: &mut TestLedger, row: TransactionId, category: &str) -> SuggestionId {
    ai(
        ledger,
        SuggestionKind::Categorization,
        categorisation(row, category),
    )
}

/// The same, filed by Orre itself.
fn own_category(ledger: &TestLedger, row: TransactionId, category: &str) -> SuggestionId {
    own(
        ledger,
        SuggestionKind::Categorization,
        categorisation(row, category),
    )
}

/// A pending suggestion filed by Orre itself.
fn own(ledger: &TestLedger, kind: SuggestionKind, payload: serde_json::Value) -> SuggestionId {
    let payload = Payload::parse(kind, &payload).unwrap();
    inbox::file_in(ledger.db.conn(), inbox::ORRE_SOURCE, &payload, None)
        .unwrap()
        .id
}

/// A manual row and an imported one alike on `day`, recorded as an open
/// pair by a scan: (the pair, the manual row, the imported row).
fn pair(
    ledger: &mut TestLedger,
    account: AccountId,
    day: &str,
    minor: i64,
    categories: (Option<&str>, Option<&str>),
) -> (DuplicateCandidateId, TransactionId, TransactionId) {
    let manual = ledger.row(account, day, minor, categories.0);
    ledger.start_importing();
    let imported = ledger.row(account, day, minor, categories.1);
    ledger.stop_importing();
    let found = duplicate::scan(&mut ledger.db, None, DuplicateWindow::default()).unwrap();
    assert_eq!(found.len(), 1);
    (found[0].id, manual, imported)
}

/// A categorised purchase claimed back.
fn claim(ledger: &mut TestLedger, account: AccountId, day: &str, minor: i64) -> TransactionId {
    let row = ledger.row_at(
        account,
        day,
        minor,
        Some("shopping"),
        Some("Trainline"),
        "TRAIN",
    );
    ledger.claim_back(row);
    row
}

/// Money in from an employer: never the refund of a claim (another
/// merchant), so `link::suggest` matches it to claims.
fn payment(
    ledger: &mut TestLedger,
    account: AccountId,
    day: &str,
    minor: i64,
    category: Option<&str>,
) -> TransactionId {
    ledger.row_at(
        account,
        day,
        minor,
        category,
        Some("Acme Ltd"),
        "ACME EXPENSES",
    )
}

fn sum(count: ReviewCount) -> usize {
    count.suggestions
        + count.uncategorised
        + count.duplicates
        + count.balance_checks
        + count.reimbursement_matches
}

/// One of each kind in November, no row counted twice: an AI client's
/// category for an uncategorised row (a suggestion, not a row), a plain
/// uncategorised row, an open pair of categorised rows, a failing balance
/// check, and a payment suggested against a claim (a match, and a row).
fn busy() -> TestLedger {
    let mut ledger = TestLedger::new();
    let current = ledger.account("Current", Currency::GBP);
    let savings = ledger.account("Savings", Currency::GBP);
    let suggested = ledger.row(current, "2026-11-02", -1_250, None);
    ai_category(&mut ledger, suggested, "food");
    ledger.row(current, "2026-11-05", -750, None);
    pair(
        &mut ledger,
        current,
        "2026-11-08",
        -2_345,
        (Some("food"), Some("food")),
    );
    ledger.balance(savings, "2026-11-01", 0);
    ledger.balance(savings, "2026-11-20", 1);
    claim(&mut ledger, current, "2026-11-10", -3_860);
    payment(&mut ledger, current, "2026-11-12", 3_860, None);
    link::suggest(&mut ledger.db).unwrap();
    ledger
}

#[test]
fn review_count_is_zero_for_empty_books() {
    let mut ledger = TestLedger::new();
    assert_eq!(review(&ledger, "2026-11"), ReviewCount::default());
    ledger.account("Current", Currency::GBP);
    let count = review(&ledger, "2026-11");
    assert_eq!(count, ReviewCount::default());
    assert_eq!(count.total(), 0);
}

#[test]
fn each_kind_alone_adds_its_own_count() {
    let none = ReviewCount::default();

    let mut ledger = TestLedger::new();
    let account = ledger.account("Current", Currency::GBP);
    let row = ledger.row(account, "2026-11-02", -1_000, Some("food"));
    ai_category(&mut ledger, row, "shopping");
    let count = review(&ledger, "2026-11");
    assert_eq!(
        count,
        ReviewCount {
            suggestions: 1,
            ..none
        }
    );
    assert_eq!(count.total(), 1);

    let mut ledger = TestLedger::new();
    let account = ledger.account("Current", Currency::GBP);
    ledger.row(account, "2026-11-02", -1_000, None);
    let count = review(&ledger, "2026-11");
    assert_eq!(
        count,
        ReviewCount {
            uncategorised: 1,
            ..none
        }
    );
    assert_eq!(count.total(), 1);

    let mut ledger = TestLedger::new();
    let account = ledger.account("Current", Currency::GBP);
    pair(
        &mut ledger,
        account,
        "2026-11-02",
        -1_000,
        (Some("food"), Some("food")),
    );
    let count = review(&ledger, "2026-11");
    assert_eq!(
        count,
        ReviewCount {
            duplicates: 1,
            ..none
        }
    );
    assert_eq!(count.total(), 1);

    let mut ledger = TestLedger::new();
    let account = ledger.account("Current", Currency::GBP);
    ledger.balance(account, "2026-11-01", 0);
    ledger.balance(account, "2026-11-20", 1);
    let count = review(&ledger, "2026-11");
    assert_eq!(
        count,
        ReviewCount {
            balance_checks: 1,
            ..none
        }
    );
    assert_eq!(count.total(), 1);

    let mut ledger = TestLedger::new();
    let account = ledger.account("Current", Currency::GBP);
    claim(&mut ledger, account, "2026-11-02", -3_860);
    payment(&mut ledger, account, "2026-11-09", 3_860, Some("income"));
    link::suggest(&mut ledger.db).unwrap();
    let count = review(&ledger, "2026-11");
    assert_eq!(
        count,
        ReviewCount {
            reimbursement_matches: 1,
            ..none
        }
    );
    assert_eq!(count.total(), 1);
}

#[test]
fn all_five_together_add_up() {
    let ledger = busy();
    let count = review(&ledger, "2026-11");
    assert_eq!(
        count,
        ReviewCount {
            suggestions: 1,
            uncategorised: 2,
            duplicates: 1,
            balance_checks: 1,
            reimbursement_matches: 1,
        }
    );
    assert_eq!(count.total(), 6);
    assert_eq!(count.total(), sum(count));
}

#[test]
fn only_pending_suggestions_from_ai_clients_count() {
    let mut ledger = TestLedger::new();
    let account = ledger.account("Current", Currency::GBP);
    let a = ledger.row(account, "2026-11-02", -1_000, Some("food"));
    let b = ledger.row(account, "2026-11-03", -2_000, Some("food"));
    own_category(&ledger, a, "food.groceries");
    assert_eq!(review(&ledger, "2026-11"), ReviewCount::default());

    let first = ai_category(&mut ledger, a, "shopping");
    let second = ai_category(&mut ledger, b, "shopping");
    assert_eq!(review(&ledger, "2026-11").total(), 2);
    inbox::approve(&mut ledger.db, first, ApproveOptions::default()).unwrap();
    assert_eq!(review(&ledger, "2026-11").total(), 1);
    inbox::reject(&mut ledger.db, second, None).unwrap();
    assert_eq!(review(&ledger, "2026-11").total(), 0);
    // Undoing the approval leaves it approved.
    inbox::undo_approval(&mut ledger.db, first).unwrap();
    assert_eq!(review(&ledger, "2026-11"), ReviewCount::default());
}

#[test]
fn closed_pairs_add_nothing_and_a_reopened_one_adds_one() {
    let mut ledger = TestLedger::new();
    let account = ledger.account("Current", Currency::GBP);
    let both = (Some("food"), Some("food"));
    let (merged, ..) = pair(&mut ledger, account, "2026-11-03", -1_000, both);
    let (dismissed, ..) = pair(&mut ledger, account, "2026-11-10", -2_000, both);
    assert_eq!(review(&ledger, "2026-11").duplicates, 2);
    let preview = duplicate::merge_preview(&ledger.db, &[MergeRequest::new(merged)]).unwrap();
    duplicate::merge(&mut ledger.db, &preview).unwrap();
    assert_eq!(review(&ledger, "2026-11").duplicates, 1);
    duplicate::dismiss(&mut ledger.db, dismissed).unwrap();
    assert_eq!(review(&ledger, "2026-11"), ReviewCount::default());
    duplicate::reopen(&mut ledger.db, dismissed).unwrap();
    assert_eq!(
        review(&ledger, "2026-11"),
        ReviewCount {
            duplicates: 1,
            ..ReviewCount::default()
        }
    );
}

#[test]
fn passing_checks_add_nothing_and_two_failing_add_two() {
    let mut ledger = TestLedger::new();
    let account = ledger.account("Current", Currency::GBP);
    ledger.row(account, "2026-11-02", -100, Some("food"));
    ledger.balance(account, "2026-11-01", 0);
    ledger.balance(account, "2026-11-03", -100);
    assert_eq!(review(&ledger, "2026-11"), ReviewCount::default());
    ledger.balance(account, "2026-11-10", 5_000);
    ledger.balance(account, "2026-11-12", 7_000);
    let count = review(&ledger, "2026-11");
    assert_eq!(
        count,
        ReviewCount {
            balance_checks: 2,
            ..ReviewCount::default()
        }
    );
    assert_eq!(count.balance_checks, checks::failing(&ledger.db).unwrap());
}

#[test]
fn owed_counts_one_per_suggested_payment() {
    let mut ledger = TestLedger::new();
    let account = ledger.account("Current", Currency::GBP);
    // An outstanding claim, and someone who owes: nothing to match.
    claim(&mut ledger, account, "2026-11-01", -999);
    let shared = ledger.row(account, "2026-11-02", -2_000, Some("food"));
    ledger.share(shared, -1_000);
    link::suggest(&mut ledger.db).unwrap();
    let queue = link::owed::queue(&ledger.db).unwrap();
    assert_eq!((queue.claims.len(), queue.people.len()), (1, 1));
    assert_eq!(review(&ledger, "2026-11"), ReviewCount::default());

    // One payment suggested against two claims.
    claim(&mut ledger, account, "2026-11-03", -3_860);
    claim(&mut ledger, account, "2026-11-04", -11_200);
    payment(&mut ledger, account, "2026-11-09", 15_060, Some("income"));
    link::suggest(&mut ledger.db).unwrap();
    let queue = link::owed::queue(&ledger.db).unwrap();
    assert_eq!(queue.matches.len(), 1);
    assert_eq!(queue.matches[0].links.len(), 2);
    assert_eq!(
        review(&ledger, "2026-11"),
        ReviewCount {
            reimbursement_matches: 1,
            ..ReviewCount::default()
        }
    );
}

#[test]
fn the_rows_part_is_the_periods_rows_to_review() {
    let mut ledger = TestLedger::new();
    let current = ledger.account("Current", Currency::GBP);
    let savings = ledger.account("Savings", Currency::GBP);
    let split = ledger.row(current, "2026-11-03", -1_000, None);
    ledger.split(split, &[(-600, None), (-400, None)]);
    let out = ledger.row(current, "2026-11-04", -5_000, None);
    let into = ledger.row(savings, "2026-11-04", 5_000, None);
    ledger.transfer(out, into);
    let purchase = ledger.row(current, "2026-11-05", -4_000, Some("shopping"));
    let inflow = ledger.row(current, "2026-11-10", 4_000, None);
    ledger.refund(inflow, purchase, 4_000);
    for day in ["2026-10-20", "2026-11-20", "2026-12-01"] {
        ledger.row(current, day, -300, None);
    }
    assert_eq!(review(&ledger, "2026-11").uncategorised, 1);
    let months = ["2026-10", "2026-11", "2026-12", "2027-01"];
    for month in months {
        assert_eq!(
            review(&ledger, month).uncategorised,
            to_review_in(&ledger, month)
        );
    }
    setting::set_month_start(&mut ledger.db, on(15)).unwrap();
    for month in months {
        assert_eq!(
            review(&ledger, month).uncategorised,
            to_review_in(&ledger, month)
        );
    }
}

#[test]
fn the_other_kinds_cover_all_time() {
    let mut ledger = TestLedger::new();
    let current = ledger.account("Current", Currency::GBP);
    let savings = ledger.account("Savings", Currency::GBP);
    let old = ledger.row(current, "2026-08-02", -1_000, Some("food"));
    ai_category(&mut ledger, old, "shopping");
    pair(
        &mut ledger,
        current,
        "2026-08-08",
        -2_345,
        (Some("food"), Some("food")),
    );
    ledger.balance(savings, "2026-08-01", 0);
    ledger.balance(savings, "2026-08-20", 1);
    claim(&mut ledger, current, "2026-08-10", -3_860);
    payment(&mut ledger, current, "2026-08-12", 3_860, Some("income"));
    link::suggest(&mut ledger.db).unwrap();
    let all_time = ReviewCount {
        suggestions: 1,
        duplicates: 1,
        balance_checks: 1,
        reimbursement_matches: 1,
        ..ReviewCount::default()
    };
    for month in ["2026-07", "2026-08", "2026-11", "2027-01"] {
        assert_eq!(review(&ledger, month), all_time, "{month}");
    }
}

#[test]
fn to_review_and_home_stay_rows_only() {
    let ledger = busy();
    let reader = ledger.reader();
    // The row with an AI category is still one of Home's Uncategorised.
    assert_eq!(to_review_in(&ledger, "2026-11"), 3);
    let count = review_count(&reader, period("2026-11")).unwrap();
    assert_eq!(count.uncategorised, 2);

    let read = home_overview(&reader, &query("2026-11", "2026-11-18")).unwrap();
    assert_eq!(read.home.to_review, 3);
    assert_eq!(read.home.review, count);
    let read = home_overview(&reader, &query("2026-10", "2026-11-18")).unwrap();
    assert_eq!(read.home.to_review, 0);
    assert_eq!(
        read.home.review,
        review_count(&reader, period("2026-10")).unwrap()
    );
    // December has no rows yet: the opening read lands on November.
    let read = opening_home_overview(&reader, &query("2026-12", "2026-12-03")).unwrap();
    assert_eq!(read.home.period, period("2026-11"));
    assert_eq!(read.home.to_review, 3);
    assert_eq!(read.home.review, count);
}

/// Every schema object, as stored.
fn schema(db: &Database) -> Vec<Vec<String>> {
    db.conn()
        .prepare("SELECT type, name, tbl_name, coalesce(sql, '') FROM sqlite_master ORDER BY name")
        .unwrap()
        .query_map([], |row| (0..4).map(|i| row.get(i)).collect())
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

#[test]
fn the_review_count_writes_nothing() {
    let ledger = busy();
    let reader = ledger.reader();
    let before = (snapshot(&ledger.db), schema(&ledger.db));
    assert!(
        before
            .0
            .iter()
            .any(|(table, rows)| table == "suggestion" && !rows.is_empty())
    );
    let query = query("2026-11", "2026-11-18");
    review_count(&reader, period("2026-11")).unwrap();
    assert_eq!(
        (snapshot(&ledger.db), schema(&ledger.db)),
        before,
        "review_count"
    );
    home_overview(&reader, &query).unwrap();
    assert_eq!(
        (snapshot(&ledger.db), schema(&ledger.db)),
        before,
        "home_overview"
    );
    opening_home_overview(&reader, &query).unwrap();
    assert_eq!(
        (snapshot(&ledger.db), schema(&ledger.db)),
        before,
        "opening_home_overview"
    );
}

// The review count: one item, counted once ----------------------------------------

#[test]
fn a_row_in_an_open_pair_is_counted_once() {
    let mut ledger = TestLedger::new();
    let account = ledger.account("Current", Currency::GBP);
    let (both, ..) = pair(&mut ledger, account, "2026-11-03", -1_000, (None, None));
    let pair_only = ReviewCount {
        duplicates: 1,
        ..ReviewCount::default()
    };
    assert_eq!(review(&ledger, "2026-11"), pair_only);
    // Either side.
    pair(
        &mut ledger,
        account,
        "2026-11-10",
        -2_000,
        (None, Some("food")),
    );
    pair(
        &mut ledger,
        account,
        "2026-11-17",
        -3_000,
        (Some("food"), None),
    );
    assert_eq!(
        review(&ledger, "2026-11"),
        ReviewCount {
            duplicates: 3,
            ..ReviewCount::default()
        }
    );
    assert_eq!(to_review_in(&ledger, "2026-11"), 4);
    // Dismissed, the two rows are rows to review again.
    duplicate::dismiss(&mut ledger.db, both).unwrap();
    assert_eq!(
        review(&ledger, "2026-11"),
        ReviewCount {
            uncategorised: 2,
            duplicates: 2,
            ..ReviewCount::default()
        }
    );
}

#[test]
fn a_row_with_a_pending_ai_category_is_counted_once() {
    let mut ledger = TestLedger::new();
    let current = ledger.account("Current", Currency::GBP);
    let row = ledger.row(current, "2026-11-03", -1_000, None);
    ai_category(&mut ledger, row, "food");
    assert_eq!(
        review(&ledger, "2026-11"),
        ReviewCount {
            suggestions: 1,
            ..ReviewCount::default()
        }
    );
    assert_eq!(to_review_in(&ledger, "2026-11"), 1);

    // A name or a rule leaves the rows it matches counted.
    ledger.row(current, "2026-11-05", -5_000, None);
    ai(
        &mut ledger,
        SuggestionKind::MerchantAlias,
        serde_json::json!({"pattern": "TEST ROW", "display_name": "Test"}),
    );
    ai(
        &mut ledger,
        SuggestionKind::Rule,
        serde_json::json!({"match_field": "description", "match_kind": "contains",
                           "pattern": "TEST", "actions": [{"kind": "set_category", "value": "food"}]}),
    );
    assert_eq!(
        review(&ledger, "2026-11"),
        ReviewCount {
            suggestions: 3,
            uncategorised: 1,
            ..ReviewCount::default()
        }
    );
}

fn transfer_pair(out: TransactionId, into: TransactionId) -> serde_json::Value {
    serde_json::json!({"outflow_id": out, "inflow_id": into})
}

fn refund_link(inflow: TransactionId, purchase: TransactionId, kind: &str) -> serde_json::Value {
    serde_json::json!({"refund_id": inflow, "purchase_id": purchase, "link_kind": kind})
}

#[test]
fn a_pending_ai_transfer_covers_both_legs() {
    let mut ledger = TestLedger::new();
    let current = ledger.account("Current", Currency::GBP);
    let savings = ledger.account("Savings", Currency::GBP);
    let out = ledger.row(current, "2026-11-05", -5_000, None);
    let into = ledger.row(savings, "2026-11-05", 5_000, None);
    ledger.row(current, "2026-11-20", -50, None);
    assert_eq!(review(&ledger, "2026-11").uncategorised, 3);
    let id = ai(
        &mut ledger,
        SuggestionKind::TransferPair,
        transfer_pair(out, into),
    );
    let pending = review(&ledger, "2026-11");
    assert_eq!(
        pending,
        ReviewCount {
            suggestions: 1,
            uncategorised: 1,
            ..ReviewCount::default()
        }
    );
    // Approving it confirms the transfer: only the suggestion goes.
    inbox::approve(&mut ledger.db, id, ApproveOptions::default()).unwrap();
    assert_eq!(
        review(&ledger, "2026-11"),
        ReviewCount {
            suggestions: 0,
            ..pending
        }
    );
    assert_eq!(to_review_in(&ledger, "2026-11"), 1);
}

#[test]
fn a_pending_ai_refund_covers_its_money_in_only() {
    let mut ledger = TestLedger::new();
    let account = ledger.account("Current", Currency::GBP);
    // The purchase in October, the refund in November: each month shows
    // which row is covered.
    let purchase = ledger.row(account, "2026-10-28", -4_000, None);
    let inflow = ledger.row(account, "2026-11-10", 4_000, None);
    // A partial refund: less than the money in.
    let mut payload = refund_link(inflow, purchase, "refund");
    payload["amount_minor"] = 1_500.into();
    let id = ai(&mut ledger, SuggestionKind::RefundLink, payload);
    let pending = review(&ledger, "2026-11");
    assert_eq!(
        pending,
        ReviewCount {
            suggestions: 1,
            ..ReviewCount::default()
        }
    );
    assert_eq!(review(&ledger, "2026-10").uncategorised, 1);
    inbox::approve(&mut ledger.db, id, ApproveOptions::default()).unwrap();
    assert_eq!(review(&ledger, "2026-11"), ReviewCount::default());
    assert_eq!(to_review_in(&ledger, "2026-11"), 0);
    assert_eq!(review(&ledger, "2026-10").uncategorised, 1);
}

#[test]
fn a_pending_ai_reimbursement_leaves_its_money_in_counted() {
    let mut ledger = TestLedger::new();
    let account = ledger.account("Current", Currency::GBP);
    let claimed = claim(&mut ledger, account, "2026-11-03", -2_000);
    let inflow = payment(&mut ledger, account, "2026-11-10", 2_000, None);
    let id = ai(
        &mut ledger,
        SuggestionKind::RefundLink,
        refund_link(inflow, claimed, "reimbursement"),
    );
    let pending = review(&ledger, "2026-11");
    assert_eq!(
        pending,
        ReviewCount {
            suggestions: 1,
            uncategorised: 1,
            ..ReviewCount::default()
        }
    );
    // Approved, a reimbursement leaves its money in to review.
    inbox::approve(&mut ledger.db, id, ApproveOptions::default()).unwrap();
    assert_eq!(
        review(&ledger, "2026-11"),
        ReviewCount {
            suggestions: 0,
            ..pending
        }
    );
    assert_eq!(to_review_in(&ledger, "2026-11"), 1);
}

#[test]
fn own_or_decided_transfers_and_refunds_leave_rows_counted() {
    let mut ledger = TestLedger::new();
    let current = ledger.account("Current", Currency::GBP);
    let savings = ledger.account("Savings", Currency::GBP);
    // Each case: two transfer legs, and a purchase with its refund.
    let rows = |ledger: &mut TestLedger, day: &str, minor: i64| {
        let pair = transfer_pair(
            ledger.row(current, day, -minor, None),
            ledger.row(savings, day, minor, None),
        );
        let purchase = ledger.row(current, day, -minor - 1, None);
        let refund = refund_link(
            ledger.row(current, day, minor + 1, None),
            purchase,
            "refund",
        );
        (pair, refund)
    };
    // Orre's own.
    let (pair, refund) = rows(&mut ledger, "2026-11-02", 1_000);
    own(&ledger, SuggestionKind::TransferPair, pair);
    own(&ledger, SuggestionKind::RefundLink, refund);
    // Rejected.
    let (pair, refund) = rows(&mut ledger, "2026-11-03", 2_000);
    for (kind, payload) in [
        (SuggestionKind::TransferPair, pair),
        (SuggestionKind::RefundLink, refund),
    ] {
        let id = ai(&mut ledger, kind, payload);
        inbox::reject(&mut ledger.db, id, None).unwrap();
    }
    // Approved, then undone: the rows are back, the suggestions approved.
    let (pair, refund) = rows(&mut ledger, "2026-11-04", 3_000);
    for (kind, payload) in [
        (SuggestionKind::TransferPair, pair),
        (SuggestionKind::RefundLink, refund),
    ] {
        let id = ai(&mut ledger, kind, payload);
        inbox::approve(&mut ledger.db, id, ApproveOptions::default()).unwrap();
        inbox::undo_approval(&mut ledger.db, id).unwrap();
    }
    assert_eq!(
        review(&ledger, "2026-11"),
        ReviewCount {
            uncategorised: 12,
            ..ReviewCount::default()
        }
    );
}

/// A pending suggestion from an AI client, stored as given, past filing's
/// checks: what a file Orre didn't write can hold.
fn stored(ledger: &TestLedger, kind: SuggestionKind, payload_json: &str) {
    ledger
        .db
        .conn()
        .execute(
            "INSERT INTO suggestion (kind, payload_json, source_client) \
             VALUES (?1, ?2, 'claude-code')",
            rusqlite::params![kind.as_str(), payload_json],
        )
        .unwrap();
}

#[test]
fn a_malformed_ai_category_leaves_the_row_counted() {
    let mut ledger = TestLedger::new();
    let account = ledger.account("Current", Currency::GBP);
    let row = ledger.row(account, "2026-11-03", -1_000, None);
    // Valid JSON (the schema checks that), but no category.
    stored(
        &ledger,
        SuggestionKind::Categorization,
        &format!(r#"{{"items": [{{"transaction_id": {row}}}]}}"#),
    );
    assert_eq!(
        review(&ledger, "2026-11"),
        ReviewCount {
            suggestions: 1,
            uncategorised: 1,
            ..ReviewCount::default()
        }
    );
}

#[test]
fn an_oversize_ai_payload_leaves_its_rows_counted() {
    let mut ledger = TestLedger::new();
    let current = ledger.account("Current", Currency::GBP);
    let savings = ledger.account("Savings", Currency::GBP);
    let row = ledger.row(current, "2026-11-03", -1_000, None);
    let out = ledger.row(current, "2026-11-05", -5_000, None);
    let into = ledger.row(savings, "2026-11-05", 5_000, None);
    // Payloads that would parse, padded past the cap with whitespace.
    let padded = |json: serde_json::Value| {
        format!("{json}{}", " ".repeat(crate::change_log::MAX_VALUE_BYTES))
    };
    stored(
        &ledger,
        SuggestionKind::Categorization,
        &padded(categorisation(row, "food")),
    );
    stored(
        &ledger,
        SuggestionKind::TransferPair,
        &padded(transfer_pair(out, into)),
    );
    assert_eq!(
        review(&ledger, "2026-11"),
        ReviewCount {
            suggestions: 2,
            uncategorised: 3,
            ..ReviewCount::default()
        }
    );
}

#[test]
fn one_categorisation_of_several_rows_is_one_suggestion() {
    let mut ledger = TestLedger::new();
    let account = ledger.account("Current", Currency::GBP);
    let rows: Vec<TransactionId> = [-1_000, -2_000, -3_000]
        .into_iter()
        .map(|minor| ledger.row(account, "2026-11-03", minor, None))
        .collect();
    ledger.row(account, "2026-11-20", -50, None);
    ai(
        &mut ledger,
        SuggestionKind::Categorization,
        serde_json::json!({"items": rows
            .iter()
            .map(|row| serde_json::json!({"transaction_id": row, "category": "food"}))
            .collect::<Vec<_>>()}),
    );
    assert_eq!(
        review(&ledger, "2026-11"),
        ReviewCount {
            suggestions: 1,
            uncategorised: 1,
            ..ReviewCount::default()
        }
    );
}

#[test]
fn orres_own_category_leaves_the_row_counted() {
    let mut ledger = TestLedger::new();
    let account = ledger.account("Current", Currency::GBP);
    let row = ledger.row(account, "2026-11-03", -1_000, None);
    own_category(&ledger, row, "food");
    assert_eq!(
        review(&ledger, "2026-11"),
        ReviewCount {
            uncategorised: 1,
            ..ReviewCount::default()
        }
    );
}

#[test]
fn a_decided_ai_category_leaves_the_row_counted() {
    let mut ledger = TestLedger::new();
    let account = ledger.account("Current", Currency::GBP);
    let rejected = ledger.row(account, "2026-11-03", -1_000, None);
    let id = ai_category(&mut ledger, rejected, "food");
    inbox::reject(&mut ledger.db, id, None).unwrap();
    let approved = ledger.row(account, "2026-11-04", -2_000, None);
    let id = ai_category(&mut ledger, approved, "food");
    inbox::approve(&mut ledger.db, id, ApproveOptions::default()).unwrap();
    assert_eq!(
        review(&ledger, "2026-11"),
        ReviewCount {
            uncategorised: 1,
            ..ReviewCount::default()
        }
    );
    // Undone, the approved one is uncategorised again.
    inbox::undo_approval(&mut ledger.db, id).unwrap();
    assert_eq!(
        review(&ledger, "2026-11"),
        ReviewCount {
            uncategorised: 2,
            ..ReviewCount::default()
        }
    );
}

#[test]
fn a_row_in_a_pair_with_an_ai_category_is_left_out_once() {
    let mut ledger = TestLedger::new();
    let account = ledger.account("Current", Currency::GBP);
    let (_, manual, _) = pair(&mut ledger, account, "2026-11-03", -1_000, (None, None));
    ai_category(&mut ledger, manual, "food");
    ledger.row(account, "2026-11-20", -50, None);
    assert_eq!(
        review(&ledger, "2026-11"),
        ReviewCount {
            suggestions: 1,
            uncategorised: 1,
            duplicates: 1,
            ..ReviewCount::default()
        }
    );
}

#[test]
fn an_owed_payment_counts_as_a_match_and_a_row() {
    let mut ledger = TestLedger::new();
    let account = ledger.account("Current", Currency::GBP);
    claim(&mut ledger, account, "2026-11-02", -3_860);
    payment(&mut ledger, account, "2026-11-09", 3_860, None);
    link::suggest(&mut ledger.db).unwrap();
    let count = review(&ledger, "2026-11");
    assert_eq!(
        count,
        ReviewCount {
            uncategorised: 1,
            reimbursement_matches: 1,
            ..ReviewCount::default()
        }
    );
    assert_eq!(count.total(), 2);
}
