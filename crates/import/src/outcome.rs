//! What a file turns out to be, before it's mapped and after it's read.
//!
//! [`check_file`] refuses a file that can't be a statement: one that starts
//! with an image, PDF or ZIP signature (an Excel workbook is a ZIP), or one
//! with NUL bytes that can't be UTF-16 text. Nothing else is guessed: any
//! other bytes can be text in some encoding, for the user to choose. [`has_no_rows`] says whether a
//! statement read from a file has nothing to write at all.

use orre_core::statement::Statement;

use crate::SourceFile;

/// Why a file can't be a statement. The text names the cause only, never
/// the file's contents.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum NotAStatement {
    #[error("the file has NUL bytes, so it isn't text")]
    Nul,
    #[error("the file is a PNG image")]
    Png,
    #[error("the file is a JPEG image")]
    Jpeg,
    #[error("the file is a GIF image")]
    Gif,
    #[error("the file is a PDF")]
    Pdf,
    #[error("the file is a ZIP archive, as an Excel workbook is")]
    Zip,
}

/// The signatures a file is refused for, by its first bytes.
const SIGNATURES: [(&[u8], NotAStatement); 8] = [
    (b"\x89PNG\r\n\x1a\n", NotAStatement::Png),
    (b"\xff\xd8\xff", NotAStatement::Jpeg),
    (b"GIF87a", NotAStatement::Gif),
    (b"GIF89a", NotAStatement::Gif),
    (b"%PDF-", NotAStatement::Pdf),
    (b"PK\x03\x04", NotAStatement::Zip),
    (b"PK\x05\x06", NotAStatement::Zip),
    (b"PK\x07\x08", NotAStatement::Zip),
];

/// Refuses a file that can't be a statement, whatever its name: one that
/// starts with a known image, PDF or ZIP signature, or has NUL bytes at both
/// even and odd offsets. UTF-16 text has NULs in it, on one side of each
/// two-byte unit only, so NULs all at even or all at odd offsets (or after a
/// UTF-16 byte order mark) are left for the encoding to read. The whole
/// file is looked at.
pub fn check_file(file: &SourceFile) -> Result<(), NotAStatement> {
    let bytes = file.bytes();
    if let Some((_, cause)) = SIGNATURES
        .iter()
        .find(|(signature, _)| bytes.starts_with(signature))
    {
        return Err(*cause);
    }
    let utf16 = bytes.starts_with(b"\xff\xfe") || bytes.starts_with(b"\xfe\xff");
    if !utf16 && has_nuls_on_both_sides(bytes) {
        return Err(NotAStatement::Nul);
    }
    Ok(())
}

/// Whether `bytes` has a NUL at an even offset and another at an odd one.
fn has_nuls_on_both_sides(bytes: &[u8]) -> bool {
    let mut nuls = bytes
        .iter()
        .enumerate()
        .filter(|(_, byte)| **byte == 0)
        .map(|(offset, _)| offset % 2);
    match nuls.next() {
        Some(first) => nuls.any(|side| side != first),
        None => false,
    }
}

/// Whether `statement` has nothing to write: no rows, read or flagged, and
/// no balance. A file with only its header row reads as one.
pub fn has_no_rows(statement: &Statement) -> bool {
    statement.rows().is_empty() && statement.balances().is_empty()
}

#[cfg(test)]
#[path = "outcome_tests.rs"]
mod tests;
