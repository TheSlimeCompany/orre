# DESIGN.md — Orre 0.2 visual design system

Orre 0.2 is dark, calm and sparse: three places in a narrow sidebar, one blue accent, one
typeface in two weights, hairlines instead of boxes, and words beside every colour that
means something. It takes its language from the Paper file "Monetu — Interface", with
Monetu's branding stripped.

Architecture and product decisions live in [`ARCHITECTURE.md`](ARCHITECTURE.md); this file
covers how the app looks and feels. The product direction is [`VISION.md`](../VISION.md).

## While 0.1 still ships

The app still draws the v0.1 system until the Orre Redesign issues (SLI-152 to SLI-160)
land. Until then:

- The v0.1 spec is [`DESIGN-0.1.md`](DESIGN-0.1.md). Fix a v0.1 screen against that file,
  not this one.
- Code and docs that cite `DESIGN.md` → "…" for a section that isn't in this file mean
  `DESIGN-0.1.md`. When an implementation issue rebuilds a screen, it points those
  citations at this file's sections.
- The app's theme module (`crates/app/src/theme/tokens.rs`) and its drift test still
  follow the v0.1 export in `design/tokens.json`. The 0.2 export is in `design/0.2/`. The
  issue that moves the theme to 0.2 moves that export up to `design/`, replacing v0.1's.

## Source of truth

| | |
|---|---|
| Tool | [Paper](https://paper.design), read and written via the Paper MCP server |
| File | **Orre 0.2**: <https://app.paper.design/file/01M96BW4NX5DV7265JGQA72AN6> (file ID `01M96BW4NX5DV7265JGQA72AN6`). Created 2026-12-06 for SLI-142; all 0.2 design work happens here |
| Pages | **Design system** (`p-1-0`): Foundations, Category row · budget target tick, Nav · three items, Buttons, Inputs, Ledger row, Review sheet, Empty state, Nav · AI access off (SLI-175), each 1440 wide. Screen pages, each with its state artboards and a rules sheet: **Home** (`p-2-0`, SLI-143), **Ledger** (`p-3-0`, SLI-144), **Review** (`p-4-0`, SLI-145), **Accounts** (`p-5-0`, SLI-146), **Settings · MCP** (`p-6-0`, SLI-147), **Import** (`p-7-0`, SLI-148, SLI-177), **Empty & errors** (`p-8-0`, SLI-149), **Since 0.1** (`p-9-0`, SLI-150), **Backups** (`p-A-0`, SLI-161), **Categories & names** (`p-B-0`, SLI-176) |
| Tokens | 128, content hash `29569a40` (see "Tokens") |
| Token snapshot | [`design/0.2/tokens.json`](../design/0.2/tokens.json) and [`design/0.2/tokens.css`](../design/0.2/tokens.css), exported from the Orre 0.2 file on 2026-12-06 (hash `29569a40`). `tokens.json` keeps each token's Paper description |
| Reference | **Monetu — Interface** (`01M90YVHKJ9PDCN2PXGFBKKBH7`), the language 0.2 is drawn from. Read it for detail; never edit it |
| v0.1 record | The **Orre** file (`01M6YH440YAX6H5H322ZX4JYC9`, page "Old Design") and [`DESIGN-0.1.md`](DESIGN-0.1.md). Never add 0.2 tokens to the old file: Paper tokens are file-wide and the names clash |

**Rules**

1. Paper wins. If this file and the Orre 0.2 file disagree, Paper is right: update this
   file and re-export the tokens.
2. Don't invent values. Use the tokens; a value Paper doesn't have gets designed in Paper
   first. Motion, shadows and border widths have no Paper token type, so this file is
   their source.
3. Code references tokens by name, never raw hex or px literals outside the theme module.
   Where a Paper specimen typed a literal that equals a token (a 32px nav item is
   `--spacing-row`, a 36px category row `--spacing-row-category`), code uses the token.
4. New or changed Paper tokens: re-run the Paper MCP `get_tokens` export (json and css)
   from the Orre 0.2 file into `design/0.2/` (into `design/` once the theme has moved),
   and update the tables below in the same change.

## Character

- **Dark only.** A near-black ground, a slightly lighter sidebar, raised surfaces one step
  up. There is no light theme.
- **Three places.** Home, Ledger and Accounts. Review is a sheet, Settings a dialog,
  Import an action. A fourth place is a design change, not a variant.
- **Hairlines, not shadows.** Things are separated by 1px hairlines. Shadows only lift
  what floats: popovers and sheets.
- **One accent, one meaning.** Blue (`accent`) means the next step, focus and selection.
  `attention` means the user is needed, `broken` means something failed or will be
  destroyed. Everything else is greyscale, plus desaturated category swatches.
- **One face, two weights.** Inter at 400 and 500, tabular figures everywhere. JetBrains
  Mono appears only for code a user copies and the ORRE wordmark.
- **Words carry meaning, colour confirms it.** No state is shown by colour alone: a
  passed target says "£36 over", an uncategorised row says "Uncategorised".

## Design principles

Distilled from Don Norman's *The Design of Everyday Things* and related work (research,
30 Nov 2026), proposed by Pablo (Design), and carried into 0.2 with the token names
updated. Accepted by Lorre on 7 Dec 2026.

1. **Show, then commit.** Show what Orre understood before committing, and what changed
   after. Nothing about money changes silently.
2. **Traceable and reversible.** Every change can be traced and reversed. Anything
   irreversible (restore, revoke, delete) names exactly what it affects.
3. **Orre absorbs the complexity.** Backups, transfers and parsing are Orre's job, not the
   user's.
4. **AI within visible limits.** AI clients act only within access the user can see and
   revoke, and their changes are all-or-nothing, attributed to the client by name, and
   never wider than granted. MCP lives in Settings; no screen grows an AI entry point
   without a concrete user moment to show.
5. **Calm, never concealing.** Bad news is neutral, reachable and never hidden. `broken`
   means failed or can't be undone, nothing else. A figure Orre can't stand behind is
   withheld with words, never shown partial.
6. **Recognition over recall.** Shortcuts, rules and state live on screen. No destructive
   action on a bare key.
7. **Conventions first.** Use platform and finance conventions; invent only where none
   exist. A feature earns its place only if it strengthens local-first, safe AI access, or
   calm.

## Tokens

The Orre 0.2 file holds 128 tokens (hash `29569a40`), exported to
[`design/0.2/`](../design/0.2/). The descriptions below are Paper's; `tokens.json` keeps them
word for word. Contrast ratios are against `surface-hover`, the lightest place text sits:
text needs 4.5:1, a non-text indicator 3:1.

### Colour: grounds, surfaces and lines

| Token | Value | Role |
|---|---|---|
| `--color-ground` | `#020203` | Window ground behind every view; also the fill of text fields, so they read as wells |
| `--color-sidebar` | `#080A0C` | The sidebar (the three-item nav) |
| `--color-surface` | `#121519` | Raised surfaces: cards, sheets, dialogs, popovers, secondary buttons; hovered rows and buttons |
| `--color-surface-hover` | `#181B20` | Current nav item, the focused row in a list, the active popover option, pressed quiet buttons |
| `--color-sheet-footer` | `#111418` | Footer band at the bottom of a sheet, dialog or the Ledger (key hints, save status, Undo) |
| `--color-well` | `#262A31` | Filled well behind a done check, tag chips, the In progress badge |
| `--color-track` | `#22262C` | Empty part of a meter, and the well behind an empty-state icon. Decorative only: never the sole carrier of meaning |
| `--color-hairline` | `#1E2227` | Borders of controls and cards, section rules, the sidebar edge |
| `--color-hairline-soft` | `#17191E` | Row dividers inside tables and lists |
| `--color-hairline-strong` | `#2A2E35` | Border of floating layers (sheets, dialogs, popovers, menus); key caps and the Undo button |
| `--color-highlight` | `rgb(255 255 255 / 6%)` | 1px top inset highlight on raised surfaces (`inset 0 1px 0`) |
| `--color-scrim` | `#020203A8` | Scrim behind a sheet or dialog |
| `--color-window-control` | `#33373E` | Unfocused window controls (macOS only) |

### Colour: text and indicators

