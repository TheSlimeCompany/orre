//! `home_state`: what Home, the month close, adds to the Overview for the
//! period in view (`docs/DESIGN.md` → "Home: the month close"): which
//! state Home is in, each spending category's target, the rows still to
//! review, and the "N to review" count. Read only, like the rest of
//! [`super`].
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
//! # Rows to review
//!
//! [`to_review`] counts the rows dated in the period that need a category
//! and can take one: no category, not split, not a leg of a confirmed
//! transfer, not the money in of a confirmed refund, not excluded. A
//! suggested transfer or refund still counts; flags and Inbox suggestions
//! neither add to it nor take from it. Every split is left out, even one
//! with a line still uncategorised: there the count differs on purpose
//! from [`crate::category::assign::CategoryFacts::needs_category`], which
//! the v0.1 Uncategorised chip and the import summary use. Rows count in
//! any currency. It is the number on Home's Uncategorised row.
//!
//! # N to review
//!
//! [`review_count`] is the review sheet's "N to review": the sum of five
//! kinds of item ([`ReviewCount`]), read in one transaction. Uncategorised
//! rows are [`to_review`]'s, for the period in view; the other four aren't
//! tied to a month and are counted over all time:
//!
//! - **suggestions**: pending suggestions from AI clients, every kind;
//!   Orre's own ([`inbox::ORRE_SOURCE`]) aren't counted, as the Inbox badge;
//! - **duplicates**: open possible-duplicate pairs
//!   ([`crate::duplicate::pending`]), one per pair;
//! - **balance checks**: failing ones over every account
//!   ([`crate::checks::failing`]);
//! - **reimbursement matches**: payments Orre suggested as a reimbursement,
//!   one per payment however many claims it repays (Owed to you's
//!   [`crate::link::owed::ClaimMatch`]).
//!
//! An item is counted once: when one action on the sheet clears two
//! entries, they are one item. So these rows are left out of the
//! uncategorised part, once however many apply: either side of an open
//! pair, and the rows a pending AI client's suggestion would take out of
//! [`to_review`] when approved: a categorisation's transactions, both legs
//! of a transfer pair (it confirms the transfer) and a refund's money in
//! (it confirms the refund, any amount). A suggested reimbursement's money
//! in stays counted, as approving it doesn't take the row out; so do the
//! rows of names, rules, Orre's own suggestions and decided ones, and a
//! payment Orre suggested against a claim counts as a match and,
//! uncategorised, as a row. So the uncategorised part can be lower than
//! [`to_review`]. A suggestion whose payload doesn't parse, or is over
//! [`crate::change_log::MAX_VALUE_BYTES`], still counts as a suggestion;
//! its rows stay counted too.
//!
//! # The combined reads
//!
//! [`home_overview`] and [`opening_home_overview`] read the
//! [`Overview`] and its [`Home`] in one read transaction, as
//! [`super::overview::overview`] and [`super::overview::opening_overview`]
//! do; the home's period is the overview's selected month.
//!
//! Nothing here logs transaction text.

use std::collections::HashSet;

use chrono::NaiveDate;
use rusqlite::{Connection, Transaction, TransactionBehavior, params};

use crate::budget;
use crate::cancel::Cancel;
use crate::category::{CategoryKey, CategoryKind, CategoryTree};
use crate::change_log::MAX_VALUE_BYTES;
use crate::db::Reader;
use crate::duplicate;
use crate::id::TransactionId;
use crate::inbox::{self, Payload, SuggestionKind, payload::Target};
use crate::link::{LinkKind, owed};
use crate::money::Money;
use crate::reconciliation;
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
    /// The rows in the period still to review: Home's Uncategorised row
    /// ([`to_review`]).
    pub to_review: usize,
    /// The "N to review" ([`review_count`]).
    pub review: ReviewCount,
}

/// What "N to review" counts, by kind (module docs, "N to review"):
/// `uncategorised` is for the period in view, the rest over all time.
/// `uncategorised` leaves out rows another item covers, so it can be lower
/// than [`Home::to_review`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ReviewCount {
    pub suggestions: usize,
    pub uncategorised: usize,
    pub duplicates: usize,
    pub balance_checks: usize,
    pub reimbursement_matches: usize,
}

impl ReviewCount {
    /// N.
    pub fn total(&self) -> usize {
        self.suggestions
            + self.uncategorised
            + self.duplicates
            + self.balance_checks
            + self.reimbursement_matches
    }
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
    let count = rows_to_review(reader.conn(), month.range(start))?.len();
    drop(tx);
    Ok(count)
}

