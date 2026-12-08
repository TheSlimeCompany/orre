//! Orre's statement importers: the [`Importer`] trait (detect → parse →
//! normalize), CSV (generic and `presets/<region>/<bank>.toml`) and OFX/QFX.
//!
//! An importer turns a [`SourceFile`] into a
//! [`Statement`](orre_core::statement::Statement), the normalized form that
//! core deduplicates, reconciles and commits. Import is deterministic: no
//! model or network calls. [`csv::CsvImporter`] reads delimited text through
//! a [`csv::CsvMapping`]; [`preset::Presets`] loads the bank presets that
//! produce those mappings. [`ofx::OfxImporter`] reads OFX 1.x (SGML) and
//! 2.x (XML) files, QFX included. [`check_file`] refuses a file that can't
//! be a statement before any of them reads it.

#![forbid(unsafe_code)]

pub mod csv;
mod importer;
pub mod ofx;
mod outcome;
pub mod preset;
mod source;

pub use importer::{AnyImporter, Candidate, Detect, Detection, ImportError, Importer, detect};
pub use outcome::{NotAStatement, check_file, has_no_rows};
pub use source::SourceFile;
