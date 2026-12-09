# Bank presets

## Add a bank in four steps

You can add a bank by editing TOML and running one test command, without writing Rust.
Run commands inside the dev shell (the project [`README.md`](../README.md) →
"Development").

1. Copy [`uk/monzo.toml`](uk/monzo.toml) to `presets/<region>/<bank>.toml` and edit it
   to match your bank's CSV export. Monzo is the reference preset, so keep its comments
   as a guide. "Where a preset goes" names the regions and file names, and "Fields"
   lists every key.
2. Add a fixture at `fixtures/presets/<region>/<bank>.*`, with the same name as the
   preset and any extension. It must be synthetic, or a real export fully redacted:
   fake merchants, IDs, amounts, notes and addresses, with the real headers, formats and
   quirks kept. Never commit real bank data ([`fixtures/README.md`](../fixtures/README.md),
   [`AGENTS.md`](../AGENTS.md) → "Personal financial data").
3. Run `ORRE_BLESS_GOLDEN=1 cargo test -p orre-import --test integration preset_golden`. It writes
   the missing golden file, `crates/import/tests/golden/<region>/<bank>.txt`, and never
   overwrites one that exists. Check the file. Then run `cargo test -p orre-import`,
   which checks that the preset loads and imports its fixture.
4. Open a pull request on [GitHub](https://github.com/TheSlimeCompany/orre) with the
   preset, its fixture and its golden file. Every bundled preset ships with a row test,
   like `crates/import/tests/preset_uk_monzo.rs`, that covers the category map and
   sub-account transfers; you don't have to write it, and the maintainer, or an agent
   working for the maintainer, adds it before merge. If you can't finish a preset, an issue asking for
   one is welcome too: include the export's header and the shape of its values (digits
   as `9`, letters as `a`), never real rows.

