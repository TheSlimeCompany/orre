//! Mechanical checks for invariants in `AGENTS.md` that the compiler can't
//! see. Each one scans the workspace's source text, so a rule that used to
//! live only in prose fails `cargo test` instead of waiting for review.
//!
//! They live in `orre-core` because every crate depends on it, so
//! `cargo test` always runs them; they read the other crates' files by path.
//! The dependency-direction rule needs `cargo tree`, so it's a lefthook job
//! (`.lefthook/pre-push/dependency-direction.sh`), not a test.
//!
//! The scans are deliberately blunt (text, not syntax). If one fires on code
//! that's fine, make the code say so plainly rather than loosening the rule.

use std::fs;
use std::path::{Path, PathBuf};

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("the workspace root exists")
}

/// Every `.rs` file under `dir`, recursively, sorted for stable output.
fn rust_files(dir: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(&dir).expect("a source directory is readable") {
            let path = entry.expect("a directory entry is readable").path();
            if path.is_dir() {
                pending.push(path);
            } else if path.extension().is_some_and(|ext| ext == "rs") {
                files.push(path);
            }
        }
    }
    files.sort();
    files
}

/// `src/` of each named crate.
fn sources(crates: &[&str]) -> Vec<(PathBuf, String)> {
    let root = workspace_root();
    crates
        .iter()
        .flat_map(|name| rust_files(&root.join("crates").join(name).join("src")))
        .map(|path| {
            let text = fs::read_to_string(&path).expect("a source file is readable");
            let shown = path.strip_prefix(&root).unwrap_or(&path).to_path_buf();
            (shown, text)
        })
        .collect()
}

/// The text of a line up to any `//` comment.
fn code(line: &str) -> &str {
    line.find("//").map_or(line, |at| &line[..at])
}

/// Whether `word` appears in `text` as a whole identifier.
fn has_word(text: &str, word: &str) -> bool {
    let is_ident = |c: char| c.is_ascii_alphanumeric() || c == '_';
    text.match_indices(word).any(|(at, _)| {
        let before = text[..at].chars().next_back();
        let after = text[at + word.len()..].chars().next();
        !before.is_some_and(is_ident) && !after.is_some_and(is_ident)
    })
}

fn fail_if_any(rule: &str, found: Vec<String>) {
    assert!(
        found.is_empty(),
        "{rule}\n\n{}\n",
        found
            .iter()
            .map(|line| format!("  {line}"))
            .collect::<Vec<_>>()
            .join("\n")
    );
}

/// AGENTS.md → "Money is integer minor units + ISO 4217 currency. Never
/// `f32`/`f64` for amounts." Outside the GUI there is no other honest use of
/// a float, so the crates that hold money have none at all. (`crates/app`
/// uses floats for layout and chart geometry, which a text scan can't tell
/// from amounts.)
#[test]
fn no_floats_where_money_lives() {
    let mut found = Vec::new();
    for (path, text) in sources(&["core", "import", "mcp"]) {
        for (n, line) in text.lines().enumerate() {
            let code = code(line);
            if has_word(code, "f32") || has_word(code, "f64") {
                found.push(format!("{}:{}: {}", path.display(), n + 1, line.trim()));
            }
        }
    }
    fail_if_any(
        "Floats in a crate that handles money. Amounts are integer minor units \
         (`orre_core::money`); convert currencies only at reporting time.",
        found,
    );
}

/// Field names and variables that carry transaction text or amounts.
const TRANSACTION_CONTENT: &[&str] = &[
    "amount",
    "description",
    "raw_description",
    "merchant",
    "display_merchant",
    "payee",
    "counterparty",
    "memo",
    "note",
    "notes",
    "iban",
    "sort_code",
    "account_number",
];

/// Field names and variables that carry a field's value before or after a
/// change (the change log, `orre_core::change_log`; change batches). They
/// are common English too, so these are looked for in the call's code and
/// the `{name}`s its messages capture, not in a message's words.
const VALUE_CONTENT: &[&str] = &[
    "old",
    "new",
    "old_value",
    "new_value",
    "value",
    "json",
    "user_note",
    "share_label",
    "label",
    "details",
    "entry",
    "change",
    "changes",
];

