//! The crate's integration tests, linked as one binary: one link and one
//! parallel run instead of one per file. Add a new test file here.

mod common;

mod commit_paths;
mod commit_uk_monzo;
mod corrections;
mod csv_paths;
mod edits_paths;
mod m1_exit;
mod ofx_paths;
mod preset_golden;
mod preset_uk_monzo;
mod unmatched_source_id;
