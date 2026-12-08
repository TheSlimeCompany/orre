//! W1-3: a build without `dev-samples` (the release build, and
//! `cargo test` without features) has no sample data and no `--showcase`,
//! and its nav is the three places with ⌘1–⌘3. Integration tests link the
//! library as that build compiles it, not under `cfg(test)`, so these see
//! what a release `orre` ships. With `--all-features` they check the
//! inverse for the samples: a `dev-samples` build keeps them; the places
//! are the same in every build.

use std::process::Command;

use orre_app::shell::window_state::restored_view;
use orre_app::shell::{View, place_shortcuts};
use orre_core::setting::{WindowMode, WindowState};

fn samples() -> bool {
    cfg!(feature = "dev-samples")
}

#[test]
fn the_places_are_home_ledger_and_accounts() {
    assert_eq!(
        View::PLACES.to_vec(),
        [View::Home, View::Ledger, View::Accounts]
    );
}

#[test]
fn shortcuts_are_numbered_without_holes() {
    let shortcuts = place_shortcuts(&View::PLACES);
    assert_eq!(
        shortcuts,
        [
            ("secondary-1".to_owned(), View::Home),
            ("secondary-2".to_owned(), View::Ledger),
            ("secondary-3".to_owned(), View::Accounts),
        ]
    );
}

/// A window saved on a view this build no longer has (Trends, Budgets, Net
/// worth, Reviews), or on the Inbox or Rules, reopens on Home; the keys
/// still parse, so the saved state isn't refused.
#[test]
fn a_saved_window_off_the_places_reopens_on_home() {
    for key in [
        "trends",
        "budgets",
        "net_worth",
        "reviews",
        "inbox",
        "rules",
        "settings",
    ] {
        let saved = WindowState {
            mode: WindowMode::Windowed,
            x: 0,
            y: 0,
            width: 1440,
            height: 900,
            view: Some(key.to_owned()),
        };
        assert_eq!(restored_view(Some(&saved)), View::Home, "{key}");
    }
}

fn orre(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_orre"))
        .args(args)
        // Never the real data dir, though neither command opens it.
        .env(
            "ORRE_DATA_DIR",
            std::env::temp_dir().join("orre-release-gating"),
        )
        .output()
        .expect("orre runs")
}

#[test]
fn showcase_is_only_in_a_dev_samples_build() {
    let help = orre(&["--help"]);
    assert!(help.status.success());
    let help = String::from_utf8_lossy(&help.stdout);
    assert_eq!(help.contains("--showcase"), samples(), "{help}");

    if !samples() {
        let showcase = orre(&["--showcase"]);
        assert!(!showcase.status.success(), "--showcase parsed");
        let stderr = String::from_utf8_lossy(&showcase.stderr);
        assert!(stderr.contains("--showcase"), "{stderr}");
    }
}

/// The parser itself, as the release binary builds it.
#[test]
fn the_parser_refuses_showcase_without_dev_samples() {
    use clap::Parser as _;
    let parsed = orre_app::cli::Cli::try_parse_from(["orre", "--showcase"]);
    assert_eq!(parsed.is_ok(), samples(), "{parsed:?}");
}
