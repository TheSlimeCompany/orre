use std::path::{Path, PathBuf};

use orre_core::money::{Currency, Money};
use orre_core::statement::{
    DatedBalance, Field, RowProblem, SourceFormat, SourceLocation, StatementLine,
};

use super::*;

fn file(name: &str, bytes: &[u8]) -> SourceFile {
    SourceFile::from_bytes(name, bytes.to_vec())
}

fn refusal(bytes: &[u8]) -> Option<NotAStatement> {
    check_file(&file("x.csv", bytes)).err()
}

#[test]
fn a_refusal_names_the_cause_and_never_the_contents() {
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    png.extend_from_slice(b"SECRET MERCHANT,-12.40");
    let error = refusal(&png).unwrap();
    assert_eq!(error, NotAStatement::Png);
    for text in [error.to_string(), format!("{error:?}")] {
        assert!(!text.contains("SECRET"), "{text}");
    }
    assert_eq!(error.to_string(), "the file is a PNG image");
    assert_eq!(
        refusal(b"Date,SECRET\0\0,1").unwrap().to_string(),
        "the file has NUL bytes, so it isn't text"
    );
}

#[test]
fn image_document_and_archive_signatures_are_refused() {
    let cases: [(&[u8], NotAStatement); 8] = [
        (b"\x89PNG\r\n\x1a\nrest", NotAStatement::Png),
        (b"\xff\xd8\xff\xe0rest", NotAStatement::Jpeg),
        (b"GIF87arest", NotAStatement::Gif),
        (b"GIF89arest", NotAStatement::Gif),
        (b"%PDF-1.7\nrest", NotAStatement::Pdf),
        (b"PK\x03\x04rest", NotAStatement::Zip),
        (b"PK\x05\x06rest", NotAStatement::Zip),
        (b"PK\x07\x08rest", NotAStatement::Zip),
    ];
    for (bytes, cause) in cases {
        assert_eq!(refusal(bytes), Some(cause), "{bytes:?}");
        assert_eq!(
            check_file(&file("x.ofx", bytes)),
            Err(cause),
            "the name doesn't matter"
        );
    }
}

fn utf16(text: &str, big_endian: bool) -> Vec<u8> {
    text.encode_utf16()
        .flat_map(|unit| {
            if big_endian {
                unit.to_be_bytes()
            } else {
                unit.to_le_bytes()
            }
        })
        .collect()
}

#[test]
fn nuls_at_both_even_and_odd_offsets_are_refused() {
    assert_eq!(refusal(b"\0\0"), Some(NotAStatement::Nul));
    assert_eq!(
        refusal(&[0x12, 0x00, 0x34, 0x00, 0x00, 0x56]),
        Some(NotAStatement::Nul)
    );
    assert_eq!(
        refusal(b"Date,Amount\n01/11/2026,1.00\0\0\n"),
        Some(NotAStatement::Nul)
    );
    let mut mixed = utf16("Date,Amount\n", false);
    mixed.push(0);
    assert_eq!(refusal(&mixed), Some(NotAStatement::Nul));
}

/// UTF-16 without a byte order mark has NULs on one side of each pair
/// only: it's offered on the Map step for its encoding, not refused.
#[test]
fn nuls_at_only_even_or_only_odd_offsets_are_not_refused() {
    let text = "Date,Description,Amount\n01/11/2026,EXAMPLE SHOP,-1.00\n";
    let le = utf16(text, false);
    let be = utf16(text, true);
    assert!(le.contains(&0) && be.contains(&0));
    assert_eq!(refusal(&le), None);
    assert_eq!(refusal(&be), None);
    assert_eq!(refusal(b"\0"), None);
    assert_eq!(refusal(b"a\0b\0c\0"), None);

    let ofx = "OFXHEADER:100\nDATA:OFXSGML\nVERSION:102\n\n<OFX>\n</OFX>\n";
    for big_endian in [false, true] {
        let file = file("x.ofx", &utf16(ofx, big_endian));
        assert_eq!(check_file(&file), Ok(()), "{big_endian}");
    }
}

#[test]
fn a_utf16_file_with_a_byte_order_mark_is_not_refused_for_its_nuls() {
    let utf16 = |big_endian: bool| {
        let mut bytes = if big_endian {
            vec![0xfe, 0xff]
        } else {
            vec![0xff, 0xfe]
        };
        for unit in "Date,Amount\n01/11/2026,1.00\n".encode_utf16() {
            let pair = if big_endian {
                unit.to_be_bytes()
            } else {
                unit.to_le_bytes()
            };
            bytes.extend_from_slice(&pair);
        }
        bytes
    };
    assert!(utf16(false).contains(&0) && utf16(true).contains(&0));
    assert_eq!(refusal(&utf16(false)), None);
    assert_eq!(refusal(&utf16(true)), None);
}

#[test]
fn plain_text_that_starts_like_a_signature_is_not_refused() {
    for text in [
        "PK,Date,Amount\n1,01/11/2026,1.00\n",
        "PK\n",
        "%PDF,Date\n",
        "%PD",
        "GIF,Date\n",
        "GIF88a,Date\n",
        "",
        "Date,Description,Amount\n",
    ] {
        assert_eq!(refusal(text.as_bytes()), None, "{text:?}");
    }
    assert_eq!(refusal(b"\xff\xd8,not a JPEG"), None);
}

fn fixtures(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            fixtures(&path, out);
        } else {
            out.push(path);
        }
    }
}

#[test]
fn every_fixture_passes_the_check() {
    let mut paths = Vec::new();
    fixtures(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures"),
        &mut paths,
    );
    assert!(paths.len() > 20, "{}", paths.len());
    for path in paths {
        let file = SourceFile::read(&path).unwrap();
        assert_eq!(check_file(&file), Ok(()), "{}", path.display());
    }
}

fn gbp(minor: i64) -> Money {
    Money::new(minor, Currency::GBP)
}

fn date() -> chrono::NaiveDate {
    chrono::NaiveDate::from_ymd_opt(2026, 11, 30).unwrap()
}

#[test]
fn a_header_only_statement_has_no_rows() {
    let statement = Statement::new(SourceFormat::Csv, Currency::GBP);
    assert!(has_no_rows(&statement));
}

#[test]
fn a_statement_with_only_a_balance_has_something_to_write() {
    let mut statement = Statement::new(SourceFormat::Ofx, Currency::GBP);
    statement
        .push_balance(DatedBalance {
            date: date(),
            balance: gbp(10_000),
        })
        .unwrap();
    assert!(statement.rows().is_empty());
    assert!(!has_no_rows(&statement));
}

#[test]
fn a_statement_with_rows_is_not_empty() {
    let mut read = Statement::new(SourceFormat::Csv, Currency::GBP);
    read.push(
        SourceLocation::Line(2),
        Ok(StatementLine::new(date(), gbp(-100), "EXAMPLE SHOP")),
    );
    assert!(!has_no_rows(&read));

    let mut flagged = Statement::new(SourceFormat::Csv, Currency::GBP);
    flagged.push(
        SourceLocation::Line(2),
        Err(RowProblem::Missing(Field::Date)),
    );
    assert!(!has_no_rows(&flagged));
}