/// `code` with each string literal's text replaced by the names it captures
/// (`"{entry:?}"` keeps `entry`), so a message's words don't count.
fn without_message_words(code: &str) -> String {
    let mut out = String::with_capacity(code.len());
    let mut chars = code.chars();
    while let Some(c) = chars.next() {
        if c != '"' {
            out.push(c);
            continue;
        }
        let mut literal = String::new();
        while let Some(c) = chars.next() {
            match c {
                '\\' => {
                    chars.next();
                }
                '"' => break,
                c => literal.push(c),
            }
        }
        for capture in literal.split('{').skip(1) {
            let name: String = capture
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            out.push(' ');
            out.push_str(&name);
        }
        out.push(' ');
    }
    out
}

/// The source text of each `info!`, `warn!` and `error!` call: from the macro
/// name to its closing parenthesis, which may be several lines on.
fn loud_log_calls(text: &str) -> Vec<(usize, String)> {
    let mut calls = Vec::new();
    for macro_name in ["info!(", "warn!(", "error!("] {
        for (at, _) in text.match_indices(macro_name) {
            let before = text[..at].chars().next_back();
            if before.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_') {
                continue; // e.g. `log_info!(`
            }
            let open = at + macro_name.len() - 1;
            let mut depth = 0usize;
            let mut end = text.len();
            for (offset, c) in text[open..].char_indices() {
                match c {
                    '(' => depth += 1,
                    ')' => {
                        depth -= 1;
                        if depth == 0 {
                            end = open + offset + 1;
                            break;
                        }
                    }
                    _ => {}
                }
            }
            let line = text[..at].lines().count().max(1);
            calls.push((line, text[at..end].to_owned()));
        }
    }
    calls
}

/// AGENTS.md → "Never log transaction contents at `info` level or above."
/// Log lines at `info`, `warn` and `error` name rows by ID only; contents go
/// to `debug`/`trace` if anywhere.
#[test]
fn loud_logs_carry_no_transaction_content() {
    let mut found = Vec::new();
    for (path, text) in sources(&["core", "import", "mcp", "app"]) {
        for (line, call) in loud_log_calls(&text) {
            let code: String = call.lines().map(code).collect::<Vec<_>>().join(" ");
            let captured = without_message_words(&code);
            let words = TRANSACTION_CONTENT
                .iter()
                .map(|word| (word, &code))
                .chain(VALUE_CONTENT.iter().map(|word| (word, &captured)));
            for (word, text) in words {
                if has_word(text, word) {
                    found.push(format!("{}:{line}: `{word}` in {}", path.display(), {
                        let first = call.lines().next().unwrap_or_default();
                        first.trim()
                    }));
                }
            }
        }
    }
    fail_if_any(
        "Transaction content in an info/warn/error log line. Log the row's ID, \
         or move the detail to `debug!`/`trace!`.",
        found,
    );
}

