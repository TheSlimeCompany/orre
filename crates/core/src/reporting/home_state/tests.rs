use crate::budget::{self, BudgetGroup, NewBudget};
use crate::category::assign;
use crate::db::Database;
use crate::exclusion::ExclusionReason;
use crate::id::TransactionId;
use crate::inbox::{self, NewSuggestion, SuggestionKind};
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
