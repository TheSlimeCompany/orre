//! `home_state`: what Home, the month close, adds to the Overview for the
//! period in view (`docs/DESIGN.md` → "Home: the month close"): which
//! state Home is in, each spending category's target, and the "N to
//! review" count. Read only, like the rest of [`super`].
//!
//! # The state
//!
//! [`state`] is one rule over today, the period in view, the user's month
//! start and the earliest transaction date: `None` when the books have no
//! rows at all, then
//!
//! - [`HomeState::MonthClose`] when the period in view has ended (`today`
//!   is after its last day), whether or not it has rows;
//! - [`HomeState::MidMonth`] when it hasn't, and an earlier period has:
//!   the earliest row is before the first day of today's period;
//! - [`HomeState::FirstRun`] otherwise.
//!
//! A future period follows the same rule. "The books have rows" counts
//! every row in `transaction`, excluded ones too.
//!
//! # Targets
//!
//! [`targets`] lists every spending category in tree order (groups and
//! subcategories) with the budget that applies in the month, read as
//! stored: the month's own over the standing one, by the month's name
//! ([`crate::budget`], the rule [`super::budget_status`] uses). A group's
//! target is its own budget; its subcategories' aren't added to it. `None`
//! is no budget; a stored zero is a target of zero.
//!
//! # N to review
//!
//! [`to_review`] counts the rows dated in the period that need a category
//! and can take one: no category, not split, not a leg of a confirmed
//! transfer, not the money in of a confirmed refund, not excluded. A
//! suggested transfer or refund still counts; flags and Inbox suggestions
//! neither add to it nor take from it. Every split is left out, even one
//! with a line still uncategorised: there the count differs on purpose
//! from [`crate::category::assign::CategoryFacts::needs_category`], which
//! the v0.1 Uncategorised chip and the import summary use. Rows count in
//! any currency.
//!
//! # The combined reads
//!
//! [`home_overview`] and [`opening_home_overview`] read the
//! [`Overview`] and its [`Home`] in one read transaction, as
//! [`super::overview::overview`] and [`super::overview::opening_overview`]
//! do; the home's period is the overview's selected month.
//!
//! Nothing here logs transaction text.

use chrono::NaiveDate;
use rusqlite::{Transaction, TransactionBehavior};

use crate::budget;
use crate::cancel::Cancel;
use crate::category::{CategoryKey, CategoryKind, CategoryTree};
use crate::db::Reader;
use crate::money::Money;
use crate::setting;

use super::overview::{self, Overview, OverviewQuery};
use super::period::parse_date;
use super::{DateRange, Error, MonthStart, Period};

/// Which of Home's states the period in view is in (module docs).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HomeState {
    /// The books have rows, but no period has ended yet.
    FirstRun,
    /// The period in view hasn't ended, and an earlier one has.
    MidMonth,
    /// The period in view has ended.
    MonthClose,
}

/// A spending category's target for a month.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CategoryTarget {
    pub category: CategoryKey,
    /// The budget that applies, in its own currency; `None` when there is
    /// none.
    pub target: Option<Money>,
}

/// What Home adds to the Overview for one period.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Home {
    pub period: Period,
    /// `None` when the books have no rows.
    pub state: Option<HomeState>,
    /// Every spending category, in tree order.
    pub targets: Vec<CategoryTarget>,
    /// The rows in the period still to review (module docs).
    pub to_review: usize,
}

/// The Overview and its [`Home`], read together.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HomeOverview {
    pub overview: Overview,
    pub home: Home,
}

/// Home's state for `month` on `today` (module docs); `earliest` is the
/// earliest transaction date, `None` when there are none.
pub fn state(
    today: NaiveDate,
    month: Period,
    earliest: Option<NaiveDate>,
    start: MonthStart,
) -> Option<HomeState> {
    let earliest = earliest?;
    Some(if today > month.last_day(start) {
        HomeState::MonthClose
    } else if earliest < Period::containing(today, start).first_day(start) {
        HomeState::MidMonth
    } else {
        HomeState::FirstRun
    })
}

/// Every spending category's target in `month` (module docs).
pub fn targets(reader: &Reader, month: Period) -> Result<Vec<CategoryTarget>, Error> {
    let tx = Transaction::new_unchecked(reader.conn(), TransactionBehavior::Deferred)?;
    let targets = targets_in_transaction(reader, month)?;
    drop(tx);
    Ok(targets)
}

/// How many rows in `month` are still to review (module docs), the month
/// cut by the user's month start ([`setting::month_start`]).
pub fn to_review(reader: &Reader, month: Period) -> Result<usize, Error> {
    let tx = Transaction::new_unchecked(reader.conn(), TransactionBehavior::Deferred)?;
    let start = setting::month_start(reader)?;
    let count = to_review_in_transaction(reader, month.range(start))?;
    drop(tx);
    Ok(count)
}

