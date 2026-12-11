//! The crate's integration tests, linked as one binary: one link and one
//! parallel run instead of one per file. Add a new test file here.

mod support;

mod access_control;
mod access_log;
mod budget_status;
mod envelope;
mod harness;
mod inbox;
mod list_accounts;
mod list_categories;
mod list_reports;
mod list_rules;
mod m2_exit;
mod matrix;
mod merchant_history;
mod month_start;
mod monthly_review;
mod monthly_summary;
mod net_worth_history;
mod person_names;
mod recurring_payments;
mod restore;
mod search_transactions;
mod spending_by_category;
mod unavailable;
mod uncategorized_transactions;
mod wrapper;