| Token | Value | Contrast | Role |
|---|---|---|---|
| `--color-ink` | `#ECEFF3` | 15.0:1 | Primary text and figures |
| `--color-ink-2` | `#C3C9D1` | 10.4:1 | Secondary text: nav labels, unselected values, icons in their active state, the target tick |
| `--color-muted` | `#8A939D` | 5.5:1 | Supporting text: dates, account names, subtitles, idle icons |
| `--color-faint` | `#7C8590` | 4.62:1 | Least text: column heads, key hints, meta. (Monetu's `#7A838E` was 4.49:1, below AA) |
| `--color-shortcut-pressed` | `#808994` | 4.87:1 | A plain shortcut on a pressed secondary or quiet button: 4.51:1 on `hairline`, where `faint` is 4.28:1 |
| `--color-indicator` | `#666E79` | 3.35:1 | Non-text idle indicators only: open checklist ring, empty select box, "not checked" dash. Never text. (Monetu's `#3A3F47` was 1.7:1) |
| `--color-pence` | `#5C646E` | 3.5:1 on ground | Pence in the hero number. Large text (24px and up) only, never body text |

### Colour: accent and status

One meaning each, always with a shape or words beside the colour.

| Token | Value | Role |
|---|---|---|
| `--color-accent` | `#2F6BE6` | The one accent: primary button fill, focused field border, the 2px bar on the focused row, a filled select box. 3.6:1 as an indicator |
| `--color-accent-hover` | `#2862DA` | Hovered primary button. Darker, not lighter, so white text stays above 4.5:1 (lighter blues fall to 4.3:1) |
| `--color-accent-pressed` | `#2357C4` | Pressed primary button |
| `--color-accent-text` | `#6EA2FF` | Accent as text and as the focus ring: links, the Closed badge, "Set target", the focus outline. 6.8:1 |
| `--color-accent-soft` | `#2F6BE638` | Glow around a focused text field (`0 0 0 3px`) |
| `--color-accent-tint` | `#2F6BE61F` | Fill of selected rows; badge fill behind `accent-text` (Closed) |
| `--color-on-accent` | `#FFFFFF` | Text and icons on a solid accent fill. 4.8:1 |
| `--color-on-accent-key` | `#FFFFFF29` | A primary button's 1px top highlight |
| `--color-accent-key` | `#2357C4` | Key-cap fill inside a primary button: the step darker than `accent-hover`, so `on-accent` keys are 6.5:1 at rest and hovered |
| `--color-attention` | `#F2B04A` | Needs the user: uncategorised rows, the open checklist item, spend past a target, a restore that swapped but couldn't open. Always paired with a shape or words |
| `--color-broken` | `#F2645A` | Something failed or will be destroyed: refused restore, unreadable file, failed read or save, destructive action |
| `--color-broken-hover` | `#E5594F` | Hovered destructive button. `on-broken` stays above 5.5:1 |
| `--color-broken-pressed` | `#D24F46` | Pressed destructive button. `on-broken` stays above 4.5:1 |
| `--color-broken-tint` | `#F2645A1F` | Fill behind broken text in an error notice, and the error icon well |
| `--color-broken-edge` | `#F2645A59` | 1px edge of an error notice: `broken` at 35% over `broken-tint` |
| `--color-on-broken` | `#020203` | Text on a solid broken fill (6.7:1; white would be 3.1:1) |

There is no success colour. Done and reconciled are neutral: `ink-2` with a check.

### Colour: category swatches

Desaturated so eight can sit together. The category's name always sits beside its swatch.

| Token | Value | Name | Example category in Paper |
|---|---|---|---|
| `--color-cat-1` | `#8FA7C9` | slate blue | Housing |
| `--color-cat-2` | `#9DBF9E` | sage | Groceries |
| `--color-cat-3` | `#C9A98F` | sand | Transport |
| `--color-cat-4` | `#C98FA4` | rose | Eating out |
| `--color-cat-5` | `#C9C08F` | straw | Bills |
| `--color-cat-6` | `#C2867A` | clay | Shopping |
| `--color-cat-7` | `#8FC4C4` | teal | Health |
| `--color-cat-8` | `#B5BBC2` | pewter | Interest |

### Typography

| Token | Value | Use |
|---|---|---|
| `--font-sans` | `"Inter"` | The only face for UI. Figures use tabular numerals (`tnum`) |
| `--font-mono` | `"JetBrains Mono"` | Code a user copies (config blocks, commands, file paths, flags), system messages under an error, and the ORRE wordmark. 400 only. Never for figures, names or other UI text |
| `--font-weight-regular` | `400` | Everything by default |
| `--font-weight-medium` | `500` | Emphasis: figures, titles, the current nav item, button labels, money in. No heavier weight in the system |

| Size token | Value | Leading token | Value | Tracking | Use |
|---|---|---|---|---|---|
| `--text-key-cap` | 11px | `--leading-key-cap` | 14px | | Glyph inside a key cap. The only text under 12px |
| `--text-meta` | 12px | `--leading-label` | 16px | | Meta: shortcut hints, footers, timestamps, captions |
| `--text-code` | 12px | `--leading-code` | 18px | | JetBrains Mono; at 12 it sits optically with Inter 13 |
| `--text-label` | 13px | `--leading-label` | 16px | | Labels and table cells: ledger rows, controls, column values. With `--leading-body` (18px) for running text |
| `--text-body` | 14px | `--leading-body` | 18px | | Body: nav items, category names, figures in lists, notice titles |
| `--text-title` | 16px | `--leading-title` | 20px | `--tracking-title` −0.01em | Titles: empty-state headline, section titles |
| `--text-wordmark` | 18px | `--leading-wordmark` | 22px | `--tracking-wordmark` 0.08em | The ORRE wordmark |
| `--text-figure` | 20px | `--leading-figure` | 24px | `--tracking-title` | Section figures, sheet and dialog titles, Came in / Went out |
| `--text-key` | 24px | `--leading-key` | 30px | `--tracking-title` | Key figures beside the hero |
| `--text-display` | 36px | `--leading-display` | 44px | `--tracking-display` −0.025em | Display: sheet titles in Paper, the hidden net-worth sentence, an account's balance, Import's row count |
| `--text-display-lg` | 44px | `--leading-display-lg` | 52px | `--tracking-display` | Large display: a second currency beside the net-worth hero |
| `--text-hero` | 84px | `--leading-hero` | 84px | `--tracking-hero` −0.045em | The one hero number on Home, pence in `pence` |

`--tracking-key` (0.04em) is for the month initials under the 12-month chart, which 0.2
cut; nothing uses it now.

### Space

A 4px base with half steps for controls.

| Token | Value | Use |
|---|---|---|
| `--spacing-0_5` | 2px | Gap between stacked nav items |
| `--spacing-1` | 4px | Popover inner padding; the wordmark's mark-to-word gap; tight pairs |
| `--spacing-1_5` | 6px | Label to value inside a filter; label above a field |
| `--spacing-2` | 8px | Icon to label; default small gap; row inline padding in lists |
| `--spacing-2_5` | 10px | Nav icon to label; field inner padding |
| `--spacing-3` | 12px | Category-row column gap; sidebar inset |
| `--spacing-3_5` | 14px | Primary button left padding; sheet footer block padding |
| `--spacing-4` | 16px | Ledger column gap; sidebar block padding |
| `--spacing-5` | 20px | Card inner padding |
| `--spacing-6` | 24px | Register side padding; sidebar group gap |
| `--spacing-8` | 32px | Sheet and dialog side padding; gap between Home sections |
| `--spacing-12` | 48px | Gap above major sections; content side padding |
| `--spacing-16` | 64px | Largest gap |

### Sizes

| Token | Value | Use |
|---|---|---|
| `--spacing-swatch` | 8px | Category swatch (8×8, `radius-swatch`) |
| `--spacing-meter` | 12px | Meter height |
| `--spacing-icon` | 16px | Icon box; checklist ring |
| `--spacing-key-cap` | 18px | Key cap height and min width (20 in a large button) |
| `--spacing-tick` | 20px | Budget target tick height (overhangs the 12px meter by 4px each side) |
| `--spacing-cell-editor` | 26px | In-row editor inside a 32px ledger row; ghost button |
| `--spacing-icon-button` | 28px | Square icon button; list column-head rows |
| `--spacing-control` | 30px | Default control height: buttons, fields, filters, popover options |
| `--spacing-row` | 32px | Ledger row, nav item, check row, list row |
| `--spacing-row-category` | 36px | Category row on Home |
| `--spacing-control-lg` | 36px | Large control: the one primary action of an empty state or sheet |
| `--spacing-row-checklist` | 44px | Closing checklist item; 48px when it is the next one |
| `--spacing-title-area` | 52px | Title area at the top of the main column |
| `--spacing-review-row` | 52px | Two-line row in the review sheet |

### Containers and breakpoints

| Token | Value | Use |
|---|---|---|
| `--container-column-date` | 52px | Ledger date column |
| `--container-column-delta` | 64px | Category row: optional "vs Oct" column |
| `--container-column-figure` | 80px | Category row: figures |
| `--container-column-amount` | 110px | Ledger amount column |
| `--container-column-name` | 112px | Category row: name |
| `--container-column-account` | 140px | Ledger account column |
| `--container-column-category` | 200px | Ledger category column; the meter width |
| `--container-sidebar` | 224px | Sidebar |
| `--container-popover` | 272px | Combobox and menus; Home's accounts list |
| `--container-field` | 280px | Search field in a toolbar |
| `--container-sheet` | 860px | Review sheet and other sheets |
| `--container-column` | 880px | Home's and Accounts' reading column |
| `--container-field-short` | 240px | Short field: the category field in a review row and the rule editor; Name and Tags in the opened ledger row |
| `--container-list` | 576px | A list or panel beside a narrower one: Home's spending list, Accounts' detail |
| `--container-dialog-narrow` | 600px | A dialog over another dialog: Add a client, Connect pi |
| `--container-dialog` | 760px | Dialogs: Settings, Import, Restore, Since 0.1 |
| `--breakpoint-min-window` | 960px | Minimum window width (960×640) |
| `--breakpoint-desktop` | 1440px | Default artboard width |

### Shape and opacity

| Token | Value | Use |
|---|---|---|
| `--radius-swatch` | 2px | Category swatch, attention square |
| `--radius-sm` | 4px | Key caps, menu options, in-row editor, select box, tag chips, Undo button |
| `--radius-md` | 6px | Buttons, fields, nav items, badges |
| `--radius-lg` | 8px | Cards, popovers, notices |
| `--radius-window` | 12px | Window corners; top corners of sheets; dialogs |
| `--radius-full` | 999px | Rings, wells and dots |
| `--opacity-disabled` | 40% | Disabled controls |

## Layout

- **Window:** at least 960×640. The sidebar (224, `sidebar`, hairline right edge) holds
  everything that isn't the view; the main column holds a title area (52) and the view.
- **Sidebar:** 16px block and 12px inline padding, 24px between groups. Top to bottom:
  window controls (macOS only), the wordmark, the three places, then at the foot "Import a
  file" and "Settings" and the status lines ("AI access is off" while the kill switch is
  off, then the storage line). See "Nav".
- **Title area:** 52px, 24px left and 16px right padding, hairline bottom border. Left: the
  month scrubber and the period status. Right: the command field (248×30, `surface`,
  hairline ring, "Search or run a command" and a ⌘K cap). Accounts shows its title and
  status in place of the scrubber.
- **Content:** Home and Accounts centre an 880px column with 32px top and 48px side
  padding, 40px between blocks. The Ledger runs full width. Sheets are 860 wide and rise
  from the bottom with 40px of the window showing above; dialogs are `container-dialog` (760)
  wide and centred.
  Both sit over `scrim`.
- **Columns** come from the container tokens; repeated rows use fixed-width lanes, so a
  missing value leaves its lane empty rather than shifting the row.

## Elevation

Flat by default. Paper has no shadow token type, so these are the only typed values.

| Level | Shadow | Radius | Used on |
|---|---|---|---|
| Raised | `inset 0 1px 0 highlight, inset 0 0 0 1px hairline` | `radius-lg` | Cards, the top card on Home, the "N to review" line, secondary buttons (`radius-md`) |
| Popover | `inset 0 1px 0 highlight, inset 0 0 0 1px hairline-strong, 0 16px 48px #0000008C` | `radius-lg` | Menus, the combobox, the exclude-reason popover |
| Sheet | `inset 0 1px 0 highlight, inset 0 0 0 1px hairline-strong, 0 -24px 64px #0000008C` | top corners `radius-window` | The review sheet, over `scrim` |
| Dialog | `inset 0 1px 0 highlight, inset 0 0 0 1px hairline-strong, 0 24px 64px #0000008C` | `radius-window` | Settings, restore, Since 0.1, over `scrim` |

The drop parts are `v0_2::shadow::POPOVER` (`0 16px 48px #0000008C`) and
`v0_2::shadow::DIALOG` (`0 24px 64px #0000008C`), added in SLI-200; GPUI's blur is half
the CSS blur, and `Shadow::box_shadow` halves it.

Borders are drawn as inset 1px shadows, so they never change a box's size. Other typed
widths: 1.5px for hollow swatches, rings and the empty select box; 2px for the row bar,
focus ring, target tick and tab underline.

## Interaction states

| State | Spec |
|---|---|
| Hover | Rows: `surface`; buttons: one step up (see "Buttons"); an editable ledger cell shows a hairline box |
| Pressed | One step past hover; primary drops its top highlight |
| Keyboard focus (controls) | 2px `accent-text` ring, the same on every focusable control: outside filled and bordered buttons with a 2px gap in the colour behind them (`0 0 0 2px ground, 0 0 0 4px accent-text`; `surface` for the gap inside a dialog), inside borderless ones and nav items (`inset 0 0 0 2px accent-text`). Shown on keyboard focus only |
| Focus (text fields) | 1px `accent` border plus a 3px `accent-soft` glow. Fields have their own edge to light up, so they don't take the ring |
| Focused row (list cursor) | `surface-hover` and a 2px `accent` bar on the left (`inset 2px 0 0 accent`), drawn over the row so content doesn't move. Where J/K and typing act. Ledger, review sheet and category rows |
| Selected | `accent-tint` fill and a filled `accent` select box with an `on-accent` check. Several rows can be selected; one is focused. Selected and focused combine |
| Current (nav) | `surface-hover`, top highlight, medium `ink` label. Not the accent: "you are here", not "selected". With focus, the ring replaces the highlight |
| Disabled | `opacity-disabled` on the whole control, no hover or pressed. In GPUI, paint the composited colours where a label sits on a fill (see "Implementing in GPUI") |

## Motion

Carried over from 0.1: Paper has no motion token type, so this file is the source. The
names are the theme module's (`motion::FAST` …).

| Name | Duration | Use |
|---|---|---|
| `--motion-fast` | 90ms | Hover and pressed colour changes |
| `--motion-base` | 150ms | Switches, segmented controls, popovers and menus in |
| `--motion-slow` | 220ms | Sheets, dialogs, panels opening and closing |

How rows leave the review list, and how the opened ledger row opens, isn't drawn yet; use
these values until Paper says otherwise.

- Easing: `cubic-bezier(0.2, 0, 0, 1)` for entering and moving; exits use
  `cubic-bezier(0.4, 0, 1, 1)` at two-thirds of the duration. No bounce or spring.
- Numbers never count up. No animation on window resize.
- Respect the OS reduced-motion setting: every animation goes to 0ms, fades included.

## Words, figures and keys

**Money**

- Every figure is Inter with tabular numerals (`tnum`), right-aligned in columns. No mono
  figures.
- Money out carries a true minus before the symbol: `−£61.40` (U+2212, never a hyphen; a
  typed minus becomes U+2212). Money in has no sign and is medium weight in lists:
  `£2,840.00`. A difference that can go either way is signed both ways (`+€65.00`,
  `−£18.00`); zero is unsigned (`£0.00`).
- Two decimals and thousands separators, from the user's locale; the currency's minor units
  decide the decimals (JPY shows none). Each amount shows its own currency symbol, and
  currencies are never added together or converted.
- In a field, the symbol is a faint prefix and the number has none (`£` `2,148.36`,
  placeholder `0.00`).
- The hero puts the pence in `pence`: `£412` `.25`.
- Words about a target round to whole pounds: "£35 left", "£36 over".
- Colour never carries the sign. Transfers are muted with the ⇄ icon, because they aren't
  spending.

**Dates and counts**

- Day and short month, no leading zero: `2 Nov`, `29 Nov`. A year only where the context
  doesn't give one: `12 Nov 2026`. Months in titles: `November 2026`.
- Counts are words with their noun: "7 rows", "12 to review", "3 of 4 reconciled".

**Keys**

- Written as the platform shows them: ⌘ on macOS, Ctrl on Windows and Linux. `esc` is
  lower case; single-letter commands are capitals (`R`, `T`, `N`).
- Inside a filled primary button (and the ghost button), the key sits in a key cap at the
  right edge. Everywhere else it is plain faint text after the label. In key-hint lists the
  key is `ink-2` and the action `faint`: **J K** move · **↵** assign and next.
- Letters are commands in lists, so typing a letter never opens an editor.

**Copy**

- Buttons are verbs that say what happens: "Review 12 rows", "Reconcile", "Undo this
  import". Never "OK" or "Submit". A label that opens a further step ends in "…".
- One word per idea: "reconciled" (never "checked to"), "Orre's balance", "Statement" or
  "File balance", "Last call". A checklist item stays a verb: "Check 3 balances against
  your statements".
- Curly quotes and apostrophes. Bank text keeps the bank's case; names and notes are the
  user's.
- Placeholders say what goes there, never "Enter value".
- No cheer, no blame: an empty state states a fact ("Every row in November has a
  category"), never "Great job".
- The product is Orre everywhere. Never Monetu.

## Components

Drawn on the Design system page unless a screen page is named. Sizes are tokens; where a
specimen typed a literal, the token of the same value is given.

### Nav

Three places and a foot, on `sidebar`. A fourth item is a design change (SLI-160).

- **Wordmark:** the Orre mark (18px, `ink`), a 4px gap, then "ORRE" in `font-mono` at
  `text-wordmark` / `leading-wordmark`, 400, `tracking-wordmark`, `ink`. 8px inline and top
  padding.
- **Items** (`spacing-row` 32, 2px apart, `radius-md`, 8px inline padding, 10px gap): a
  16px icon (stroke 1.5), the label in `text-body`, and the shortcut as plain faint text in
  a 24px right-aligned lane. Home ⌘1, Ledger ⌘2, Accounts ⌘3 (Ctrl+1–3 on Windows and
  Linux).

  | State | Fill | Label | Icon |
  |---|---|---|---|
  | Default | none | `ink-2`, 400 | `muted` |
  | Hover | `surface` | `ink` | `ink` |
  | Current | `surface-hover` + top highlight | `ink`, 500 | `ink` |
  | Keyboard focus | `inset 0 0 0 2px accent-text` | as its state | |
  | Current + focus | `surface-hover`; the ring replaces the highlight | `ink`, 500 | `ink` |

- **Foot:** "Import a file" ⌘I and "Settings" ⌘, (same anatomy), then the storage line
  above a hairline (16px top padding): a 13px drive icon and "Stored on this computer" in
  faint meta. It may say "Encrypted" only once database encryption ships (roadmap L.6).
- **AI access off** (SLI-175, board "Nav · AI access off"): while the kill switch in
  Settings → MCP is off, every screen's foot shows "AI access is off" above the storage
  line, under the same hairline. A 24px row, `radius-md`, 8px inline padding, 8px gap: the
  13px crossed-circle icon of the Settings notice and the label in meta, both `ink-2`
  (11.9:1 on `sidebar`), one step above the faint storage line. With it, the status block
  has 12px top padding and a 4px gap, so the label still sits 16px under the hairline.
  Hover: `surface` fill, `ink` label and icon. Keyboard focus: `inset 0 0 0 2px
  accent-text`; Tab reaches it after Settings. Click or ↵ opens Settings on MCP with focus
  on the footer switch; it never flips the switch. The words are always the switch's own
  label, with no counts or client names, and never `attention` or `broken`: off is safe.
  It comes and goes with the switch, with no motion. It is not a place and has no
  shortcut. Accessible name: "AI access is off. Open Settings, MCP".
- **Keys:** Tab reaches the nav, ↑ ↓ move, ↵ opens.
- **Window controls** draw only on macOS (three 12px `window-control` circles, 8px apart);
  on Windows and Linux the system or overlay title bar owns that corner.

### Title area

52px, hairline below. **Month scrubber:** ‹ and › icon buttons (28) around the month
(`text-body`, 500, `ink`), then the period status in muted meta ("In progress · closes 30
Nov"). ‹ is disabled before the first period with rows, › on the current period. Focused,
← and → step months. **Command field:** 248×30, `surface`, hairline ring, `radius-md`, a
14px faint search icon, "Search or run a command" in faint, and a ⌘K cap.

### Buttons

One primary per surface, and only for the next step. Most actions are quiet. All are
`radius-md`, `spacing-control` (30) tall unless stated, label `text-label`. All button
labels: 500.

| Variant | Use | Default | Hover | Pressed |
|---|---|---|---|---|
| Primary | The next step | `accent` fill, `inset 0 1px 0 on-accent-key`; `on-accent` 500 label; padding 14 / 8 with a key cap, gap 10 | `accent-hover` | `accent-pressed`, no highlight |
| Secondary | A standing action on a raised surface ("Reconcile", "Try again", "Back to Backups") | `surface`, raised shadow; `ink` label; padding 12 / 10, gap 8 | `surface-hover` | `hairline` fill, ring only |
| Quiet | **The default.** Most actions | No fill, `inset 0 0 0 1px hairline` (`hairline-strong` on a surface); `ink-2` label | `surface` | `surface-hover` |
| Ghost | Headers, Cancel, Back, Done, Clear selection | No fill or border; `muted` label in `text-meta`, 26 tall, padding 8 / 4 (in dialog footers: `ink-2` `text-label`, 30 tall, padding 10) | `surface`, `ink-2` | `surface-hover` |
| Destructive | The final confirm of something that can't be undone | `broken` fill, `on-broken` 500 label, padding 14, no key cap | `broken-hover` | `broken-pressed` |
| Icon | Close, more, edit, delete | 28 square (`spacing-icon-button`), 16px icon in `muted` | `surface`, `ink` | `surface-hover` |

- **Sizes:** `control` (30, 13px label) everywhere; `control-lg` (36, `text-body` 500
  label, padding 16 / 8, a 20px key cap) only for the one primary of an empty state or a
  sheet.
- **Focus:** the 2px `accent-text` ring, outside filled and bordered buttons with a 2px gap
  in the colour behind the button (`ground`, or `surface` inside a dialog), inside ghost and
  icon buttons. A primary drops its top highlight while focused.
- **Disabled:** `opacity-disabled`, no hover or pressed.
- Prefer an undoable action over a destructive one. Destructive text is `on-broken`, never
  white.
- An icon button needs a tooltip and an accessible name.

### Key cap

18px tall and at least 18 wide (`spacing-key-cap`), 5px inline padding, `radius-sm`, glyph
in `text-key-cap` / `leading-key-cap`, 500. In a primary button: `accent-key` fill,
`on-accent` glyph. Elsewhere: no fill, `inset 0 0 0 1px hairline-strong`, `ink-2` glyph.
In a large button: 20px, glyph at 400.

### Badge

22px, `radius-md`, padding 6 / 8, 5px gap, a 12px icon and a 500 `text-label` word. Always a
word, never a coloured dot alone.

| Badge | Fill | Text and icon |
|---|---|---|
| In progress · Not shown yet | `well` | `ink-2` |
| Closed · Every account reconciled | `accent-tint` | `accent-text` |

### Fields

Fields are wells: `ground` fill, `inset 0 0 0 1px hairline` (`hairline-strong` inside a
dialog), `radius-md`, 30 tall, 10px inline padding, `text-label`.

- **Focus:** `inset 0 0 0 1px accent, 0 0 0 3px accent-soft`.
- **Error:** `inset 0 0 0 1px broken`, and under the field a 12px broken icon and a sentence
  in broken meta that says what to do next ("£36.00 more than Orre has. Check the figure,
  or find the missing rows."). Never colour alone, never a toast.
  The sentence is `field::error_caption_v0_2` (SLI-200). A dialog-level failure that
  isn't about one field, such as the Export dialog's unreadable date, is said in the
  dialog footer's caption lane instead, in place of the normal caption, as
  `field::footer_error_caption_v0_2`: the same 12/16 `broken` with the 12px alert, at
  most two lines, ending in "…" when cut, with the whole text on hover then.
- **Label** above in muted meta, 6px gap; **help** below in faint meta.
- **Money:** right-aligned, tabular, the symbol a faint prefix.
- **Search** (`container-field` 280): a 14px search icon, the placeholder "Search words or
  amounts", and a trailing faint "/" (esc while focused). Filled and blurred, it shows the
  count ("7 rows") and a 20px clear button.
- **Select:** a field with a 14px muted chevron (stroke 1.75), padding 10 / 8.
- **Tags:** chips inside the field: 20 tall, `well`, `radius-sm`, `ink-2` meta.

### Filter

A quiet button that holds a value: 30 tall, padding 10 / 8, 6px gap, the label in faint, the
value in `ink-2`, a 12px muted chevron. **Set:** `surface` fill, raised shadow, the value in
`ink` 500. Focus: the inside ring.

### Cell editor and category combobox

- **Cell editor:** takes the cell's width, `spacing-cell-editor` (26) tall inside a 32px
  row, `radius-sm`, 8px inline padding, offset 9px left so the text stays in its lane. At
  rest, hovering the row shows a hairline box (the cell is editable). Editing: `ground`,
  the field focus ring. ↵ opens it; esc puts the old value back.
- **Combobox:** a popover (`container-popover` 272, `surface`, `radius-lg`, 4px padding,
  popover shadow) 4px under the editor. Options are 30 tall, `radius-sm`, 8px inline
  padding, 8px gap: swatch, name, and a trailing hint. The active option fills
  `surface-hover`; the typed letters are 500 `ink` in each match. Then "New category
  “eat”…" (12px plus), a separator (1px hairline, 4px above and below), "Mark as a
  transfer…" T. A hint strip closes it (hairline above): "↵ assign · ⇥ next uncategorised ·
  esc" in faint meta. For a selection, its top line reads "3 rows to Shopping".

### Choices: segmented control, tabs, chips, radio list, switch

- **Segmented control** (a view switch, e.g. Clients / Access log): `radius-md`, hairline
  ring, 2px padding and gap; items 26 tall, 10px inline padding; the selected item
  `surface-hover`, `radius-sm`, top highlight, `ink` 500; others `muted`, with a faint count.
- **Tabs** (Settings, the import steps): `text-label`, 24px apart, 10px bottom padding. The
  current tab is `ink` 500 with a 2px underline (`inset 0 -2px 0 ink`); others `muted`.
  Steps not reached yet sit at `opacity-disabled` and can't take focus. ← → move between
  tabs.
- **Choice chips:** 30 tall, 10px padding, `radius-md`, `hairline-strong` ring, `ink-2`.
  Chosen: `accent-tint`, `inset 0 0 0 1px accent`, a 14px `accent-text` check, `ink` 500.
- **Radio list:** options in a `radius-lg` hairline box, 12 / 14 padding, `hairline-soft`
  between them; each a 500 title with a faint suffix ("Totals only · aggregate") over a
  muted line. The chosen option fills `surface-hover` with the 2px `accent` bar. Radio 16px:
  chosen is `on-accent` with `inset 0 0 0 5px accent`; empty is `inset 0 0 0 1.5px
  indicator`.
- **Switch** (Settings · MCP): a 32×18 track, `radius-full`, 2px inset, a 14px knob, in a
  36px slot so rows keep one lane. On: `accent` track, `on-accent` knob right; hover
  `accent-hover`. Off: `well` track with a `hairline-strong` ring, `muted` knob left; hover
  `track`. Focus: the outside ring. The knob's side carries the state, never colour alone.
  A switch acts at once and never needs a confirm. Its label sits beside it and its
  accessible name says what it switches ("pi can call Orre"). Use a switch for on/off that
  applies now; use a checkbox for a choice a dialog's primary will apply.
- **Checkbox** (a choice a dialog's primary will apply, e.g. the Export dialog's two
  options; `ui::checkbox`, SLI-200): a 16×16 `radius-sm` box 8px before its label, on the
  left; the whole row (box and label) is clickable. Unchecked: transparent with an inset
  1.5px `indicator` edge, hovered `surface-hover`. Checked: `accent` with a 12px
  `on-accent` check at stroke 2, hovered `accent-hover`, pressed `accent-pressed`.
  Keyboard focus draws the 2px `accent-text` ring 2px outside the box. The row is 30px:
  the label in `ink` 13/16, then a hint after " · " in `muted`. Space and Enter each
  toggle it once, with the toggle's held-key guard.

### Ledger row

One transaction per 32px line, full width.

- **Lanes:** select 16 · date 52 · description fills · category 200 · account 140 · amount
  110; 16px gaps, 24px side padding, `hairline-soft` between rows. Below a 1120px window the
  Account column drops (the account is still in the opened row and the Account filter).
- **Cells:** date `muted`, tabular; description `ink`; category an 8px swatch and the name
  in `ink-2`; account `muted`; amount `ink`, tabular, right-aligned. Column heads are faint
  meta in a 32px header; the sorted one is `ink-2` with a 10px arrow.

| State | Treatment |
|---|---|
| Money in | Amount 500, no sign |
| Uncategorised | Hollow swatch (1.5px `attention` border) and "Uncategorised" in `attention`: the only colour in a calm register |
| Transfer | A 10px ⇄ icon instead of the swatch; category ("Transfer to Savings") and amount in `muted` |
| With note | The note follows the bank text in faint, 10px after it, on the same line |
| Display name | The user's name replaces the bank text in `ink`; the bank text moves to the opened row |
| Hover | `surface`; the empty select box appears (`inset 0 0 0 1.5px indicator`); editable cells show the hairline box |
| Focused | `surface-hover` and the 2px `accent` bar |
| Selected | `accent-tint` and the filled select box |
| Editing | Focused, with the category cell as the cell editor and the combobox under it |
| Excluded | Shown only with the Excluded filter on: date and account `faint`, text `muted`, swatch at half opacity, amount muted and struck through, and a reason tag after the text (18 tall, `radius-sm`, `hairline-strong` ring, muted meta: "Excluded · duplicate of 17 Nov"). Never deleted |

Hidden amounts (privacy) replace figures with a fixed-width mask; rows and columns don't
move.

### Category row and target tick

Home's spending list. A budget is a target, drawn as a tick on the category's meter; there
is no Budgets page.

- **Lanes:** 8px swatch, name 112 (`text-body`, `ink`), meter 200, target 88 (right,
  `text-label`), spent fills (right, `text-body` 500, `ink`). 12px gaps, 8px inline padding
  so the hover fill has room, `spacing-row-category` (36) tall, `hairline-soft` between
  rows. Column heads (28, faint meta): Category · Spent against target · Target · Spent.
- **Meter:** 200×12, 2px segments every 5px: `track` empty, the category's colour filled.
  **One scale per list**: the longest of every row's spent and target fills 200px. Never
  scale a row to its own target, or a £60 overspend and a £600 one look the same.
- **Tick:** 2×20 (`spacing-tick`), `ink-2` (10.4:1), overhanging the meter by 4px each side
  so it reads against fill and track alike, in the gap between segments. Past the target,
  the segments switch to `attention`.
- **Target words, always:** "£35 left" while the month runs, "£35 under" once it has ended,
  "On target", "£36 over", "No target". `muted`; `ink-2` when over; `faint` for No target.
  Spending exactly the target is not a warning; over has no red and no icon.
- **No target:** no tick, so nothing reads as met or missed. Hover or focus on the cell
  shows "Set target" in `accent-text`, which edits it in place.
- **Uncategorised:** last, not a category: hollow `attention` swatch, name and fill in
  `attention`, and a row count ("12 rows") where the target goes. It opens the review sheet.
- **Hover** fills `surface-hover` and the row opens that category in the Ledger; keyboard
  focus adds the 2px `accent` bar.
- A wider list may add a "vs Oct" column (`container-column-delta` 64, faint) after Target.

### Review row and the "N to review" line

- **Review row:** `spacing-review-row` (52), 32px inline padding, 16px gaps: an optional
  16px select box, date (52, muted), two lines (bank text in `ink`, account in muted meta),
  amount (`container-column-amount` 110, right, the Ledger's lane), and a 30-tall category
  field `container-field-short` (240) wide (hollow `attention` swatch,
  "Uncategorised" in muted). Focused: the 2px bar, with the field open on "Type a
  category". Selected: `accent-tint`.
- **"N to review" line:** a raised card, 48 tall, padding 20 / 12: a 16px hollow
  `attention` ring, "12 to review" (500, `ink`), and the primary "Review 12 rows" R. At zero
  it is 44 tall, with a `well` check, "Nothing to review" in muted, "Last import 2 Dec" in
  faint, and no button: it never claims there is something to do. N counts rows that need
  a category and can take one (split rows and confirmed transfer or refund legs are left
  out); it is the same N on Home's close card and Uncategorised row.

### Sheet

Review is a sheet, not a place. It rises from the bottom over `scrim`, `container-sheet`
(860) wide, with 40px of the window showing above and centred in the area right of the
sidebar. `surface`, top corners `radius-window`, the sheet shadow.

- **Header:** padding 20 / 24 / 18 / 32, hairline below. Title in `text-figure` 500, one
  sentence in muted, then on the right any header buttons, the live count (`text-figure`
  500 tabular + "to review" in muted), a 1×20 hairline divider and close (esc).
- **Footer:** 48 tall, `sheet-footer`, hairline above, padding 32 / 24, 20px gap. **Two
  lanes that never swap:** the left says what just happened, with Undo; the right holds what
  you can do next (actions, or key hints in faint meta). Undo lives only in the left lane,
  so it never takes the place of a button that has just gone, and a click or key aimed at
  that button never reaches Undo (SLI-95).
- **Undo:** a 14px icon and the change in `ink-2` meta ("3 rows set to Eating out"), then a
  24px button (`radius-sm`, `hairline-strong` ring, padding 8 / 6): "Undo" in `ink`, "⌘Z"
  in faint. Every change shows it, a one-row change too. It stays until the next change or
  until the sheet closes; there is no timer. Focus returns to the list after a change,
  never to Undo; only ⌘Z or a click on Undo undoes.
- **Selection bar:** the footer while rows are selected: count and total left ("3
  selected" `−£11.66`), actions right (quiet "Set category for 3" ↵, quiet "Make a rule…"
  R, ghost "Clear selection" esc).

### Dialog

Settings, Import, Restore and Since 0.1. Centred over `scrim`, `container-dialog` (760) wide
(`container-dialog-narrow`, 600, for a dialog
over Settings: Add a client, Connect pi), `surface`, `radius-window`, the dialog shadow.

- **Header:** padding 20 / 24 / 18 / 32, hairline below: title in `text-figure` 500, a
  muted subtitle, close (28). Tabs, when the dialog has them, sit under the title.
- **Body:** padding 20–24 top, 32 inline.
- **Footer:** 56 tall, `sheet-footer`, hairline above, padding 32 / 24, 12px gap: a caption
  (what will happen, or what didn't change), then ghost Cancel / Back, then the one
  primary.
- A dialog opened from another replaces it in the same scrim (Restore over Settings);
  Add a client and Connect pi stack a second scrim over Settings.

### Notices

| Notice | When | Treatment |
|---|---|---|
| Broken | Something failed: a refused import or restore | `broken-tint`, `radius-lg`, a 1px `broken-edge` ring, padding 16 / 20 / 18 / 16, 12px gap; a 16px broken icon; title `text-body` 500 `broken`; body `text-label` / `leading-body` `ink-2`; the file or system message in mono, muted |
| Neutral | A fact, not a failure: a header-only file, AI access off | `surface-hover`, `hairline-strong` ring, the same padding; an `ink-2` icon; title in `ink` |
| Attention | Something changed and needs the user: a restore that swapped but couldn't open | `surface-hover`, `inset 2px 0 0 attention, inset 0 0 0 1px hairline-strong`, 18px left padding; a triangle icon and title in `attention` |

A system message (SQLite's, the OS's) appears only in mono under the plain sentence, never
as the sentence, made inert as today (SLI-82), and never holds transaction text.

**Check rows** (the restore checks): 32 tall, `hairline-soft` between, a 16px icon lane.
Passed: `ink-2` check, label `ink`, finding muted. Failed: `broken` cross, label 500
`broken`, finding `ink-2`. Not checked: `indicator` dash, "not checked" in muted. Failed
after the swap: as failed, in `attention`.

### Empty and error block

An icon in a well, one plain sentence of fact, one of what to do, at most one primary. No
illustrations, no cheer, no blame. It sits where the content would be.

- 40px `radius-full` well with an 18px icon (stroke 2): `track` and `ink-2` when empty;
  `broken-tint` and `broken` for an error.
- Title `text-title` 500 `ink`; sentence `text-label` / `leading-body` muted, centred, about
  440 wide; for an error, the system message in mono under it.
- Actions 8px below: the large primary ("Import a file" ⌘I), or quiet buttons when there is
  no single next step ("Search all months" A, "Clear search" esc), or a secondary "Try
  again" ↵ for an error.

| Kind | Where | Rule |
|---|---|---|
| Nothing yet | On `ground`, where the content would be | Says what's missing and the one way to fill it |
| All done | On `surface`, inside a sheet or card that has emptied | States the fact; the primary goes back where the user came from |
| No match | Inside the list it replaces | Echoes the query and what was searched; quiet ways out, never a primary |
| Error | Same place, broken well | Says what failed, in plain words, and what didn't change |

### Settling checklist

Home's top card in the close: a raised card, header "Settling November" (`ink-2` 500) and
"1 of 3 done" (faint). Items have a 16px status circle, 20 / 12 padding, `hairline-soft`
between: done is 44 tall (`well` circle with an `ink-2` check, text muted); the next item
is 48 tall on `surface-hover` with an `attention` ring, `ink` 500 text and the card's one
primary; open items are 44 with an `indicator` ring, `ink-2` text and a quiet button.

### Code

JetBrains Mono 400 at `text-code` / `leading-code`, in `ink` or `ink-2`, for config blocks,
commands, paths, flags and system messages; client names and everything else stay Inter.
Inline, it keeps the line's height. A **code block** is `ground`, `radius-lg`, a
`hairline-strong` ring, a 40px header with the file path and a Copy button (28, `radius-md`,
`hairline-strong` ring, a 14px copy icon, `ink-2` meta), and the code with 12 / 14 padding
and preserved whitespace.

### Drop zone

`ground`, a 1px dashed `hairline-strong` border, `radius-lg`. Full: 232 tall, centred, a
40px `track` well, "Drop a statement here", "CSV, OFX or QFX, as your bank exports it", and
the primary "Choose file…" ⌘O. Compact (after a refused file): one row, 16px padding.

## Screens

Each screen page in Paper holds its states and a rules sheet. What follows is the rules;
the boards are the source for layout and copy.

### Home: the month close (SLI-143, page "Home")

Home is the month close. The period in view decides the state, so nothing is pressed to
close a month. One frame: a top card (when there is one), the hero, then the spending list
(`container-list`, 576) and accounts (272) side by side. What changes between states is the period status,
the hero label, the top card and the target words.

| State | When | Status · hero label | Top card | Target words |
|---|---|---|---|---|
| Nothing imported | No transactions and no accounts | "Nothing imported yet" | The empty state ("No transactions yet", Import a file ⌘I, "No account to set up first…") | |
| First run | The books have rows, but no period has ended yet | "First month · closes 30 Nov" · "So far in November", In progress | "Your first close is 30 November", and quiet "Import October too" ⌘I | "No target" on every row; "Set target" on hover or focus; no tick until a target exists |
| Mid-month | The period in view hasn't ended, and an earlier one has | "In progress · closes 30 Nov" · "So far in November", In progress, "Day 18 of 30 · newest row 16 Nov" | None: the month isn't finished, so nothing is asked of you | "£128 left", "On target", "£36 over", "No target" |
| The close | The period in view has ended. It is closed from that moment; there is no Close button | "Ended 30 Nov · 2 to settle", then "Settled" · "Kept in November", Closed | Settling November, only while something is loose | "£35 under", "On target", "£36 over", "No target" |
| A month with no rows yet | The month has started and nothing dated in it is imported | | "Nothing in December yet" and the newest rows' date in the hero's place, with Import a file ⌘I. Never a £0.00 hero | |

- **Hero:** the label row (muted label, badge, faint freshness line), the figure at
  `text-hero` with the pence in `pence`, then "Came in" and "Went out" at `text-figure`,
  split by a 1px `hairline-strong` rule.
- **Settling** lists only what is still loose: rows without a category, balances not yet
  reconciled at the period's end, and accounts whose rows stop before it. It never blocks
  or reopens the close. Once it is empty the card goes and the status reads "Settled".
- **One primary per surface.** In the close it belongs to the first open item. Mid-month
  and first run have none; the Uncategorised row opens the review sheet.
- **Accounts:** mid-month shows each account's newest row ("Rows up to 16 Nov"), because
  the figures are only as current as the last import. The close shows the balance at the
  period's end and "Reconciled to 31 Oct", the same words as Accounts.
- **Keys:** with the scrubber focused, ← and → step months. Tab order: scrubber, top card
  actions, category rows, accounts.
- **Cut from Monetu's Month:** the 12-month bar strip, account sparklines (Trends is out)
  and Hide amounts.

### Ledger: a register edited in the row (SLI-144, page "Ledger")

A full-width register of the period in view, one 32px line per row, with no side pane. You
correct a row where it sits; nothing is written until you confirm. Toolbar (52: search,
the Account, Category and Excluded filters, then "28 rows · In £3,180.00 · Out £2,151.68"),
the register, and a 40px `sheet-footer` footer.

| Change | Where | Opens with | Confirm | Leave it as it was |
|---|---|---|---|---|
| Category | The category cell becomes the cell editor; the combobox opens under it | ↵ on the focused row, or a click on the cell | ↵ or a click on a choice; ⇥ assigns and moves to the next uncategorised row | esc, J/K, or a click on another row |
| Name, note, tags | The opened row, under the row: your fields in the Description lane, the bank's facts in the Category lane, read only | Space, or a double-click | ↵ or Save: every changed field saves together, as one change | esc or Cancel, closing the row, or moving away. Nothing is written |
| Many rows | The selected rows; the footer becomes the selection bar | X, or a click on the select box; ⇧J / ⇧K extend | "Set category for 3" ↵, through the same combobox | esc clears the selection |
| Exclude | The opened row or the selection; a popover asks for a reason | E | ↵ with a reason; the row stays under the Excluded filter, struck through | esc |

- **Nothing is written until you confirm.** A cancelled, abandoned or failed edit leaves the
  row exactly as it was. A failed save says why in the footer's left lane ("Couldn't save
  the category · nothing changed", a broken icon, quiet "Try again"), shows the old value,
  and keeps your typing in the field.
- **Each confirmed change is one undoable step.** The footer's left says what changed, with
  Undo (⌘Z), as in the review sheet. Home, Accounts and the review sheet show the new value
  at once.
- **The bank's facts are never editable:** date, bank text, amount and account. The opened
  row shows them under "From the bank · not editable" (Text, Posted, Import, History, with
  who changed what, and Undo… on a change to many rows: see "Categories, names and
  history"). To correct one, exclude the row or undo its import. The note field says "AI
  clients never see notes, at any access level."
- **The opened row:** a `surface` panel under the row with the same accent bar, inset to the
  Description lane (124px). Name and Tags (`container-field-short` each), Note (496); the bank lane spans
  Category to Amount. Its foot: quiet "Exclude…" E and "Mark as a transfer…" T on the left;
  "Note changed, not saved", Cancel esc and primary Save ↵ on the right. Tab order: Name,
  Tags, Note, then the buttons.
- **Keys:** J/K or ↑/↓ move, ↵ edits the category, Space opens the row, X selects (⇧J/⇧K
  extend), T marks a transfer, E excludes, / searches, ⌘Z undoes. esc steps back one level:
  combobox, then opened row, then selection. Letters are commands, so typing doesn't open
  the editor.
- **The toolbar's In and Out** add up the rows the filters show and leave transfers out, so
  with no filters they match Home's Came in and Went out. The month is the scrubber, not a
  filter.
- **Search** (/) matches bank text, your name and note, and amounts typed as "10.99". No
  match: the toolbar says "No rows" and the list shows "Nothing in November matches
  “dentist”".
- **At rest the footer** shows each account's newest row ("Newest rows: Current account
  16 Nov · Credit card 14 Nov") and the key hints.
- **A filter that ends the list** closes it with "4 of 28 rows in November match these
  filters." and quiet "Clear filters".
- **Not drawn yet:** the exclude-reason popover, a struck-through row in context, the
  failed-save footer. Compose them from these parts.

#### Bulk-action and undo bars

The bulk-action bar and the undo bar float 24px above the bottom of the table and span its width, 24px in from each edge. Each has two lanes. The bulk bar shows the count on the left and its actions (Categorise, Mark as transfer, Create rule) and ✕ in the right lane. The undo bar shows check, message and Undo in the left lane, and keeps the right lane empty, at least as wide as the bulk actions, with only ✕ at its end. So when one bar replaces the other, Undo never lands where an action was. When space runs short, the undo message takes the remaining width and ellipsizes the category name first; the count and 'set to' always show, and the full text is shown in a tooltip. Other screens (accounts, rules, checks) keep the single centred undo bar.

### Review: the review sheet (SLI-145, page "Review")

Review is a sheet over Home, not a place, and it replaces Inbox. It holds the rows still
without a category, the rules, and the undo for both. It opens from the "N to review" line,
the close card's primary (R) or the Uncategorised row. Header: "Review November", "Give
each row a category. A row leaves the list once it has one.", quiet "Rules" with its count,
the live count, close.

| Change | Where | Opens with | Confirm | Undo |
|---|---|---|---|---|
| One row's category | The row's category field; the row leaves the list once it has one | ↵ on the focused row, or a click on the field | ↵ or a click on a choice; focus moves to the next row | ⌘Z or Undo: the row comes back where it was |
| Several rows | The selected rows; the footer becomes the selection bar | X, or the select box; ⇧J / ⇧K extend | "Set category for N" ↵; the selection clears and the rows leave | All N come back as one step |
| Make a rule | The sheet becomes New rule, with a preview of every row it would change, in any month | R with rows selected (when they agree on one rule), or New rule N in Rules | "Make rule and change N rows" ⌘↵. A row you set yourself changes only if you tick it | The rule goes and every row it changed comes back. esc before confirming saves nothing |
| Edit, reorder, delete | Rules, in the same sheet; "To review" goes back | ↵ edits, ⌥↑ / ⌥↓ reorder, ⌫ deletes | An edit saves once valid and changes new rows only, unless you apply it. A delete keeps the categories it set | The rule comes back in its place |

- **The footer's two lanes** (see "Sheet"): Undo left, next actions right, never swapped.
  ↵, Space and an action's own key (R, E, ⌫) do nothing to Undo, and a key for an action no
  longer shown does nothing at all. Closing the sheet keeps the change; a new selection
  takes the left lane, and ⌘Z still undoes the last change.
- **No button lands where a different one just was.** A reviewed row leaves and the rows
  below close up, but a row's only control is its own category field. A deleted rule
  leaves a struck-through line ("–", the condition and category in faint with a line
  through, "Deleted") until the sheet closes, so the next rule's Delete never slides under
  the pointer.
- **New rule:** "When [Bank text] [contains] [LANTERN COFFEE] on any account, any amount ·
  Then set the category to [Eating out]", then the preview: "Applying it now changes 5
  rows", what they are, the total, each row's change (Uncategorised → Eating out), and a
  tick box "Also change 1 row you set yourself". Footer: "Nothing is saved until you make
  the rule", ghost Cancel esc, primary "Make rule and change 5 rows" ⌘↵.
- **Rules:** numbered rows (44): #, the condition in muted, category, "Decides" (rows it
  decides), and Edit and Delete icon buttons on the focused row only. A rule that can never
  fire says so in `attention`: "Never reached: rule 1 gives these rows a category first".
- **Orre's own suggestions** sit at the top of Rules under "Suggested by Orre", never in
  the footer or over the list, with ghost Dismiss and quiet "Make rule…". Either leaves a
  line in place until the sheet closes. AI clients' suggestions have no place in this sheet
  (SLI-154) and stay reachable with `orre inbox`. Merchant names and categories move to
  Settings, change history to the opened Ledger row ("Categories, names and history").
- **Empty:** when the last row gets its category, the sheet keeps its size and shows "Every
  row in November has a category", "You can still change any of them in the Ledger.
  Uncategorised rows from a later import will show up here.", primary "Back to November"
  ↵; the count reads 0 and the last change keeps its Undo.
- **Keys:** J/K move, X selects, ↵ assigns and moves on, T transfer, R makes a rule from the
  selection, N starts a new rule, ⌘↵ makes it, ⌘Z undoes. esc steps back: combobox, rule
  editor, selection, then the sheet.

### Accounts: net worth only when it's whole (SLI-146, page "Accounts")

Accounts lists every account with Orre's balance and whether it is reconciled. Net worth
sits on top and appears only when every account is reconciled. Until then the space says
why, in words, and the list opens on the account holding it back. Title area: "Accounts"
and "3 accounts · newest rows 30 Nov" in place of the scrubber. Below the net-worth block:
the account list (272) and the selected account's detail (`container-list`, raised).

| State | When | Net worth | Account row | Detail opens on |
|---|---|---|---|---|
| Shown | Every account is reconciled | "Net worth at 30 Nov", badge "Every account reconciled", the figure, then "3 of 3 reconciled" and the oldest check named | A check and "Reconciled to 30 Nov" in muted | The account last selected; quiet "Reconcile again…" |
| Hidden · doesn't match | An account's latest balance check fails | "Net worth", badge "Not shown yet", "Shown once every account is reconciled." in `text-display`, a paragraph, then "2 of 3 reconciled" with every account by name | A broken dot and "Doesn't match at 14 Nov" in `broken` | That account: statement, Orre's balance, difference, why, and the one primary "Show rows near 14 Nov" S |
| Hidden · no balance | An account has no balance at all (a Monzo CSV has none) | As above, the account "has no balance yet" with an `attention` ring | "No balance" for the value; "No balance yet · imported 2 Dec" in `attention` | Why there's no balance, and the one primary "Add a balance…" B |
| Shown · two currencies | Every account is reconciled, in more than one currency | The home currency at hero size, each other currency at `text-display-lg` on the same baseline, each with its own pence; the line says they're never added or converted | Each in its own currency | As Shown; a file's balance reads "File balance", not "Statement" |
| Hidden · two currencies | The pound accounts are reconciled; the euro one doesn't match | As Hidden: no currency shows on its own, not even a complete one | As Hidden | "Show rows near 28 Nov" only: a file's balance is source data, so there's no "Change the statement balance…" |
| No accounts | First run | No net worth block, not even "Not shown yet" | | "No accounts yet", Import a file ⌘I, and "Add it by hand" N for an account with no export |

- **Reconciled** means the account has a balance and its latest check passes. An older
  passing check still counts, and the row names it ("Reconciled to 14 Nov"); rows after it
  don't hide net worth, or it would be hidden most of every month.
- **Never a partial number.** No figure, blur, "£—", or subtotal of the reconciled
  accounts, and no net worth in the window title, the command palette or over MCP while it
  is hidden. Each account keeps its own balance in the list, labelled Orre's balance,
  because you need it to reconcile.
- **Live both ways.** The moment the last account reconciles, the figure replaces the
  sentence on the same screen; if a later import or edit breaks a check, it goes back.
  Showing or hiding writes nothing.
- **What counts:** open accounts only; pots follow their parent; assets and liabilities
  count once valued (their valuation is their balance and is never checked); one figure per
  currency, the home currency (Settings) first, then most accounts first. This replaces
  v0.1's "one net worth rule"; SLI-155 records the decision.
- **The check block** in the detail: a 2px `broken` bar when it doesn't match, `attention`
  when there's no balance, none when it matches; Statement (or File balance), Orre's
  balance and Difference with a word ("Matches", "Doesn't match" in `broken`); a sentence
  that says what may be wrong and "Nothing changes unless you choose." Orre never posts a
  difference for you.
- **Keys:** ⌘3 opens Accounts. ↑ ↓ move through the list. S shows rows near the failing
  date, B adds a balance, N adds an account, E edits.
- **Cut from Monetu's Accounts:** the 12-month balance chart and "Add an adjustment…".

### Settings: a dialog (SLI-147, page "Settings · MCP")

Settings is a dialog, not a place: ⌘, or the sidebar foot opens it over the current screen,
on its last tab. Tabs: **Categories · Merchant names · MCP · Backups · Export · Month start**.
Done (ghost, esc) closes it.

**MCP** lists every client by its `--client` name, what it may read and its last call. Its
footer holds the kill switch.

| State | When | Body | Footer | Primary |
|---|---|---|---|---|
| Clients | At least one client is known, enabled or asking | Clients / Access log, the client table (name and what it added, level select, Last call, switch, …), "Asked to connect", then the where-reads-go note | The kill switch, on: which clients can call | None. "Add a client…" and a request's "Enable…" are quiet |
| Add a client | "Add a client…", or "Add Pi with a local model…" (which picks Pi) | A second dialog: client chips, the name (prefilled, editable, "It isn't a password."), the three levels with Totals only chosen | "Next, Orre shows what to paste into {client}." | "Add {name}" ↵ |
| Connect pi | Right after Add, or "Show setup…" in the client's … menu | The config with the real path to this `orre`, Copy; Pi's extra steps; a model note; "No calls from pi yet" until its first logged call | "pi is on, and may read totals only." | Done ↵ (Change level is ghost) |
| AI access off | The footer switch is off | A neutral notice above the table: no client can read Orre, refusals so far today. Rows keep their switches and levels; Last call reads "Refused 10:44" | "Turn it on and … can call Orre again, at their levels." | None |
| No clients | No client and no request | The empty state ("No AI client can read Orre"), then the note | "No client is enabled, so nothing can call Orre yet." | "Add a client…" N |

- **A client is its `--client` name:** no display name, no "connected now" (Orre only knows
  the last logged call). Its second line says when it was added and what it left. An
  unknown name that calls is listed under "Asked to connect", sees nothing, and is refused
  until Enable… or Ignore.
- **Levels read as words first, id second:** "Totals only · aggregate", "Rows without
  names · pseudonymous", "Rows with names · standard". The CLI, docs and log keep the ids. A
  new client starts at Totals only. Lowering applies to the next call; raising is the user
  acting here.
- **Off keeps, Remove forgets.** The row switch keeps the level. The … menu has "Show
  setup…", "Open its log" and "Remove client…" (a confirm; the log, reports and suggestions
  stay). The footer switch refuses every client's next call and changes no client's switch.
  Off is a safe state, so it is never drawn as an error. Outside Settings, the sidebar
  foot says "AI access is off" while the switch is off (see "Nav").
- **The local-model path is a recipe, not a kind of client.** Orre can't tell where a
  client's model runs, so it stores nothing about it and never labels a row "local". Pi
  with a local model is a chip in Add a client and a link in the where-reads-go note ("Orre
  answers only on this computer. The model decides where it goes next."). Orre ships no
  model and no runner.
- **Nothing here sends anything.** Every change writes the local database only and works
  offline.
- **Keys:** ← → move between tabs; Tab walks the segmented control, Add a client…, each
  row's select, switch and …, the footer switch, then Done. Space flips a focused switch.
- **Cut from Monetu's AI access:** "Connected now", the display name field, and "a client
  asks to read more".

**Categories** and **Merchant names** have their own page ("Categories, names and history"
below). **Backups** has its own page ("Backups and restore" below). Its first-run empty
state and the restore refusals are under "Empty and error states". **Export** and
**Month start** aren't drawn in 0.2 yet; only their tab names are. Their content is v0.1's
(`DESIGN-0.1.md` → "Settings", "Month start").

### Backups and restore (SLI-161, page "Backups")

A backup is a full copy of the books, kept on this computer. Settings → Backups lists them,
newest first; a backup opens in its row to say what restoring it would undo. The restore
dialog checks the file, says what changes, backs up the books as they are, and only then
swaps them.

| State | When | What it says | Way out |
|---|---|---|---|
| Backups, one opened | At least one backup; ↵ or a click opens a row | Toolbar: the retention caption ("Orre keeps the last 10, one a month for a year, and every one you take until you delete it."), quiet "Restore from a file…" ⌘O and "Back up now" B. Recent, then One a month; the opened row: "Since this backup · restoring it undoes", what it holds, its schema and file. Footer lane: "14 backups, 61.9 MB in all. They stay on this computer and are full copies of your books." | Restore this backup… R, Show in folder, Save a copy…, Delete backup…, all quiet |
| After Back up now | The backup was written; its row is first in Recent | Footer lane: a check and "Backed up 1,312 transactions · 5.4 MB" | Show in folder (24px) |
| Checking the file | Restore this backup…, or a file from Restore from a file… | The checks fill in, in order: passed, "checking…" with a spinner, "not checked yet". "Checking the file… Nothing changes until you restore." | Cancel esc, focused; Restore disabled |
| The checks passed | All three pass | "Restore the backup from 28 Nov, 16:35?" (a chosen file: "Restore from a file"); the checks; what restoring undoes; "Your books as they are now are backed up first"; "Every AI client is switched off"; presets stay. "Nothing changes until you restore." | Restore ↵ (primary, focused); Cancel esc |
| Restoring | After Restore, until the restored books open | A fourth row, "Orre opens the restored books", with a spinner and its step ("backing up your books first…", "swapping the files…", "opening them…"). "Restoring… Keep Orre open until it's done." | None: Cancel, Restore and × disabled, esc ignored |
| After a restore | The restored books opened; the dialog gives way to Settings → Backups | Footer lane: "Restored the backup from 28 Nov 2026, 16:35 · AI clients are off"; the backup of the replaced books is first in Recent ("Before restoring a backup") | Open MCP; Show in folder (the replaced books) |

- **Two groups, fixed lanes.** Recent holds the last 10 automatic backups and every one the
  user took; One a month the newest automatic backup of each earlier month, for a year. A
  group's count is its rows. Rows are `spacing-row` in lanes: Taken
  (`container-column-name`), why (flex), transactions (`container-column-figure`) and size
  (`container-column-delta`), figures tabular. Why is one phrase from the file name:
  "Before importing `file`" (mono, while the books still record that import), "Before
  updating Orre · schema 6 → 7", "Before restoring a backup", "Backed up by you".
- **A backup opens in its row**, as a Ledger row does: `surface-hover`, the 2px `accent`
  bar, one open at a time. Left: what restoring undoes (an import with its rows, changes to
  many rows at once, suggestions from AI clients; "Nothing has been imported, changed in
  bulk or suggested since." when there's nothing), the backed-up-first caption, Restore
  this backup…. Right: Holds, Schema, and the File in mono with Show in folder and Save a
  copy…. Under both: "Everything in a backup stays on disk until it's deleted, including
  what you've since deleted from Orre." and Delete backup…. A backup newer than this
  version keeps its row, says so on its Schema line, and can't be restored.
- **What just happened goes in the footer's left lane**, where the totals sit: Back up now,
  a restore, a saved copy, a deletion, or a failure (broken icon and text). It stays until
  the next one or until Settings closes, and never takes a button's place (SLI-95). This
  replaces v0.1's notification bar.
- **Restore replaces Settings** in the same scrim. Checking only reads, so Cancel works;
  while restoring nothing does, because the swap can't stop half-way. After a restore every
  AI client is off, and the footer says so.
- **Delete backup…** opens a narrow dialog over Settings, composed, not drawn: "Delete the
  backup from 28 Nov, 16:35?", "The file is deleted for good, not moved to the trash, and
  can't be undone." (a backup the user took first says "You took this backup yourself, so
  Orre would keep it."), destructive "Delete backup", Cancel focused. After: "Deleted the
  backup · 5.3 MB" in the footer lane.
- **Keys:** Tab reaches the toolbar, then the list; ↑ ↓ move, ↵ opens a row, esc closes it
  (a second esc closes Settings). B backs up now, R restores the opened backup, ⌘O restores
  from a file.

### Categories, names and history (SLI-176, page "Categories & names")

The Rules tab is gone, and nothing replaces it in the nav. Rules are made and managed in the
review sheet (SLI-165). Categories and merchant names move to Settings, each a list whose
rows open in place, as a backup's does. A transaction's change history moves to its opened
row in the Ledger, where a change to many rows can be undone.

| Surface | State | When | What it says | Way out |
|---|---|---|---|---|
| Settings · Categories | A category opened | ↵ or a click opens a row; esc or another row closes it (unsaved, esc first puts the name back) | Name; Group, Kind and Key, locked; Used by; why it can or can't be deleted; "Name changed, not saved" once you type | Save ↵, Cancel esc; Hide category H, or Delete category… when nothing uses it |
| Settings · Categories | A new category | New category… N | A draft at the top of the list: Name, Group (or "None: a new group", which adds Kind), then what it will be: kind, where it's listed, key. "Nothing is saved until you create it" | Create category ↵; Cancel esc |
| Settings · Categories | Hidden · delete | Hide category on one in use; Delete category… on one nothing uses | Hidden: in place, name `muted`, swatch at half opacity, a "Hidden" tag; pickers leave it out. Delete (composed): a narrow dialog, "Delete Coffee?", "Nothing uses it, so nothing else changes. This can't be undone." | Show category H; Delete category (destructive), Cancel esc focused |
| Settings · Merchant names | A name opened | ↵ or a click opens a row | When bank text [Is · Starts with · Pattern] [text], Shows as; the bank text it catches, the newest three with dates, "and 15 more rows"; when it was added | Save ↵; Cancel esc; Delete name… ⌫; Show in the Ledger |
| Settings · Merchant names | A new name · a pattern Orre can't use (composed) | New name… N; a Pattern that doesn't parse | A draft at the top, as New category, with the bank text it would catch so far. A bad pattern: the field's error state, with the fault in words ("A bracket is opened but never closed.") | Create name ↵, disabled while the pattern is bad; Cancel esc |
| Ledger · opened row | History | Space opens a row; History sits under "From the bank" | Newest first: date, what changed, by you or by rule "…"; a change to many rows adds its count and Undo…; an undone change keeps its line, quieter, with "Undone 19 Nov" | Undo… on a change to many rows |
| Ledger · dialog | Undo a change | Undo… on a history line | "Undo this change?" and the change; the rows that go back, old → new (three, then "and 8 more rows"); the rows that stay because they changed since, and when. "Nothing changes until you undo." | Undo for 11 rows ↵; Cancel esc |
| Ledger · footer | After an undo (composed) | Undo for N rows | The footer's left lane: "Undid Tag streaming added · 11 rows". Every row it touched shows the line as undone | None: to redo it, make the change again |

- **Categories** is one list in kind groups (Spending, Income, Transfers, each with its
  count), every group row followed by its categories, indented 20px. Lanes: swatch and name
  (flex), Transactions (`container-column-figure`) and Rules (`container-column-delta`),
  tabular. A group's name is `ink` 500, a category's `ink-2`. A hidden category stays in
  place with a "Hidden" tag (18 tall, `radius-sm`, `hairline-strong` ring, muted meta).
  Footer lane: "65 categories, 2 hidden. A hidden category stays on the rows filed under
  it."
- **A row opens in place:** `surface-hover`, the 2px `accent` bar, one open at a time. Left:
  Name (`container-field-short`), the only field; Group, Kind and Key, locked, because
  rules, presets and AI clients know a category by its key, so it never moves group or
  changes kind. Right: Used by (transactions, rules, a target on Home; the rest share one
  "none" line). Its foot is the Ledger opened row's: Hide category on the left; "Name
  changed, not saved", Cancel and Save on the right. Nothing is written until Save.
- **Delete category…** replaces Hide category only when nothing uses it and nothing sits
  under it. Otherwise the reason is in words under Used by: "In use, so it can't be
  deleted. Hide it to stop offering it; what's filed under it stays.", "Only suggestions
  from AI clients use it. Settle them with orre inbox first.", or "A group with categories
  under it can't be deleted. Delete or hide them first."
- **A new category** is a draft at the top of the list, opened: Name, and Group (a group, or
  "None: a new group", which adds Kind as a segmented control: Spending · Income ·
  Transfer). Under a group it takes the group's kind. The draft shows the key it will get.
  Create category files it in its group, still opened. The combobox's "New category
  “eat”…" stays where it is.
- **Merchant names** is one list sorted by Shows as. Lanes: Bank text (the test in muted,
  the text in mono, flex), Shows as (`container-column-category`), Rows and Last seen
  (`container-column-delta` each). A name opens in place like a category: When bank text
  [test] [text] and Shows as on the left; the bank text it catches and Show in the Ledger on
  the right; Delete name… and when it was added, then Cancel and Save, in its foot. Footer
  lane: "12 names. A name you give one row in the Ledger wins over these."
- **Names apply after cleaning.** Orre cleans the bank's text, then applies these names; a
  name given to one row in the Ledger wins over both. Rules match the bank's text, never a
  name. A saved name applies everywhere at once, with no preview and no undo batch, as in
  v0.1: changing it back restores every row.
- **History** sits in the Ledger's opened row under "From the bank": one 24px line per
  change, newest first. Date (44, faint), then what changed (the value in `ink-2`) and by
  whom (you, or rule "Streamline"). A change to many rows adds its count and a 24px Undo…
  (`radius-sm`, `hairline-strong` ring). An undone change keeps its line in faint and muted,
  with an "Undone 19 Nov" tag. Tab order: Name, Tags, Note, each Undo…, then the buttons.
- **Undo…** opens a narrow dialog (`container-dialog-narrow`) over the Ledger: the change,
  the rows that go back (old → new), and the rows that stay because they changed since. A
  later change always wins. Its one primary is "Undo for 11 rows" ↵. After it, the Ledger
  footer's left lane says what was undone. Every change v0.1's Change history listed is on
  the history of each row it touched, so nothing becomes unreachable.
- **Keys:** ← → move between Settings tabs; in a list ↑ ↓ move, ↵ opens a row, esc closes
  it (a second esc closes Settings). N starts a new category or name, H hides or shows the
  opened category, ⌫ deletes the opened name (with a confirm). In the Ledger, Space opens
  a row and Tab reaches each Undo….
- **Decided with Lorre, 7 Dec 2026:** no Changes tab (a change is reached and undone from
  any row it touched); Categories and Merchant names are the first two Settings tabs;
  Orre assigns category colours, and nothing here edits a swatch.

### Import and first run (SLI-148, page "Import")

First run is Home with nothing in it: one way in, Import a file. The import dialog (`container-dialog`,
"Import a file") has three step tabs, **File · Columns · Review**, and judges the file on
File before anything else opens, so a file it can't use never reaches Columns. Nothing is
written until Import on Review.

| State | When | What it says | Primary | Writes |
|---|---|---|---|---|
| File | The dialog opens from the sidebar, ⌘I or a drop on the window | The drop zone; on first run three facts under it ("You see it first", "Twice is fine", "One step back"), later recent imports | "Choose file…" ⌘O | Nothing |
| Not a statement | The bytes aren't text Orre reads, or start like an image, PDF or archive, whatever the name says (SLI-94) | Stays on File. Broken notice "Orre can't read this file", the type when known ("a PNG image"), else "isn't text" | "Choose another file…" | Nothing; Columns and Review stay disabled |
| Header only | A readable CSV with a header and no rows; an empty file says "This file is empty" (SLI-93) | Stays on File. Neutral notice "This file has no rows to import", never "already has every row" | "Choose another file…" | Nothing |
| Columns | A readable file with at least one row | Bank (recognised, or "your own columns"), Import into, the column map, a preview of the first 8 rows | "Review 64 rows" ↵ | Nothing |
| Review | Columns are complete and an account is chosen | New rows as a figure, what happens after import, the balance block, then the rows with their categories, oldest first, scrolling under a fade | "Import 64 transactions" ↵ | On Import only: a backup, then one undoable batch |
| Nothing new | The account already has every row | Review, "Every row and balance in this file is already in Monzo." | "Nothing new to import", disabled | Nothing |

- **An unreadable file is an error; a file with nothing in it is a fact.** Both footers say
  "Nothing was imported. Your books are as they were." "No rows" and "nothing new" are
  different sentences.
- **No account needs setting up first.** With no accounts, Import into is "A new account",
  named from the bank (the preset's name, the OFX bank, else the file name) in the file's
  currency. With accounts, it defaults to the account the file matches, and "A new account"
  is the menu's last item.
- **One primary per step**, for the next step. Back and Cancel are ghosts; esc closes from
  any step. Reached steps are tabs; steps not reached are disabled.
- **Review's figure counts new rows only** (`text-display`); flagged rows are recorded with
  the import, not added.
- **The parts carried over from v0.1** (the balance blocks, the OFX statement select,
  several files dropped, Save as preset, and what's left after Import) are in "Balance
  blocks and the rest of Import" below.

### Balance blocks and the rest of Import (SLI-177, page "Import")

The Import parts v0.1 drew and SLI-148 left: what a file's balances tell Orre, an OFX file
with several statements, several files dropped, Save as preset, and what's left after
Import. The boards sit beside SLI-148's on the same page, with a sheet of every balance
block.

| Part | When | What it says | Tone · primary |
|---|---|---|---|
| No balances (SLI-148) | The file has no balance (a Monzo CSV) | "No balances in this file", the exporter named | Neutral · unchanged |
| Starting point | The file has a balance; the account has none yet | "The balance on 16 Nov is £4,105.22, the first Northgate has, so there's nothing to check it against yet. Later imports are checked from it." | Neutral · unchanged |
| Reconciled | Every balance in the file agrees with the rows | "The balance on 16 Nov is £2,412.06, and the rows add up to it exactly."; running balances: "Every running balance in the file follows from the rows: 41 checks." | Neutral, a check in `ink-2` · unchanged |
| Balances don't match | A balance disagrees with the rows | File balance, The rows give, Difference ("£36.00 over"), then since when: "The gap is between 1 Nov, the last balance that matched, and 16 Nov. Importing keeps it flagged on Current account until it's resolved." A running balance names its row | Broken · "Import and flag the mismatch" ↵ |
| Locked period | Rows fall on or before the day the account is reconciled through | "2 rows fall in a locked period", "Current account is reconciled through 31 Oct. These rows stay out unless you unlock it in Accounts; the other 36 import as usual." | Attention, lock icon · unchanged |
| Another account | The file's account number is new to this account, which has had others, or another account has had it | "This file looks like it's from Joint account", "Files with this account number have gone into Joint account. To add the rows there, go Back and choose it; to start a new account, import anyway." With no account to name: "…from a different account" | Attention, warning triangle · unchanged |
| Statement select | An OFX file with several statements | A Statement select under Bank; options "Bank account ending 1234 · GBP" with the entry count as a faint hint, in the 272 popover. Columns: "An OFX file names its own fields, so there's nothing to map and nothing to save as a preset." | Review 41 rows ↵ |
| Several files dropped | More than one file dropped on the window or the zone | The first opens; the footer's left lane, with an `ink-2` info icon: "Opened the first of 3 files, `monzo-november.csv`. Drop the others one at a time." | Unchanged |
| Save as preset | Save as preset… on Columns, for a CSV whose columns are your own or changed | The form in the left column's place: Name, Region, ID (locked, mono), and "Saved in Orre's data folder. Current account uses it for its next import. It holds the column layout only, never your transactions." | Save preset ↵; quiet Save a copy…, ghost Cancel |
| After import | The import committed | The dialog closes onto the Ledger; its footer's left lane: "Imported 38 transactions into Current account from `current-account-nov.ofx`", Undo ⌘Z | None |

- **Balance blocks** sit in Review's summary column (264): `radius-lg`, padding 12 / 14 /
  14 / 12, a 14px icon, 10px gap; title `text-label` 500, body `text-meta` /
  `leading-label`. Neutral is a `hairline-strong` ring with an `ink-2` icon, title `ink`,
  body muted. Attention and broken take the notice tones ("Notices") at this size, with
  the body in `ink-2`. Figures are tabular Inter in `ink-2`, never mono; the mismatch's
  are 22px lanes indented to the title, and a difference always has a word ("over",
  "short"), as on Accounts' check block.
- **One balance block per import:** No balances, Starting point, Reconciled or Balances
  don't match. Another account and Locked period are added to it, in that order, never in
  its place. What needs you (a broken or attention block) comes straight under the
  figure; facts (After import, a neutral block) follow. When they don't fit, the column
  scrolls under the rows' 48px fade, and the dialog keeps its height.
- **Only a mismatch changes the primary.** Locked rows and another account's number are
  warnings, not gates, and no block holds a button: the way out is in the words. The
  figure counts only the rows that import. The account number never appears in a block,
  not even its last digits; the Statement select shows the last four the file gives,
  because that is how you tell its statements apart.
- **OFX:** Bank reads "named in the file"; one statement per import; no Save as preset.
- **Several files dropped:** the note replaces the footer caption on every step until a
  single file is opened; a drop ignored while a file is read leaves it as it is.
- **Save as preset…** is a ghost button beside Change… in the Columns heading. The form
  is the left column (264): a heading "Save these columns as a preset" and one line, Name
  (focused; starts as the bank's or the account's name), Region (UK, US, Euro area), ID
  (locked, mono, made from both, faint help "Made from the region and the name."). The
  footer caption is "A preset changes no transactions." A name already used shows the
  field's error state. After saving, the columns come back and the footer's lane says
  "Saved as Harbour Bank. Current account uses it from now on."
- **After import, no floating bar.** What happened goes in the Ledger footer's left lane,
  like every Undo in 0.2 (SLI-95): "· 1 row not imported (row 12)" or "· 1 running
  balance flagged" are added when there are some, and the key hints give way. Undo ⌘Z
  removes the whole import; the lane then says "Undid the import of
  `current-account-nov.ofx`". It stays until the next change.
- **Decided with Lorre, 8 Dec 2026:** Import lands on the Ledger, at the month of the
  newest imported row, not where it was opened; a period is unlocked on its account in
  Accounts (the locked block says so; unlocking isn't drawn in 0.2 yet); the
  another-account block says what to do (Back, or import anyway); what needs you comes
  first in the summary column, which scrolls under the fade when the blocks don't fit.

### Empty and error states (SLI-149, page "Empty & errors")

An empty state is a fact: nothing is there yet, here is the way in. An error is something
Orre tried and didn't do: it says what failed, in plain words, and whether the books are
as they were.

- **Empty is neutral, error is broken.** A safe state, like AI access off, is never drawn as
  an error.
- **Don't invent data.** No £0.00 hero for a month with nothing imported, no net worth block
  with no accounts, no counts or stale rows after a failed read. The sentence takes the
  figure's place.
- **Every error says what didn't change, and only when it's true.** "Your books are as they
  were" is for failures before any write: a refused import, a refused restore, a failed
  read. A restore that swapped the files and then couldn't open them uses the attention
  notice, says the books changed and where the old ones are ("Your books changed. The ones
  from before are saved."), and offers the one primary "Put back the books from before" ↵
  and ghost "Show in folder". Put back must not be refused because the books it can't open
  can't be backed up first.
- **Couldn't read:** in the content's place on Home, Ledger, Accounts or the review sheet: a
  broken well, "Orre couldn't read November's rows", the likely cause and "Nothing was
  changed", SQLite's message in mono, secondary "Try again" ↵.
- **Restore refused:** the restore dialog replaces Settings in the same scrim. Its checks
  run in order ("The file is an intact Orre backup", "This version of Orre can read it",
  "AI access in it can be switched off"); on a refusal the failing row turns broken with
  its finding, later rows read "not checked", Restore goes, and the only action is
  "Back to Backups", focused (↵, esc and × all close). The footer: "Nothing was restored.
  Your books are as they were."

**Why a restore is refused** (one row per refusal `orre_core::backup` can return; which
restores are refused doesn't change, only how each is said):

| Error | Check row | Notice body | Then |
|---|---|---|---|
| `NotADatabase`, `NotOrre` | 1 fails: "not an Orre backup" | This file isn't a backup Orre made, so there's nothing in it to restore. Choose another file. | 2 and 3 not checked |
| `Integrity` | 1 fails: "integrity check found N problems" | Part of the file is damaged, so Orre can't tell which rows in it are still right. Choose another backup. | 2 and 3 not checked |
| `Incompatible` (`SchemaTooNew`) | 2 fails: "schema 9 · this version reads up to 7" | A newer version of Orre made it, and this version can't read what that one added. Update Orre, then restore it again. | 3 not checked |
| `Incompatible` (`MigrationHistory`), `Schema` | 2 fails: "from a different build of Orre" | A different build of Orre made it, and its tables don't match this one's, so restoring it could lose data. Restore it with the build that made it, or choose another backup. | 3 not checked |
| `AiAccessNotOff` | 3 fails: "couldn't switch it off" | Orre switches off every AI client in a backup before restoring it, and couldn't this time. Try again; if it fails again, choose another backup. | 1 and 2 passed |
| `PreRestoreBackup` | All three pass; the notice names the step that failed | Orre couldn't back up your current books first, so it didn't replace them. The disk may be full. Free some space, then try again. The system's message in mono. | The backup file is fine |
| `InUse`, `RestoreLocked`, `OrphanSidecar` | None fails: the file is fine, the current books are busy | "Your books are open in another program", "Another restore is running", or "A leftover file next to your books may hold changes", then what to do: close it, wait, or move the named file aside (Show in folder) | Try again stays available |
| `Io`, `Sqlite`, `Database` | The check that was running fails | Orre couldn't read the file. The system's message in mono (paths and SQLite text made inert, SLI-82) | Later checks not checked |
| `RestoredButNotOpened` | Not a refusal: a fourth row, "Orre opens the restored books", fails in `attention` | The attention notice: "The backup is in place, but Orre couldn't open it", that the replaced books were saved first, their file name and the error in mono | "Put back the books from before" ↵ |

### Since 0.1: the one-time moment (SLI-150, page "Since 0.1")

One dialog, shown once, to people whose books were used in 0.1, so the three-item nav
doesn't read as features lost. "Three things changed in Orre 0.2" / "Orre is now three
places: Home, Ledger and Accounts. Your books are as they were." Three rows (16px icon
lane, title 14/500 `ink`, text 13/18 `ink-2`, the matching nav label as a faint hint),
then the footer "Orre shows this once." and the one primary "Got it" ↵.

| Line | Live part, from the user's books | Other cases |
|---|---|---|
| Budgets are targets on Home (Home ⌘1) | One category row as Home draws it, on Home's scale: the first row with a target it hasn't reached, so the tick stands clear of the fill; else the first row with a target. Not interactive | No budgets in 0.1: no row, and "You didn't set budgets in 0.1, so each category on Home says ‘No target’ for now." |
| Net worth is on Accounts (Accounts ⌘3) | One status line from Accounts' rule: "All 3 accounts are reconciled, so yours is showing." or the first blocking account in Accounts' words, "so yours is hidden for now." Never a figure | "Joint account has no balance yet, so yours is hidden for now." · "Credit card and 1 more aren't reconciled, so yours is hidden for now." · "Your account is reconciled, so yours is showing." |
| Trends are gone | None. The icon is the `indicator` dash and there is no hint. It never says "for now" or "coming back"; it points to the Ledger and Settings → Export | |

- **When:** the first launch of 0.2 on books used in 0.1; never on a fresh install or books
  0.2 created. It opens over Home in whatever state the period is in; if the books can't
  open, that comes first.
- **Once:** closing it in any way (Got it, ↵, esc, ×) marks it seen; quitting while it is
  open doesn't. No "remind me later", no way to reopen it. "Seen" is kept with the books, so
  a 0.1 backup restored later shows it once more.
- **Read-only:** it changes no rows, budgets, accounts or reconciliation, and makes no
  network call. Focus opens on Got it; Tab moves between Got it and ×.
- Three lines, no Inbox line: SLI-159 names only Budgets, Trends and Net worth.

## Settled in Paper, 6 Dec 2026

Places where the 0.2 boards disagreed with each other or with a rule, and how each was
settled in the Orre 0.2 file (the boards and their rule text now match this file).

1. **Key caps.** A key sits in a cap only in the primary and ghost buttons; other buttons,
   nav items and footers show it as faint text. The Buttons sheet's intro now says so.
2. **Focus ring gap.** The 2px gap takes the colour behind the control: `ground`, or
   `surface` inside a dialog. The Buttons rule and the Switch caption now say so.
3. **Focused row vs focus ring.** The 2px `accent` bar is the list cursor (Ledger, review
   and category rows); the 2px `accent-text` ring is control focus. The Nav and Buttons
   text now names the exception.
4. **`accent-text` contrast** is 6.8:1 on `surface-hover`, 7.2:1 on `surface`, 7.8:1 on
   `sidebar` and 8.2:1 on `ground`. The Nav and MCP rules now name their ground.
5. **Lane widths.** New tokens `--container-dialog` (760), `--container-dialog-narrow`
   (600), `--container-list` (576) and `--container-field-short` (240), bound on every
   board. The review row's amount lane is now `--container-column-amount` (110), the
   Ledger's width, instead of a typed 100.
6. **Line heights.** New tokens `--leading-display` (44) and `--leading-display-lg` (52),
   bound on every display line. Import's row count moved from a typed 40px to
   `--leading-display`; the account check's explanation from a typed 20px to
   `--leading-body`.
7. **Target words.** "No target" is `faint` on every board (three first-run rows were
   `muted`), and the mid-month "£182 left" is `muted` like every other "left" (it was
   `ink-2` on the 13 boards that reuse that Home).
8. **The broken notice's edge** is the new token `--color-broken-edge` (`broken` at 35%),
   replacing a typed `color-mix`.
9. **`--leading-code`** now has its description ("With text-code.").
10. **Accounts nav.** Accounts was already styled current on every Accounts board; the
    layers were misnamed "Nav item · Home (current)" and are renamed.

## What changed since 0.1

| | 0.1 | 0.2 |
|---|---|---|
| Places | Overview, Transactions, Trends, Budgets, Net worth, Inbox, Reviews, Rules, Settings in a title-bar tab row | Home, Ledger, Accounts in a sidebar; Review is a sheet, Settings a dialog, Import an action |
| Accent | `iris` (violet) for selection and focus; `moldavite` (green) for the AI agent | One blue `accent`; no agent colour. MCP lives in Settings |
| Status | `danger` (rose), `warning` (amber) | `broken`, `attention`; no success colour in either |
| Figures | Geist Mono | Inter with tabular numerals; JetBrains Mono only for code and the wordmark |
| Weights | 400 / 500 / 600 / 700 | 400 / 500 |
| Density | 12px body, 28px rows | 13–14px text, 32px rows, 30px controls |
| Signs | Inflows `+£1,250.00` | Money in unsigned and medium; money out `−£61.40` |
| Budgets | A Budgets page | A target tick on Home's category rows |
| Net worth | Its own view, leaving an account without a balance out | On Accounts, shown only when every account is reconciled |
| Trends | Charts of spending over time | Gone |
| Undo | An undo bar that could take the place of the button just pressed | The footer's left lane, never where an action was (SLI-95) |

## Implementing in GPUI

What carries over from 0.1's build, and what 0.2 adds. The rendering findings behind these
are in [`DESIGN-0.1.md`](DESIGN-0.1.md) → "Implementing in GPUI".

- **Fonts:** bundle Inter (400 and 500, already in `assets/fonts/`) and JetBrains Mono 400,
  with their OFL licence files; both are SIL OFL 1.1, compatible with `MIT OR Apache-2.0`
  distribution. `crates/app/src/theme/fonts.rs` registers them at startup and fails if a
  face doesn't resolve to itself. Geist Mono and Inter 600/700 go once no 0.1 screen uses
  them.
- **Tabular figures:** Inter's figures are proportional by default. Set `tnum` through
  `Styled::font_features` on every figure (GPUI passes it to the shaper). U+2212 is in
  Inter. Use the plain or no-break space in amounts, never U+2009 or U+202F.
- **Borders are inset shadows** in Paper, so a box keeps its size; in GPUI draw them as a
  border or an inset `BoxShadow` without changing the layout box.
- **Shadows:** GPUI's `blur_radius` is the Gaussian's σ, half a CSS blur radius;
  `tokens::shadow::Shadow::box_shadow` already halves it. Floating surfaces (popovers,
  sheets, dialogs) render through `deferred` so an ancestor's clip doesn't cut the shadow.
- **Focus ring:** the 2px ring with its 2px gap snaps to device pixels for the window's
  scale factor, as the 0.1 ring does.
- **Disabled:** GPUI's `opacity` isn't group opacity, so a label over a fill (the primary
  and destructive buttons, the switch) paints the composited colours instead of element
  opacity.
- **Alpha colours** (`accent-soft`, `accent-tint`, `broken-tint`, `scrim`, `highlight`)
  blend as they do in Paper: the renderer blends sRGB-encoded values, as a browser does.
- **Meters:** Paper draws them with `repeating-linear-gradient`; GPUI has no repeating
  gradient, so draw the 2px segments as quads on whole pixels.
- **Motion:** `gpui_kit::base::Easing::cubic_bezier` evaluates the curves in "Motion";
  reduced motion goes through `App::reduce_motion`.