/// [`super::overview::overview`] with its [`Home`].
pub fn home_overview(reader: &Reader, query: &OverviewQuery) -> Result<HomeOverview, Error> {
    home_overview_cancellable(reader, query, &Cancel::never())
}

/// [`home_overview`], stopping with [`Error::Cancelled`] soon after
/// `cancel` is cancelled, as [`super::overview::overview_cancellable`].
pub fn home_overview_cancellable(
    reader: &Reader,
    query: &OverviewQuery,
    cancel: &Cancel,
) -> Result<HomeOverview, Error> {
    let tx = Transaction::new_unchecked(reader.conn(), TransactionBehavior::Deferred)?;
    let start = setting::month_start(reader)?;
    let overview = overview::overview_in_transaction(reader, query, start, cancel)?;
    let home = home_in_transaction(reader, &overview, query.today, cancel)?;
    drop(tx);
    Ok(HomeOverview { overview, home })
}

/// [`super::overview::opening_overview`] with its [`Home`]: for the
/// landing month.
pub fn opening_home_overview(
    reader: &Reader,
    query: &OverviewQuery,
) -> Result<HomeOverview, Error> {
    opening_home_overview_cancellable(reader, query, &Cancel::never())
}

/// [`opening_home_overview`], stopping with [`Error::Cancelled`] soon after
/// `cancel` is cancelled, as [`super::overview::opening_overview_cancellable`].
pub fn opening_home_overview_cancellable(
    reader: &Reader,
    query: &OverviewQuery,
    cancel: &Cancel,
) -> Result<HomeOverview, Error> {
    let tx = Transaction::new_unchecked(reader.conn(), TransactionBehavior::Deferred)?;
    let start = setting::month_start(reader)?;
    let month =
        overview::landing_month_in_transaction(reader, query.account, query.today, start, cancel)?;
    let overview = overview::overview_in_transaction(
        reader,
        &OverviewQuery { month, ..*query },
        start,
        cancel,
    )?;
    let home = home_in_transaction(reader, &overview, query.today, cancel)?;
    drop(tx);
    Ok(HomeOverview { overview, home })
}

/// The [`Home`] for `overview`'s selected month, inside a read transaction
/// the caller holds.
fn home_in_transaction(
    reader: &Reader,
    overview: &Overview,
    today: NaiveDate,
    cancel: &Cancel,
) -> Result<Home, Error> {
    cancel.check()?;
    let period = overview.selected.period;
    let earliest: Option<String> =
        reader
            .conn()
            .query_row("SELECT min(date) FROM \"transaction\"", [], |row| {
                row.get(0)
            })?;
    let earliest = earliest.as_deref().map(parse_date).transpose()?;
    let targets = targets_in_transaction(reader, period)?;
    let to_review = to_review_in_transaction(reader, overview.selected.range)?;
    Ok(Home {
        period,
        state: state(today, period, earliest, overview.month_start),
        targets,
        to_review,
    })
}

/// [`targets`], inside a read transaction the caller holds.
fn targets_in_transaction(reader: &Reader, month: Period) -> Result<Vec<CategoryTarget>, Error> {
    let conn = reader.conn();
    let tree = CategoryTree::load(conn)?;
    let applying = budget::applying(conn, month)?;
    Ok(tree
        .iter()
        .filter(|category| category.kind() == CategoryKind::Spending)
        .map(|category| CategoryTarget {
            category: category.key().clone(),
            target: applying
                .iter()
                .find(|stored| stored.category_id == category.id())
                .map(|stored| stored.budget.amount),
        })
        .collect())
}

/// [`to_review`] over the days `range`, inside a read transaction the
/// caller holds.
fn to_review_in_transaction(reader: &Reader, range: DateRange) -> Result<usize, Error> {
    let count: i64 = reader
        .conn()
        .prepare_cached(
            "SELECT count(*) FROM \"transaction\" t \
           LEFT JOIN transfer_group g ON g.id = t.transfer_group_id \
          WHERE t.date BETWEEN ?1 AND ?2 \
            AND t.category_id IS NULL \
            AND t.excluded_reason IS NULL \
            AND coalesce(g.status, '') <> 'confirmed' \
            AND NOT EXISTS (SELECT 1 FROM transaction_split s WHERE s.transaction_id = t.id) \
            AND NOT EXISTS (SELECT 1 FROM transaction_link k \
                             WHERE k.inflow_id = t.id AND k.kind = 'refund' \
                               AND k.status = 'confirmed')",
        )?
        .query_row([range.from().to_string(), range.to().to_string()], |row| {
            row.get(0)
        })?;
    Ok(usize::try_from(count).unwrap_or_default())
}

#[cfg(test)]
mod tests;
