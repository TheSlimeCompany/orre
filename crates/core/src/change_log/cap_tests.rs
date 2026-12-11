//! SLI-174 F5: every user-typed text an edit logs is capped where it is
//! written, so the largest value each single-value field can hold is
//! known and far under [`MAX_VALUE_BYTES`]. Each cap refuses with an error
//! that names the limit, never the text.

use super::*;
use crate::change::{
    CategorySource, CategoryValue, ExclusionValue, LinkValue, MerchantValue, NameSource,
    ShareValue, SplitLineValue,
};
use crate::edit;
use crate::exclusion::{self, ExclusionReason, MAX_EXCLUSION_NOTE_LEN};
use crate::id::{RuleId, TagId};
use crate::inbox::testing::{Fixture, day};
use crate::link::{LinkKind, LinkStatus, MAX_LABEL_CHARS};
use crate::manual::{self, MAX_DESCRIPTION_LEN, ManualTransaction};
use crate::merchant::{DisplayNameError, MAX_DISPLAY_NAME_LEN};
use crate::money::Money;
use crate::note::MAX_USER_NOTE_LEN;
use crate::split::{self, SplitLine};

/// The character JSON encodes longest: a control character is `\u00XX`,
/// six bytes for one.
const WORST: &str = "\u{1}";
/// The longest character a share label (no control characters) takes:
/// four bytes of UTF-8.
const WORST_LABEL: &str = "\u{1F600}";
const SECRET: char = 'q';

fn gbp(minor: i64) -> Money {
    Money::new(minor, Currency::GBP)
}

fn text(chars: usize) -> String {
    SECRET.to_string().repeat(chars)
}

#[track_caller]
fn assert_names_no_text(error: &impl std::fmt::Display) {
    assert!(!error.to_string().contains("qq"), "{error}");
}

#[test]
fn an_exclusion_note_is_capped() {
    let mut f = Fixture::new();
    let row = f.row(day(2), -1000, "Pret", None);
    let over = text(MAX_EXCLUSION_NOTE_LEN + 1);
    let err =
        exclusion::with_batch(&mut f.db, row, ExclusionReason::Other, Some(&over)).unwrap_err();
    assert!(matches!(err, exclusion::Error::NoteTooLong { max: 2_000 }));
    assert_names_no_text(&err);
    assert_eq!(f.count("transaction_log"), 0);

    let at_cap = text(MAX_EXCLUSION_NOTE_LEN);
    exclusion::with_batch(&mut f.db, row, ExclusionReason::Other, Some(&at_cap)).unwrap();
}

#[test]
fn a_manual_rows_description_and_merchant_are_capped() {
    let mut f = Fixture::new();
    let mut entry =
        ManualTransaction::new(f.account, day(2), gbp(-450), text(MAX_DESCRIPTION_LEN + 1));
    let err = manual::create(&mut f.db, &entry).unwrap_err();
    assert!(matches!(
        err,
        manual::Error::TooLong {
            what: "description",
            max: 2_000
        }
    ));
    assert_names_no_text(&err);

    entry.description = text(MAX_DESCRIPTION_LEN);
    entry.merchant = Some(text(MAX_DISPLAY_NAME_LEN));
    let row = manual::create(&mut f.db, &entry).unwrap();
    // An edit is checked the same way.
    entry.merchant = Some(text(MAX_DISPLAY_NAME_LEN + 1));
    let err = manual::update(&mut f.db, row, &entry).unwrap_err();
    assert!(matches!(
        err,
        manual::Error::MerchantName(DisplayNameError::TooLong { max: 200 })
    ));
    assert_names_no_text(&err);
    // A control character is refused the same way; a blank merchant isn't.
    entry.merchant = Some(format!("{}\n{}", text(3), text(3)));
    let err = manual::update(&mut f.db, row, &entry).unwrap_err();
    assert!(matches!(
        err,
        manual::Error::MerchantName(DisplayNameError::ControlCharacter)
    ));
    assert_names_no_text(&err);
    assert_eq!(f.count("transaction_log"), 0);
    entry.merchant = Some(" ".to_owned());
    manual::update(&mut f.db, row, &entry).unwrap();
}

#[test]
fn a_typed_merchant_is_capped_once_trimmed() {
    let mut f = Fixture::new();
    let row = f.row(day(2), -1000, "Pret", None);
    let err = edit::set_merchant(&mut f.db, row, &text(MAX_DISPLAY_NAME_LEN + 1)).unwrap_err();
    assert!(matches!(
        err,
        edit::Error::MerchantName(DisplayNameError::TooLong { max: 200 })
    ));
    assert_names_no_text(&err);
    let err = edit::set_merchant(&mut f.db, row, &format!("{}\t{}", text(3), text(3))).unwrap_err();
    assert!(matches!(
        err,
        edit::Error::MerchantName(DisplayNameError::ControlCharacter)
    ));
    assert_names_no_text(&err);
    let padded = format!("  {}  ", text(MAX_DISPLAY_NAME_LEN));
    assert!(
        edit::set_merchant(&mut f.db, row, &padded)
            .unwrap()
            .is_some()
    );
}