/// The value words count in a log call's code and in what its messages
/// capture, never in a message's own words.
#[test]
fn value_words_count_in_code_and_captures_only() {
    let flags = |call: &str| {
        let captured = without_message_words(call);
        VALUE_CONTENT.iter().any(|word| has_word(&captured, word))
    };
    assert!(flags(r#"info!(new = %json, "edited")"#));
    assert!(flags(r#"warn!(transaction = %id, "dropped {entry:?}")"#));
    assert!(flags(r#"error!("\"quoted\" {old}")"#));
    assert!(!flags(r#"info!(batch = %id, "recorded a change batch")"#));
    assert!(!flags(r#"info!("the old value is gone")"#));
}

/// The cfg that may gate a `describe` module or the dev driver: tests, or
/// the `dev-driver` feature (decision record "the dev driver", which can't
/// be on in a release build). Any other feature would put them in one.
const DESCRIBE_GATES: [&str; 2] = [
    "#[cfg(test)]",
    "#[cfg(any(test, feature = \"dev-driver\"))]",
];

/// AGENTS.md → "A view's `describe()` and anything that runs its actions are
/// test-only or dev-feature only." The views' descriptions live in
/// `describe` modules built on `ui::describe`; as long as every such module
/// is gated, release code that reaches one doesn't compile. So the rule to
/// keep is that each `mod describe` declaration stays under one of
/// [`DESCRIBE_GATES`].
#[test]
fn describe_modules_are_test_only() {
    let mut found = Vec::new();
    let mut declarations = 0;
    for (path, text) in sources(&["app"]) {
        let lines: Vec<&str> = text.lines().collect();
        for (n, line) in lines.iter().enumerate() {
            let code = code(line).trim();
            let declares = [
                "mod describe",
                "pub mod describe",
                "pub(crate) mod describe",
            ]
            .iter()
            .any(|decl| code.starts_with(decl) && code[decl.len()..].starts_with([';', ' ', '{']));
            if !declares {
                continue;
            }
            declarations += 1;
            let gated = lines[..n]
                .iter()
                .rev()
                .map(|line| line.trim())
                .take_while(|line| line.starts_with("#[") || line.starts_with("///"))
                .any(|attr| DESCRIBE_GATES.contains(&attr));
            if !gated {
                found.push(format!("{}:{}: {}", path.display(), n + 1, line.trim()));
            }
        }
    }
    assert!(
        declarations > 0,
        "found no `mod describe` declarations; did they move?"
    );
    fail_if_any(
        "A `describe` module reachable from a release build. Declare it under \
         `#[cfg(test)]` or `#[cfg(any(test, feature = \"dev-driver\"))]` (decision \
         records 2026-11-18 and 2026-11-21 in docs/ARCHITECTURE.md).",
        found,
    );
}

/// Decision record "the dev driver" (2026-11-21): the `dev-driver` feature
/// is off by default and enabled by no other feature, its module refuses
/// to compile in a release build, and `orre mcp`'s code never names it.
#[test]
fn the_dev_driver_stays_out_of_release_and_mcp() {
    let root = workspace_root();
    let manifest = fs::read_to_string(root.join("crates/app/Cargo.toml")).unwrap();
    let mut found = Vec::new();
    let mut in_features = false;
    for line in manifest.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_features = line == "[features]";
            continue;
        }
        if in_features && line.contains("dev-driver") && !line.starts_with("dev-driver =") {
            found.push(format!("crates/app/Cargo.toml: {line}"));
        }
    }
    assert!(
        manifest.contains("\ndev-driver = ["),
        "the dev-driver feature moved; update this check"
    );
    for (path, text) in sources(&["mcp"]).into_iter().chain(
        sources(&["app"])
            .into_iter()
            .filter(|(path, _)| path.to_string_lossy().contains("/cli/mcp")),
    ) {
        if text.contains("dev_driver") || text.contains(".describe(") {
            found.push(format!(
                "{}: names the dev driver or describe()",
                path.display()
            ));
        }
    }
    let driver = fs::read_to_string(root.join("crates/app/src/dev_driver.rs")).unwrap();
    if !driver.contains("#[cfg(not(debug_assertions))]\ncompile_error!(") {
        found.push("crates/app/src/dev_driver.rs: lost its release-build compile_error!".into());
    }
    let lib = fs::read_to_string(root.join("crates/app/src/lib.rs")).unwrap();
    if !lib.contains("#[cfg(feature = \"dev-driver\")]\npub mod dev_driver;") {
        found.push("crates/app/src/lib.rs: dev_driver isn't gated on its feature".into());
    }
    fail_if_any(
        "The dev driver reachable outside a dev build (decision record 2026-11-21 in \
         docs/ARCHITECTURE.md).",
        found,
    );
}

/// W1-3 (decision record "sample data and unbuilt tabs stay out of release
/// builds" in `docs/architecture/app.md`): the `dev-samples` feature is off
/// by default and enabled by no other feature, and every sample module is
/// compiled only under `cfg(test)` or that feature.
#[test]
fn sample_data_stays_out_of_release() {
    let root = workspace_root();
    let manifest = fs::read_to_string(root.join("crates/app/Cargo.toml")).unwrap();
    let mut found = Vec::new();
    let mut in_features = false;
    for line in manifest.lines() {
        let line = code_toml(line.trim());
        if line.starts_with('[') {
            in_features = line == "[features]";
            continue;
        }
        if in_features && line.contains("dev-samples") && !line.starts_with("dev-samples =") {
            found.push(format!("crates/app/Cargo.toml: {line}"));
        }
    }
    assert!(
        manifest.contains("\ndev-samples = []"),
        "the dev-samples feature moved or enables something; update this check"
    );
    const GATE: &str = "#[cfg(any(test, feature = \"dev-samples\"))]";
    for (path, text) in sources(&["app"]) {
        let lines: Vec<&str> = text.lines().collect();
        for (n, line) in lines.iter().enumerate() {
            let line = line.trim();
            let sample_module = line.starts_with("pub mod ")
                && (line.contains("fixture") || line == "pub mod showcase;");
            if sample_module && (n == 0 || lines[n - 1].trim() != GATE) {
                found.push(format!("{}:{}: {line} isn't gated", path.display(), n + 1));
            }
        }
    }
    fail_if_any(
        "Sample data reachable in a release build (W1-3): gate it on \
         `cfg(any(test, feature = \"dev-samples\"))`.",
        found,
    );
}

/// A manifest line up to any `#` comment.
fn code_toml(line: &str) -> &str {
    line.find('#').map_or(line, |at| line[..at].trim_end())
}

/// Whether a manifest line names the `bench` feature as a string, in either
/// TOML quote style: `"bench"`, `'bench'`, or forwarded as `…/bench`.
fn names_bench(line: &str) -> bool {
    ["\"", "'"].iter().any(|quote| {
        line.contains(&format!("{quote}bench{quote}")) || line.contains(&format!("/bench{quote}"))
    })
}

#[test]
fn names_bench_sees_both_quote_styles() {
    for line in [
        r#"default = ["bench"]"#,
        "default = ['bench']",
        r#"features = ["orre-core/bench"]"#,
        "features = ['orre-core/bench']",
    ] {
        assert!(names_bench(line), "{line}");
    }
    assert!(!names_bench("bench = []"));
    assert!(!names_bench(r#"name = "benchmark""#));
}

/// Decision record "full-text search over bank text", point 9: orre-core's
/// `bench` feature exists only so `ledger_bench --only search` can time
/// `LIKE` alone. No crate enables it, and nothing outside the ledger and its
/// tests names `like_only`, so the app and `orre mcp` always read through
/// the index.
#[test]
fn the_bench_feature_stays_out_of_the_app_and_mcp() {
    let root = workspace_root();
    let core = fs::read_to_string(root.join("crates/core/Cargo.toml")).unwrap();
    assert!(
        core.contains("\nbench = []"),
        "orre-core's bench feature moved; update this check"
    );
    let mut found = Vec::new();
    // In core's own manifest the definition is the only line that may name
    // it: `default = ["bench"]` or another feature listing it turns it on.
    for line in core.lines().filter(|line| names_bench(line)) {
        found.push(format!("crates/core/Cargo.toml: {}", line.trim()));
    }
    // Elsewhere, neither `features = ["bench"]` on the dependency nor a
    // feature forwarding `orre-core/bench`.
    for name in ["app", "import", "mcp"] {
        let manifest =
            fs::read_to_string(root.join("crates").join(name).join("Cargo.toml")).unwrap();
        for line in manifest.lines().filter(|line| names_bench(line)) {
            found.push(format!("crates/{name}/Cargo.toml: {}", line.trim()));
        }
    }
    let workspace = fs::read_to_string(root.join("Cargo.toml")).unwrap();
    for line in workspace.lines().filter(|line| names_bench(line)) {
        found.push(format!("Cargo.toml: {}", line.trim()));
    }
    for (path, text) in sources(&["core", "import", "mcp", "app"]) {
        let allowed = path.ends_with("crates/core/src/reporting/ledger.rs")
            || path.ends_with("crates/core/src/reporting/ledger/tests.rs");
        if !allowed && text.contains("like_only") {
            found.push(format!("{}: names like_only", path.display()));
        }
    }
    fail_if_any(
        "orre-core's bench feature or `Ledger::like_only` reachable outside the bench \
         (decision record \"full-text search over bank text\", point 9).",
        found,
    );
}

#[test]
fn the_scans_see_what_they_look_for() {
    // Guard against a scan that silently matches nothing (a moved directory,
    // a renamed macro): each fixture below must trip its rule.
    assert!(has_word("let x: f64 = 1.0;", "f64"));
    assert!(!has_word("let x = buf64;", "f64"));
    let calls = loud_log_calls("tracing::info!(\n    id = %id,\n    amount = a,\n    \"x\"\n);");
    assert_eq!(calls.len(), 1);
    assert!(has_word(&calls[0].1, "amount"));
    assert!(loud_log_calls("log_info!(amount)").is_empty());
    assert!(!sources(&["core", "import", "mcp", "app"]).is_empty());
}

/// Columns of `"transaction"` that hold a logged field's value
/// (`orre_core::change_log`, SLI-174): the tracked fields, then a manual
/// row's details (`DetailsValue`; `description_normalized` is derived from
/// `description_raw`, not a value of its own).
const LOGGED_COLUMNS: &[&str] = &[
    "category_id",
    "category_source",
    "rule_id",
    "merchant_display",
    "merchant_display_source",
    "user_note",
    "excluded_reason",
    "excluded_note",
    "excluded_at",
    "my_share_minor",
    "share_label",
    "reimbursable",
    "account_id",
    "date",
    "time",
    "amount_minor",
    "currency",
    "merchant",
    "description_raw",
];

/// Tables whose rows are a logged field's value (split, tags, links).
const LOGGED_TABLES: &[&str] = &["transaction_split", "transaction_tag", "transaction_link"];

/// Every production function that writes a logged field, and why that is
/// logged or isn't an edit. `(file under crates/, fn, why)`.
const LOG_WRITERS: &[(&str, &str, &str)] = &[
    (
        "core/src/change.rs",
        "write_field",
        "Recorder::finish logs each item; undo logs each restore",
    ),
    ("core/src/change.rs", "write_links", "as write_field"),
    (
        "core/src/split.rs",
        "clear",
        "only change::write_field calls it",
    ),
    (
        "core/src/exclusion.rs",
        "exclude_in",
        "change_log::track (exclude) or a change batch (exclude_with_batch)",
    ),
    (
        "core/src/exclusion.rs",
        "include_again",
        "change_log::track",
    ),
    (
        "core/src/manual.rs",
        "replace",
        "change_log::append: details and category (for update and update_in)",
    ),
    (
        "core/src/manual.rs",
        "create_with_note",
        "an insert: a new row, not an edit",
    ),
    (
        "core/src/inbox/approve.rs",
        "unlink_and_restore",
        "change_log::track (undo_refund_linked and undo_approval's refund link)",
    ),
    (
        "core/src/inbox/approve.rs",
        "restore",
        "only unlink_and_restore calls it",
    ),
    (
        "core/src/link.rs",
        "create_in",
        "edit::link (recorder); approve and link_as_refund (track)",
    ),
    (
        "core/src/link.rs",
        "confirm_in",
        "edit::confirm_links (recorder)",
    ),
    (
        "core/src/link.rs",
        "reject_in",
        "edit::reject_links (recorder)",
    ),
    (
        "core/src/link.rs",
        "set_sharing_in",
        "edit::set_sharing (recorder)",
    ),
    (
        "core/src/link.rs",
        "set_line_share",
        "no production caller: unlogged, pub(crate), tests only (SLI-227); a line's \
         share is logged through edit::set_split",
    ),
    (
        "core/src/link.rs",
        "rename_label_in",
        "edit::rename_person (recorder)",
    ),
    (
        "core/src/link.rs",
        "insert_suggestion",
        "link suggestions coming and going: not an edit",
    ),
    (
        "core/src/link.rs",
        "clear_suggestions",
        "link suggestions coming and going: not an edit",
    ),
    (
        "core/src/link.rs",
        "prune_suggestions",
        "link suggestions coming and going: not an edit",
    ),
    (
        "core/src/link.rs",
        "release_inflow",
        "link suggestions coming and going: not an edit",
    ),
    (
        "core/src/merchant.rs",
        "recompute",
        "derived: an alias renaming rows",
    ),
    (
        "core/src/rule/store.rs",
        "delete_in",
        "a deleted rule's ID cleared: not a field value",
    ),
    (
        "core/src/tag.rs",
        "delete",
        "a deleted tag unlinked from every row",
    ),
    (
        "core/src/import/supersede.rs",
        "mark_superseded",
        "a row a correction replaced",
    ),
    (
        "core/src/removal.rs",
        "remove",
        "a row a correction replaced",
    ),
];

/// How a [`LOG_WRITERS`] reason starts for a writer no production code
/// calls: one that may not be `pub` and that nothing outside tests calls.
const NO_PRODUCTION_CALLER: &str = "no production caller";

/// Public functions that change a logged field without logging it: `(file
/// under crates/, fn, writes directly)`. They are the unlogged public link
/// writers with no production caller: follow-up SLI-227. Only `delete` has
/// SQL of its own the scan sees; the others write through a `*_in`
/// function [`LOG_WRITERS`] lists (logged there by their other callers). A
/// direct write that appears in one not marked as writing directly fails,
/// as does one that is no longer declared.
const KNOWN_UNLOGGED: &[(&str, &str, bool)] = &[
    ("core/src/link.rs", "create", false),
    ("core/src/link.rs", "confirm", false),
    ("core/src/link.rs", "reject", false),
    ("core/src/link.rs", "set_sharing", false),
    ("core/src/link.rs", "rename_label", false),
    ("core/src/link.rs", "delete", true),
];

/// Whether a source file holds only tests (by the workspace's naming).
fn is_test_file(path: &Path) -> bool {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("");
    name == "tests.rs"
        || name == "testing.rs"
        || name == "test_ledger.rs"
        || name.ends_with("_tests.rs")
        || path.components().any(|part| part.as_os_str() == "tests")
}

/// `text` up to its inline test module, if it has one.
fn without_test_module(text: &str) -> &str {
    let mut search = 0;
    while let Some(at) = text[search..].find("#[cfg(test)]") {
        let at = search + at;
        let rest = text[at + "#[cfg(test)]".len()..].trim_start();
        if rest.starts_with("mod ") && rest.lines().next().is_some_and(|line| line.ends_with('{')) {
            return &text[..at];
        }
        search = at + 1;
    }
    text
}

/// The name of the last `fn` declared before `at`.
fn enclosing_fn(text: &str, at: usize) -> String {
    let before = &text[..at];
    let mut name = String::new();
    for (index, _) in before.match_indices("fn ") {
        let prior = before[..index].chars().next_back();
        if prior.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_') {
            continue;
        }
        name = before[index + 3..]
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect();
    }
    name
}

/// Each statement in `text` that writes a logged field: its offset.
fn logged_writes(text: &str) -> Vec<usize> {
    let mut found = Vec::new();
    for update in ["UPDATE \\\"transaction\\\"", "UPDATE \"transaction\""] {
        for (at, _) in text.match_indices(update) {
            let statement = &text[at..(at + 400).min(text.len())];
            let set = statement.split("WHERE").next().unwrap_or(statement);
            if LOGGED_COLUMNS.iter().any(|column| has_word(set, column)) {
                found.push(at);
            }
        }
    }
    for table in LOGGED_TABLES {
        for verb in [
            "INSERT INTO ",
            "INSERT OR IGNORE INTO ",
            "INSERT OR REPLACE INTO ",
            "DELETE FROM ",
            "UPDATE ",
        ] {
            for (at, _) in text.match_indices(&format!("{verb}{table}")) {
                let end = at + verb.len() + table.len();
                if !text[end..].starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_') {
                    found.push(at);
                }
            }
        }
    }
    found.sort_unstable();
    found
}

/// Checks the logged writes in `files` (path under `crates/`, text)
/// against `writers` and `known` (as [`LOG_WRITERS`] and
/// [`KNOWN_UNLOGGED`]). Returns the writes neither allows, and the entries
/// that are stale: a writer that no longer writes, a known function that is
/// no longer declared or no longer writes when marked as writing directly.
fn check_log_writers(
    files: &[(String, String)],
    writers: &[(&str, &str, &str)],
    known: &[(&str, &str, bool)],
) -> (Vec<String>, Vec<String>) {
    let mut unknown = Vec::new();
    let mut seen = Vec::new();
    for (file, text) in files {
        let text = without_test_module(text);
        for at in logged_writes(text) {
            let function = enclosing_fn(text, at);
            let line = text[..at].lines().count();
            let listed = writers
                .iter()
                .any(|(f, name, _)| f == file && *name == function)
                || known
                    .iter()
                    .any(|(f, name, direct)| f == file && *name == function && *direct);
            if listed {
                seen.push((file.as_str(), function));
            } else {
                unknown.push(format!("crates/{file}:{line}: in `{function}`"));
            }
        }
    }
    let wrote = |file: &str, name: &str| seen.iter().any(|(f, n)| *f == file && n == name);
    let declared = |file: &str, name: &str| {
        files
            .iter()
            .any(|(f, text)| f == file && text.contains(&format!("pub fn {name}(")))
    };
    let mut stale: Vec<String> = writers
        .iter()
        .filter(|(file, name, _)| !wrote(file, name))
        .map(|(file, name, _)| format!("crates/{file}: `{name}` no longer writes"))
        .collect();
    stale.extend(
        known
            .iter()
            .filter(|(file, name, direct)| !declared(file, name) || (*direct && !wrote(file, name)))
            .map(|(file, name, _)| format!("crates/{file}: `{name}` is gone or no longer writes")),
    );
    (unknown, stale)
}

/// The [`LOG_WRITERS`] entries marked [`NO_PRODUCTION_CALLER`] that are
/// `pub` or that production code in `files` calls: what it finds.
fn check_uncalled_writers(
    files: &[(String, String)],
    writers: &[(&str, &str, &str)],
) -> Vec<String> {
    let mut found = Vec::new();
    let uncalled = writers
        .iter()
        .filter(|(_, _, why)| why.starts_with(NO_PRODUCTION_CALLER));
    for (file, name, _) in uncalled {
        let call = format!("{name}(");
        for (path, text) in files {
            if path == file && text.contains(&format!("pub fn {call}")) {
                found.push(format!("crates/{path}: `{name}` is pub"));
            }
            let text = without_test_module(text);
            for (at, _) in text.match_indices(&call) {
                let prior = text[..at].chars().next_back();
                let other_name = prior.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
                if !other_name && !text[..at].ends_with("fn ") {
                    let line = text[..at].lines().count();
                    found.push(format!("crates/{path}:{line}: calls `{name}`"));
                }
            }
        }
    }
    found
}

/// SLI-174 F2: a new production write to a logged field fails here until
/// it is logged (`change_log`) and listed in [`LOG_WRITERS`], or listed with
/// why it isn't an edit. The unlogged public link writers are listed by
/// name in [`KNOWN_UNLOGGED`]. A listed entry that is stale fails too, so
/// the lists stay true.
#[test]
fn every_write_to_a_logged_field_is_a_known_writer() {
    let files: Vec<(String, String)> = sources(&["core", "app", "import"])
        .into_iter()
        .filter(|(path, _)| !is_test_file(path))
        .map(|(path, text)| {
            let file = path
                .strip_prefix("crates")
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            (file, text)
        })
        .collect();
    let (unknown, stale) = check_log_writers(&files, LOG_WRITERS, KNOWN_UNLOGGED);
    fail_if_any(
        "A write to a field the change log covers (SLI-174). Log it in the same DB \
         transaction (`Recorder::finish`, `change_log::track` or `append`) and add the \
         function to LOG_WRITERS, or add it there with why it is not an edit.",
        unknown,
    );
    fail_if_any(
        "LOG_WRITERS or KNOWN_UNLOGGED names a function that is gone or no longer \
         writes a logged field.",
        stale,
    );
    fail_if_any(
        "A LOG_WRITERS entry says it has no production caller, but it is pub or \
         production code calls it: log that path and say so in its reason.",
        check_uncalled_writers(&files, LOG_WRITERS),
    );
}

/// The lists' rules: a known function may write only when marked as
/// writing directly, any other writer fails, and a stale entry fails.
#[test]
fn the_known_writer_lists_allow_only_what_they_name() {
    let link = |create_body: &str| {
        vec![(
            "core/src/link.rs".to_owned(),
            format!(
                "pub fn create(db: &mut Database) {{ {create_body} }}\n\
                 pub fn delete(db: &mut Database) {{ \"DELETE FROM transaction_link WHERE id = ?1\" }}\n\
                 pub(crate) fn create_in(conn: &Connection) {{ \"INSERT INTO transaction_link\" }}\n"
            ),
        )]
    };
    let writers = [("core/src/link.rs", "create_in", "logged by its callers")];
    let known = [
        ("core/src/link.rs", "create", false),
        ("core/src/link.rs", "delete", true),
    ];
    let names = |found: Vec<String>| -> Vec<String> {
        found
            .iter()
            .map(|line| line.rsplit('`').nth(1).unwrap_or_default().to_owned())
            .collect()
    };

    // As listed: nothing to report.
    let (unknown, stale) = check_log_writers(&link("create_in(db)"), &writers, &known);
    assert_eq!((unknown, stale), (vec![], vec![]));
    // A known function that gains a write of its own fails.
    let (unknown, _) = check_log_writers(
        &link("\"UPDATE transaction_link SET status = 'confirmed'\""),
        &writers,
        &known,
    );
    assert_eq!(names(unknown), ["create"]);
    // So does a writer on neither list.
    let mut files = link("create_in(db)");
    files[0]
        .1
        .push_str("pub fn rogue() { \"DELETE FROM transaction_link\" }\n");
    let (unknown, _) = check_log_writers(&files, &writers, &known);
    assert_eq!(names(unknown), ["rogue"]);
    // A listed function that is gone, or stopped writing, is stale.
    let gone = [("core/src/link.rs", "rename_label", false)];
    let (_, stale) = check_log_writers(&link("create_in(db)"), &writers, &gone);
    assert_eq!(stale.len(), 1, "{stale:?}");
    let (_, stale) = check_log_writers(
        &link("create_in(db)"),
        &[("core/src/link.rs", "confirm_in", "gone")],
        &known,
    );
    assert_eq!(stale.len(), 1, "{stale:?}");

    // A writer with no production caller: not pub, and nothing calls it.
    let quiet = [("core/src/link.rs", "line", "no production caller: tests")];
    let file = |text: &str| vec![("core/src/link.rs".to_owned(), text.to_owned())];
    let defined = "pub(crate) fn line(db: &mut Database) {}\nfn other_line(x: u8) {}\n";
    assert!(check_uncalled_writers(&file(defined), &quiet).is_empty());
    let tested = format!("{defined}#[cfg(test)]\nmod tests {{\n fn t() {{ line(db) }}\n}}\n");
    assert!(check_uncalled_writers(&file(&tested), &quiet).is_empty());
    let public = "pub fn line(db: &mut Database) {}\n";
    assert_eq!(check_uncalled_writers(&file(public), &quiet).len(), 1);
    let called = format!("{defined}fn edit() {{ link::line(db) }}\n");
    assert_eq!(check_uncalled_writers(&file(&called), &quiet).len(), 1);
}

#[test]
fn the_logged_write_scan_sees_what_it_looks_for() {
    let code = "fn edit() {\n conn.execute(\"UPDATE \\\"transaction\\\" SET user_note = ?1 \
                WHERE id = ?2\");\n}\nfn other() {\n conn.execute(\"DELETE FROM \
                transaction_tag WHERE tag_id = ?1\");\n conn.execute(\"UPDATE \
                \\\"transaction\\\" SET batch_id = NULL WHERE user_note IS NULL\");\n \
                conn.execute(\"DELETE FROM transaction_tags\");\n}\n\
                #[cfg(test)]\nmod tests {\n fn t() { \"DELETE FROM transaction_split\" }\n}\n";
    let code = without_test_module(code);
    let found: Vec<String> = logged_writes(code)
        .into_iter()
        .map(|at| enclosing_fn(code, at))
        .collect();
    assert_eq!(found, ["edit", "other"]);
    // Each column of a manual row's details is a logged write on its own;
    // the derived normalized description isn't.
    for column in [
        "account_id",
        "date",
        "time",
        "amount_minor",
        "currency",
        "merchant",
        "description_raw",
    ] {
        let update = format!("UPDATE \"transaction\" SET {column} = ?1 WHERE id = ?2");
        assert_eq!(logged_writes(&update).len(), 1, "{column}");
    }
    let derived = "UPDATE \"transaction\" SET description_normalized = ?1 WHERE id = ?2";
    assert!(logged_writes(derived).is_empty());
}