/// "N to review" for `month` (module docs), the month cut by the user's
/// month start.
pub fn review_count(reader: &Reader, month: Period) -> Result<ReviewCount, Error> {
    let tx = Transaction::new_unchecked(reader.conn(), TransactionBehavior::Deferred)?;
    let start = setting::month_start(reader)?;
    let rows = rows_to_review(reader.conn(), month.range(start))?;
    let count = review_in_transaction(reader.conn(), &rows)?;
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
    let rows = rows_to_review(reader.conn(), overview.selected.range)?;
    let review = review_in_transaction(reader.conn(), &rows)?;
    Ok(Home {
        period,
        state: state(today, period, earliest, overview.month_start),
        targets,
        to_review: rows.len(),
        review,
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

/// The rows [`to_review`] counts over the days `range`, inside a read
/// transaction the caller holds.
fn rows_to_review(conn: &Connection, range: DateRange) -> Result<Vec<TransactionId>, Error> {
    let rows = conn
        .prepare_cached(
            "SELECT t.id FROM \"transaction\" t \
               LEFT JOIN transfer_group g ON g.id = t.transfer_group_id \
              WHERE t.date BETWEEN ?1 AND ?2 \
                AND t.category_id IS NULL \
                AND t.excluded_reason IS NULL \
                AND coalesce(g.status, '') <> 'confirmed' \
                AND NOT EXISTS (SELECT 1 FROM transaction_split s \
                                 WHERE s.transaction_id = t.id) \
                AND NOT EXISTS (SELECT 1 FROM transaction_link k \
                                 WHERE k.inflow_id = t.id AND k.kind = 'refund' \
                                   AND k.status = 'confirmed')",
        )?
        .query_map([range.from().to_string(), range.to().to_string()], |row| {
            row.get(0)
        })?
        .collect::<Result<_, _>>()?;
    Ok(rows)
}

/// [`review_count`] given the period's [`rows_to_review`], inside a read
/// transaction the caller holds.
fn review_in_transaction(conn: &Connection, rows: &[TransactionId]) -> Result<ReviewCount, Error> {
    let pairs = duplicate::pending_in(conn, None)?;
    let mut covered: HashSet<TransactionId> = ai_covered(conn)?;
    covered.extend(
        pairs
            .iter()
            .flat_map(|pair| [pair.transaction_a, pair.transaction_b]),
    );
    let suggestions: i64 = conn.query_row(
        "SELECT count(*) FROM suggestion WHERE status = 'pending' AND source_client <> ?1",
        [inbox::ORRE_SOURCE],
        |row| row.get(0),
    )?;
    Ok(ReviewCount {
        suggestions: usize::try_from(suggestions).unwrap_or_default(),
        uncategorised: rows.iter().filter(|row| !covered.contains(row)).count(),
        duplicates: pairs.len(),
        balance_checks: reconciliation::all_checks_in(conn)?
            .iter()
            .map(|checks| checks.failures().count())
            .sum(),
        reimbursement_matches: owed::matches_in(conn)?.len(),
    })
}

/// The rows that approving a pending AI client's suggestion would take out
/// of [`to_review`] (module docs, "N to review"). Payloads are read with
/// core's own parser. One that doesn't parse, or is over
/// [`MAX_VALUE_BYTES`] (read as NULL, never loaded: a file Orre didn't
/// write can hold any size; a filed one is a few KB at most), can't be
/// approved as it stands, so its rows stay counted.
fn ai_covered(conn: &Connection) -> Result<HashSet<TransactionId>, Error> {
    let payloads: Vec<(String, Option<String>)> = conn
        .prepare_cached(
            "SELECT kind, CASE WHEN octet_length(payload_json) > ?5 THEN NULL \
                    ELSE payload_json END \
               FROM suggestion \
              WHERE status = 'pending' AND source_client <> ?1 AND kind IN (?2, ?3, ?4)",
        )?
        .query_map(
            params![
                inbox::ORRE_SOURCE,
                SuggestionKind::Categorization.as_str(),
                SuggestionKind::TransferPair.as_str(),
                SuggestionKind::RefundLink.as_str(),
                i64::try_from(MAX_VALUE_BYTES).unwrap_or(i64::MAX),
            ],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?
        .collect::<Result<_, _>>()?;
    let mut rows = HashSet::new();
    for (kind, json) in payloads {
        let (Ok(kind), Some(json)) = (kind.parse::<SuggestionKind>(), json) else {
            continue;
        };
        match Payload::from_stored(kind, &json) {
            Ok(Payload::Categorization(items)) => {
                rows.extend(items.iter().filter_map(|item| match item.target {
                    Target::Transaction(row) => Some(row),
                    Target::SplitLine(_) => None,
                }));
            }
            Ok(Payload::TransferPair(pair)) => rows.extend([pair.outflow, pair.inflow]),
            Ok(Payload::RefundLink(link)) if link.kind == LinkKind::Refund => {
                rows.insert(link.refund);
            }
            _ => {}
        }
    }
    Ok(rows)
}

#[cfg(test)]
mod tests;