For OFX and QFX files, see [OFX and QFX](#ofx-and-qfx).

A shipped preset's golden file is a one-way door. Read "Changing a preset" before you
edit a preset that has shipped.


A preset tells Orre how to read one bank's CSV export: which column holds the date,
the amount, the description, and so on. Presets are plain TOML, so you can add a bank
without writing Rust. Every `.toml` file here is compiled into Orre, and the tests
load all of them.

The v0.1 release bundles one CSV preset: Monzo (`uk/monzo.toml`). OFX and QFX files need
no preset; see "OFX and QFX".

## OFX and QFX

Orre reads OFX and QFX files with its built-in importer, so they have no preset here.

- Extensions: `.ofx` and `.qfx`. QFX is OFX with extra Intuit tags.
- One statement per import. A file that holds several statements needs you to choose one.
- When your bank has no OFX or QFX export, the generic CSV mapping still works.

## Where a preset goes

`presets/<region>/<bank>.toml`, one file per bank and account type. Regions are lowercase
letters (`uk`, `us`, `eu`); file names are lowercase letters, digits and hyphens
(`monzo.toml`, `something-credit-card.toml`).

Every preset needs a redacted fixture at `fixtures/presets/<region>/<bank>.csv` (same
name, any extension) that it recognises and imports, and a golden file,
`crates/import/tests/golden/<region>/<bank>.txt`, that freezes each fixture row's dedupe
identity (see "Changing a preset"). Every bundled preset ships with a row test that
covers the category map and sub-account transfers; contributors don't have to write it,
and the maintainer, or an agent working for the maintainer, adds it before merge. Fixtures must be synthetic or
fully redacted: see [`fixtures/README.md`](../fixtures/README.md) and `AGENTS.md` →
"Personal financial data". Never commit a real export.

## Changing a preset

A row's identity for deduplication is its bank ID (`external_id`), else a fingerprint of
its date, amount, currency and description. Editing a preset can move either: which
columns `description` joins, the `date` format, whether `external_id` is mapped (or which
column), `amount` and its sign handling, `decimal`, `row_currency`, and which rows are
read at all (`skip_rows`, `ignore`), since identical rows on one day are numbered in file
order. Rows already in a user's
database were deduplicated under the old identity, so after such an edit the next import
of an overlapping file adds every moved row a second time.

The golden test, `crates/import/tests/preset_golden.rs`, imports every bundled preset's
fixture and compares each row's external ID and fingerprint, in file order, with its
golden file. A change that moves either **needs a new preset ID** (a new preset, with its
own file, fixture and golden file) rather than an edited golden file. Changes that leave
every identity alone (a category map entry, a name, a pot rule) keep the ID and
the golden file as they are. Don't regenerate or edit a golden file to make a failure go
away.

To create the golden file of a new preset, add its fixture, then run
`ORRE_BLESS_GOLDEN=1 cargo test -p orre-import --test integration preset_golden`. It writes only
the golden files that are missing and never overwrites one. Check the file, and commit it
with the preset. A preset with no golden file fails the test.

## Presets saved from the app

Orre's Import window can save a column mapping as a preset ("Save as preset…", M3.5).
Those live in Orre's data folder, never in this repository:
`<data dir>/presets/<region>/<bank>.toml` (`~/.local/share/orre/presets` on Linux,
`~/Library/Application Support/Orre/presets` on macOS, or under `ORRE_DATA_DIR`). They
are written in this format, so one can be contributed here as it is: add its redacted
fixture and test as below. "Save a copy…" writes the same file wherever you choose. A
saved preset can't reuse a bundled preset's ID, and one that doesn't load is skipped with
a warning. Its category map starts empty; add one by hand.

## Example

The Monzo preset, [`uk/monzo.toml`](uk/monzo.toml), is the reference: copy it when
adding a bank, comments and all. Its fixture is
[`fixtures/presets/uk/monzo.csv`](../fixtures/presets/uk/monzo.csv) and its tests are in
`crates/import/tests/preset_uk_monzo.rs`. Without the comments it reads:

```toml
id = "uk-monzo"                    # stable forever: it's recorded on every import
name = "Monzo"                     # what the user sees
region = "uk"                      # must match the directory
currency = "GBP"                   # the account's ISO 4217 currency

encoding = "utf-8"                 # optional, default "auto"
delimiter = ","                    # optional, detected when left out
skip_rows = 0                      # optional, lines before the header
header = true                      # optional, whether the file has a header row
multiline_fields = true            # optional, whether quoted fields can hold line breaks

external_id = { column = "Transaction ID" }
date = { column = "Date", format = "%d/%m/%Y" }
time = { column = "Time", format = "%H:%M:%S" }
amount = { column = "Amount" }
decimal = "."
row_currency = { column = "Currency" }
original_amount = { column = "Local amount", currency_column = "Local currency" }
merchant = { column = "Name" }
description = { column = "Description" }
source_category = { column = "Category" }
source_type = { column = "Type" }
note = { column = "Notes and #tags" }
ignore = ["Emoji", "Address", "Receipt", "Category split", "Money Out", "Money In"]

[category_map]                     # the bank's category -> Orre's category key
"Groceries" = "food.groceries"
"Eating out" = "food.eating_out"
"Savings" = "transfer.savings"
# … and the rest of Monzo's built-in categories that map cleanly
```

## Fields

Unknown keys are an error, so a typo fails loudly instead of being ignored.

### About the preset

| Key | Required | Meaning |
|---|---|---|
| `id` | yes | `<region>-<bank>`, optionally followed by more: `uk-monzo` or `uk-monzo-current` for `uk/monzo.toml`. Lowercase letters, digits and single hyphens. **Never change it once shipped**: import batches record it |
| `name` | yes | Shown when choosing a preset |
| `region` | yes | The directory the file is in |
| `currency` | yes | The account's ISO 4217 code. Every amount is read in it |

### Reading the file

| Key | Default | Meaning |
|---|---|---|
| `encoding` | `"auto"` | `"auto"` (a byte order mark, otherwise UTF-8), `"utf-8"`, `"utf-16le"`, `"utf-16be"`, `"windows-1252"` (also reads Latin-1) or `"iso-8859-15"`. Orre never guesses: an export that isn't UTF-8 must say so here |
| `delimiter` | detected | `","`, `";"`, `"\t"` or `"\|"`. State it if detection could tie |
| `skip_rows` | `0` | Lines before the header (an account summary), counted as lines in the file: a summary cell with a line break inside its quotes is two. A count that ends inside such a cell fails the file |
| `header` | `true` | Whether the first line after `skip_rows` names the columns |
| `multiline_fields` | `false` | Whether the export puts line breaks inside quoted fields (a note over several lines). Leave it off otherwise: a row over several lines is then flagged, since it usually means a stray quote has swallowed the rows after it. A quote still open at the end of the file is flagged either way |
| `decimal` | `"."` | The decimal mark: `"."` for `1,234.56`, `","` for `1.234,56` |

### Columns

A column is its header name (`"Date"`, matched exactly after trimming spaces) or, when
`header = false`, its position counted from 1 (`1` is the first column).

| Key | Required | Form |
|---|---|---|
| `date` | yes | `{ column = …, format = "%d/%m/%Y" }`. A `strftime` format; it may include a time. Every value must read back exactly, so `%d/%m/%Y` refuses `1/11/2026` (use `%-d/%-m/%Y`). Time zones aren't supported |
| `time` | no | `{ column = …, format = "%H:%M:%S" }`. Overrides any time in the date |
| `amount` | yes | `{ column = … }` for one signed column (negative is money out), or `{ debit = …, credit = … }` for money-out / money-in columns. Add `signs = "signed"` when those already carry a sign; the default `"unsigned"` expects positive amounts. Prefer the signed column when an export has both |
| `description` | yes | `{ column = … }`, or `{ columns = [ … ] }` to join several with a space |
| `merchant` | no | `{ column = … }`. The bank's cleaned-up merchant name |
| `external_id` | no | `{ column = … }`. The bank's own transaction ID, used first for deduplication |
| `source_category` | no | `{ column = … }`. The bank's category (needed for `category_map`) |
| `source_type` | no | `{ column = … }`. "Card payment", "Direct debit", … |
| `row_currency` | no | `{ column = … }`. A per-row currency code; rows in another currency than `currency` are flagged |
| `original_amount` | no | `{ column = …, currency_column = … }`. The amount in the currency spent abroad |
| `note` | no | `{ column = … }`. The note the user wrote in the bank's app |
| `balance` | no | `{ column = … }`. The running balance after each row |

### Columns not read

`ignore = [ … ]` lists header columns the preset deliberately doesn't read. When a file
has a column that's neither read nor ignored (a bank added one), Orre can say so in the
import preview rather than leave it out silently. Needs `header = true`.

### Categories

`[category_map]` maps the bank's category names (as in `source_category`, matched
exactly, case included) to Orre's category keys: one or two parts of lowercase
letters, digits and `_`, joined by a dot (`food.groceries`, `transfer`). Map only to
the default categories listed in `docs/ARCHITECTURE.md` → "Categories" (a test checks
it): they are the ones every Orre database has. Map a bank category to a group
(`travel`) when no subcategory fits. Unmapped categories are left for rules or the user.

### Sub-accounts

`[sub_account_transfer]` recognises transfers between the account and its pots (Monzo
Pots), so each one is also recorded on the pot as a confirmed transfer:

```toml
[sub_account_transfer]
kind = "pot"                                      # the only kind so far
when = { column = "Type", is = "Pot transfer" }   # exact value, case included; the row's value is trimmed
key = { column = "Description" }                  # what identifies the pot: its stable ID at the bank
name = { column = "Name" }                        # optional: what a new pot is called
category = "transfer.savings"                     # optional: every pot transfer's category
```

Pots are found by `key`, matched exactly; a new key creates a pot under the account
imported into, named from `name` (else the key). Use the bank's stable ID for the pot
when the export has one: then a renamed pot stays one pot. Monzo's export has none, so
its preset keys by name, and a pot renamed in the app becomes a new pot in Orre
(`docs/ARCHITECTURE.md` → "Decision record: sub-accounts", point 8). A matching row
with an empty key is flagged. `category` (a default category key) goes on every
matching row ahead of `[category_map]`, for banks that file pot transfers under a
category shared with other rows. The columns count as read, so don't list them in `ignore`. Unknown keys are
refused, and positions count from 1. Starling Spaces and Revolut Vaults will be new
`kind`s.