#[test]
fn a_split_lines_note_and_share_label_are_capped() {
    let mut f = Fixture::new();
    let row = f.row(day(2), -1000, "Pret", None);
    let lines = |label: usize, note: usize| {
        let mut second = SplitLine::new(gbp(-400), None);
        second.my_share = Some(gbp(-200));
        second.share_label = Some(text(label));
        second.user_note = Some(text(note));
        [SplitLine::new(gbp(-600), None), second]
    };

    let err = edit::set_split(&mut f.db, row, &lines(MAX_LABEL_CHARS + 1, 1)).unwrap_err();
    assert!(matches!(
        err,
        edit::Error::Split(split::Error::ShareLabelTooLong { line: 2, max: 64 })
    ));
    assert_names_no_text(&err);
    let err = edit::set_split(&mut f.db, row, &lines(1, MAX_USER_NOTE_LEN + 1)).unwrap_err();
    assert!(matches!(
        err,
        edit::Error::Split(split::Error::NoteTooLong {
            line: 2,
            max: 2_000
        })
    ));
    assert_names_no_text(&err);
    assert_eq!(f.count("transaction_log"), 0);

    edit::set_split(&mut f.db, row, &lines(MAX_LABEL_CHARS, MAX_USER_NOTE_LEN)).unwrap();
}

/// The largest JSON each field's value can be, with every text at its cap
/// in the character that encodes longest and every number at its widest.
/// Each field with one value fits many times over; a split, the tags and
/// the links are a list, and only the length of one item is bounded.
#[test]
fn the_largest_value_of_each_field_fits_under_the_cap() {
    let worst = |chars: usize| Some(WORST.repeat(chars));
    let size = |value: Value| value.to_json().len();

    let category = size(Value::Category(CategoryValue {
        category_id: Some(i64::MIN),
        source: Some(CategorySource::User),
        rule_id: Some(RuleId::new(i64::MIN)),
    }));
    let merchant = size(Value::Merchant(MerchantValue {
        name: worst(MAX_DISPLAY_NAME_LEN),
        source: Some(NameSource::User),
    }));
    let note = size(Value::UserNote(worst(MAX_USER_NOTE_LEN)));
    let exclusion = size(Value::Exclusion(Some(ExclusionValue {
        reason: ExclusionReason::Other,
        note: worst(MAX_EXCLUSION_NOTE_LEN),
        at: Some("2026-12-10T09:30:00.125Z".into()),
    })));
    let share = size(Value::Share(ShareValue {
        my_share_minor: Some(i64::MIN),
        share_label: Some(WORST_LABEL.repeat(MAX_LABEL_CHARS)),
    }));
    let reimbursable = size(Value::Reimbursable(false));
    let details = LogValue::Details(DetailsValue {
        account_id: AccountId::new(i64::MIN),
        date: "2026-12-10".into(),
        time: Some("23:59:59".into()),
        amount_minor: i64::MIN,
        currency: Currency::GBP,
        merchant: worst(MAX_DISPLAY_NAME_LEN),
        description: WORST.repeat(MAX_DESCRIPTION_LEN),
    })
    .to_json()
    .len();
    for (field, bytes) in [
        ("category", category),
        ("merchant", merchant),
        ("user_note", note),
        ("exclusion", exclusion),
        ("share", share),
        ("reimbursable", reimbursable),
        ("details", details),
    ] {
        // At most about 13 KB: the cap is over 64 times that.
        assert!(bytes * 64 < MAX_VALUE_BYTES, "{field}: {bytes} bytes");
    }
    assert_eq!(details, 13_357);
    assert_eq!((note, merchant), (12_002, 1_227));

    // One item of each list.
    let line = size(Value::Split(vec![SplitLineValue {
        amount_minor: i64::MIN,
        category_id: Some(i64::MIN),
        my_share_minor: Some(i64::MIN),
        share_label: worst(MAX_LABEL_CHARS),
        user_note: worst(MAX_USER_NOTE_LEN),
    }]));
    let tag = size(Value::Tags(vec![TagId::new(i64::MIN)]));
    let link = size(Value::Links(vec![LinkValue {
        target_id: Some(i64::MIN),
        share_label: Some(WORST_LABEL.repeat(MAX_LABEL_CHARS)),
        kind: LinkKind::Reimbursement,
        amount_minor: i64::MIN,
        status: LinkStatus::Suggested,
    }]));
    assert!(
        line < 13_000 && tag < 30 && link < 400,
        "{line} {tag} {link}"
    );
    // A list has no count cap: a split of 80 worst-case lines still loads,
    // and a longer one is read back as oversized, not as an error.
    assert!(80 * line < MAX_VALUE_BYTES);
}
