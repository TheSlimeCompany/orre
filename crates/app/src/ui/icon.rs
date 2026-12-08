//! Orre's icons (`docs/DESIGN.md` → "Iconography").
//!
//! The paths are copied from the Paper Components artboard, so they keep its
//! outline style: 1.2–1.3px strokes with round caps and joins, drawn at the
//! size of their `viewBox`. Only the agent's sparkle and Orre's mark are
//! filled. GPUI draws an
//! SVG as a mask in the element's text colour, so the colour inside the
//! markup is irrelevant (`currentColor`) and the caller sets it with
//! `text_color`.
//!
//! The icons are `svg()` elements rather than stock `Icon`s because a stock
//! icon fixes its colour when it renders, so a parent's hover style can't
//! change it. An `svg()` takes `group_hover`, which is how hovered rows and
//! icon buttons brighten their icon.

use gpui_kit::{Pixels, Styled as _, Svg, svg};

use crate::theme::tokens::size;

/// One of Orre's icons.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Glyph {
    /// A bank account (card outline). 12px.
    Account,
    /// A savings pot under its parent account. 12px.
    Pot,
    /// Add. 12px.
    Plus,
    /// A transfer between own accounts, including pot moves (⇄). 12px.
    Transfer,
    /// The AI agent, and nothing else. Filled. 12px.
    Sparkle,
    /// Approve. 12px.
    Check,
    /// Reject or dismiss. 10px.
    Close,
    /// Sort direction and select chevron. 8px.
    ChevronDown,
    /// Show or hide a side panel. 16px.
    Panel,
    /// Search fields and the command bar. 12px.
    Search,
    /// Minimise the window. 10px.
    Minimize,
    /// Maximise or restore the window. 10px.
    Maximize,
    /// Settings (sliders), in the title bar. 14px.
    Settings,
    /// Orre's mark, the halo: a ring split by a lens on the diagonal, bottom
    /// left to top right, its two arcs flaring into wings (`DESIGN.md` →
    /// "Logo"). Filled, tinted by `text_color`: `iris` beside the wordmark in
    /// the title bar (SLI-108). 16px.
    Mark,
    /// A cash account: a banknote (Paper `FHZ-0`, the Kind menu). 12px.
    Cash,
    /// An asset account: an isometric box, something you own (D6.9). 12px.
    Asset,
    /// A liability account: a receipt with a minus (D6.9). 12px.
    Liability,
    /// A value that can't change here, after it in a read-only field
    /// (the inspector's Currency, Paper `8GJ-0`). 10px.
    Lock,
    /// The Inbox: a tray (Paper `564-0`, the Pending row; `EAF-0`, a write
    /// to the Inbox in the access log). 12px.
    Inbox,
    /// Rejected, in the Inbox's status list: a 12px cross, where
    /// [`Glyph::Close`] is the 10px dismiss. 12px.
    Reject,
    /// A merchant name (an alias): a name tag (D6.7). 12px.
    NameTag,
    /// A refund, reimbursement or settlement link (D6.5). 12px.
    Link,
    /// A categorisation: an arrow to the category (Paper `564-0`). 12px.
    Arrow,
    /// A value the user set, which a suggestion leaves alone ("Stays, you
    /// set it", D6.6): a person. 10px.
    YouSet,
    /// A warning: a triangle with an exclamation mark (D6.4, D6.6's wide
    /// rule). 14px.
    Warning,
    /// The chosen item in a menu (Paper `FHZ-0`). Its tick is a little
    /// shorter than [`Glyph::Check`]'s. 12px.
    Chosen,
    /// AI clients in Settings: a plug (Paper `BPW-0`). 12px.
    Plug,
    /// The access log in Settings: a list (Paper `BQ2-0`). 12px.
    Log,
    /// Backups in Settings: a clock turning back (Paper `BQY-0`). 12px.
    Backup,
    /// Export…: an arrow out of a tray (Paper `BR4-0`). 12px.
    Export,
    /// Month start in Settings: a calendar page (Paper `KC4-0`). 12px.
    Calendar,
    /// Refused: a circle with a slash (Paper `E9T-0`): a refused call, AI
    /// access off. 12px; the off banner draws it at 14px.
    Refused,
    /// Copy to the clipboard (Paper `D9W-0`). 12px.
    Copy,
    /// A check that failed: a circle with an exclamation mark (Paper
    /// `H8G-0`). 12px.
    Alert,
    /// Dismiss a notification (Paper `HF9-0`). 12px.
    Dismiss,
    /// The Import drop zone's well: an arrow down onto a line (Paper
    /// `6JV-0`). 14px.
    Download,
    /// Information: a circle with an i, the import's "Not reconciled"
    /// (Paper `6N3-0`). 14px.
    Info,
    /// The import's "Reconciled": a 14px check (Paper `6NI-0`).
    Reconciled,
    /// The import's "Balances don't match": a circle with an exclamation
    /// mark (Paper `6NP-0`). 14px.
    Mismatch,
    /// A possible duplicate: two overlapping rectangles (D6.4, Paper
    /// `93Y-0`). 12px; the empty queue draws it at 16px.
    Duplicate,
    /// Balance checks: a pair of scales (D6.4, Paper `945-0`). 12px.
    Balance,
    /// What stopped the exact dedupe: a not-equal sign (D6.4, Paper
    /// `97Y-0`). 12px.
    Differs,
    /// The row a merge excludes: a circle with a slash (D6.4, Paper
    /// `951-0`). 12px.
    Excluded,
    /// A locked period, at the size of the text it leads (D6.4's
    /// inspector, Paper `9MG-0`). 12px; [`Glyph::Lock`] is the 10px one.
    Locked,
    /// The locked-period block's lock (D6.4 states board, Paper `9VU-0`;
    /// the import's locked period, Paper `6NX-0`). 14px.
    LockedPeriod,
    /// The empty Possible duplicates queue's icon: [`Glyph::Duplicate`]
    /// drawn at 16px with a 1.2px stroke (Paper `9WH-0`). 16px.
    DuplicateLarge,
    /// The empty Balance checks queue's icon: [`Glyph::Balance`] at 16px,
    /// as [`Glyph::DuplicateLarge`]. 16px.
    BalanceLarge,
    /// Change history: a clock with an arrow turning back (D6.7, Paper
    /// `BQM-0`). 12px.
    History,
    /// A rule's Set category action: a rounded square (D6.7, Paper `BRP-0`).
    /// 12px.
    SetCategory,
    /// A rule's Add tag action, and a tag-only rule's THEN: a hash (D6.7).
    /// 12px.
    Hash,
    /// A rule's Set note action: three lines, the last short (D6.7). 12px.
    Note,
    /// A rule's Split action: a line forking in two (D6.7). 12px.
    Split,
    /// A rule's My share action: a circle halved (D6.7). 12px.
    Share,
    /// A rule's Exclude action: a circle with a slash (D6.7, Paper `C5H-0`).
    /// 12px.
    Exclude,
    /// A merchant name that matches exactly ("Is"): an equals sign (D6.7,
    /// Paper `GPM-0`). 12px.
    Equals,
    /// A merchant name that matches a prefix ("Starts with"): a bar and a
    /// dash (D6.7). 12px.
    StartsWith,
    /// A merchant name that matches a pattern: an asterisk (D6.7). 12px.
    Asterisk,
    /// A bulk edit in Change history: three lines (D6.7, Paper `H3O-0`).
    /// 12px.
    Lines,
    /// Back from a preview to its list: a chevron left (D6.7, Paper
    /// `EV0-0`). 12px.
    Back,
    /// Forward, to the next month on Overview: a chevron right, [`Glyph::Back`]
    /// mirrored (D4.1, Paper `2H2-0`). 12px.
    Forward,
    /// No rules yet: [`Glyph::Arrow`] at 16px (D6.7 states board, Paper
    /// `HFL-0`). 16px.
    ArrowLarge,
    /// Owed to you: a return arrow (D6.5, Paper `DKZ-0`). 12px.
    Owed,
    /// The empty Owed to you queue's icon: [`Glyph::Owed`] scaled to 16px,
    /// its 1px stroke scaled with it (Paper `GCN-0`). 16px.
    OwedLarge,
    /// Home, the first place in the sidebar: a house (SLI-160). 16px,
    /// stroke 1.5.
    Home,
    /// The Ledger, the second place: lines of a register (SLI-160). 16px,
    /// stroke 1.5.
    Ledger,
    /// The sidebar's storage line: a drive (SLI-160). 16px, stroke 1.5;
    /// the sidebar draws it at 13px.
    Drive,
}

impl Glyph {
    /// The size the icon is drawn at: its `viewBox`, so strokes stay at the
    /// width Paper draws them.
    pub fn size(self) -> Pixels {
        match self {
            Self::Account
            | Self::Pot
            | Self::Plus
            | Self::Transfer
            | Self::Sparkle
            | Self::Check
            | Self::Search
            | Self::Cash
            | Self::Asset
            | Self::Liability
            | Self::Chosen
            | Self::Inbox
            | Self::Reject
            | Self::NameTag
            | Self::Link
            | Self::Arrow
            | Self::Plug
            | Self::Log
            | Self::Backup
            | Self::Export
            | Self::Calendar
            | Self::Refused
            | Self::Copy
            | Self::Alert
            | Self::Dismiss
            | Self::Duplicate
            | Self::Balance
            | Self::Differs
            | Self::Excluded
            | Self::Locked
            | Self::History
            | Self::SetCategory
            | Self::Hash
            | Self::Note
            | Self::Split
            | Self::Share
            | Self::Exclude
            | Self::Equals
            | Self::StartsWith
            | Self::Asterisk
            | Self::Lines
            | Self::Back
            | Self::Forward
            | Self::Owed => size::ICON_SM,
            Self::Close | Self::Minimize | Self::Maximize | Self::Lock | Self::YouSet => {
                size::ICON_XS
            }
            Self::Settings
            | Self::Warning
            | Self::Download
            | Self::Info
            | Self::Reconciled
            | Self::Mismatch
            | Self::LockedPeriod => size::ICON_MD,
            Self::ChevronDown => size::MARKER,
            Self::Panel
            | Self::Mark
            | Self::DuplicateLarge
            | Self::BalanceLarge
            | Self::ArrowLarge
            | Self::OwedLarge
            | Self::Home
            | Self::Ledger
            | Self::Drive => size::ICON_LG,
        }
    }

    /// The icon as SVG markup.
    pub fn markup(self) -> &'static str {
        match self {
            Self::Account => concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round">"#,
                r#"<rect x="1.5" y="2.75" width="9" height="6.5" rx="1.25"/><path d="M1.5 5.25H10.5"/></svg>"#
            ),
            Self::Pot => concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round">"#,
                r#"<path d="M2.75 4.5H9.25V8.75A2 2 0 0 1 7.25 10.75H4.75A2 2 0 0 1 2.75 8.75Z"/><path d="M4 2.25H8"/></svg>"#
            ),
            Self::Plus => concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round">"#,
                r#"<path d="M6 2.5V9.5M2.5 6H9.5"/></svg>"#
            ),
            Self::Transfer => concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round">"#,
                r#"<path d="M2 4.25H9.5M7.75 2.5L9.5 4.25L7.75 6M10 7.75H2.5M4.25 6L2.5 7.75L4.25 9.5"/></svg>"#
            ),
            Self::Sparkle => concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12">"#,
                r#"<path d="M6 0.5L7.3 4.7L11.5 6L7.3 7.3L6 11.5L4.7 7.3L0.5 6L4.7 4.7Z" fill="currentColor"/></svg>"#
            ),
            Self::Check => concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round">"#,
                r#"<path d="M2.5 6.25L5 8.75L9.5 3.75"/></svg>"#
            ),
            Self::Close => concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round">"#,
                r#"<path d="M2.5 2.5L7.5 7.5M7.5 2.5L2.5 7.5"/></svg>"#
            ),
            Self::ChevronDown => concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 8 8" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round">"#,
                r#"<path d="M1.5 2.75L4 5.25L6.5 2.75"/></svg>"#
            ),
            Self::Panel => concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round">"#,
                r#"<rect x="2.25" y="3" width="11.5" height="10" rx="2"/><path d="M6.25 3V13"/></svg>"#
            ),
            Self::Search => concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round">"#,
                r#"<circle cx="5.25" cy="5.25" r="3.75"/><path d="M8 8L10.5 10.5"/></svg>"#
            ),
            Self::Minimize => concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round">"#,
                r#"<path d="M2 5H8"/></svg>"#
            ),
            Self::Maximize => concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round">"#,
                r#"<rect x="2" y="2" width="6" height="6" rx="1"/></svg>"#
            ),
            Self::Settings => concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 14 14" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round">"#,
                r#"<path d="M2 4H6.5M9.5 4H12M2 10H4.5M7.5 10H12"/><circle cx="8" cy="4" r="1.5"/><circle cx="6" cy="10" r="1.5"/></svg>"#
            ),
            Self::Mark => concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="currentColor">"#,
                r#"<path d="M1 14.719C3.023 12.695 4.558 10.495 4.299 9.025A4.079 4.079 0 0 1 9.025 4.299C10.495 4.558 12.695 3.023 14.719 1L9.92 5.799A2.985 2.985 0 0 0 5.799 9.92Z"/>"#,
                r#"<path d="M4.521 13.027C5.423 12.124 6.665 11.965 7.643 12.138A3.88 3.88 0 0 0 12.138 7.643C11.965 6.665 12.124 5.423 13.027 4.521L10.834 6.713A2.985 2.985 0 0 1 6.713 10.834Z"/>"#,
                r#"<path d="M1.633 15C4.887 10.902 10.902 4.887 15 1.633C11.746 5.731 5.731 11.746 1.633 15Z"/></svg>"#
            ),
            Self::Cash => concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round">"#,
                r#"<path d="M1.5 3.5H10.5V8.5H1.5ZM6 7.25A1.25 1.25 0 1 0 6 4.75A1.25 1.25 0 0 0 6 7.25Z"/></svg>"#
            ),
            Self::Asset => concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round">"#,
                r#"<path d="M6 1.5L10.25 3.75V8.25L6 10.5L1.75 8.25V3.75Z"/><path d="M1.75 3.75L6 6L10.25 3.75M6 6V10.5"/></svg>"#
            ),
            Self::Liability => concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round">"#,
                r#"<path d="M2.75 1.5H9.25V10.5L7.625 9.5L6 10.5L4.375 9.5L2.75 10.5Z"/><path d="M4.5 5.25H7.5"/></svg>"#
            ),
            Self::Lock => concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10" fill="none" stroke="currentColor" stroke-width="1.1">"#,
                r#"<rect x="2" y="4.5" width="6" height="4" rx="1"/><path d="M3.25 4.5V3.25C3.25 2.3 4 1.5 5 1.5C6 1.5 6.75 2.3 6.75 3.25V4.5"/></svg>"#
            ),
            Self::Inbox => concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round">"#,
                r#"<path d="M1.5 6.75H4L4.75 8H7.25L8 6.75H10.5M1.5 6.75L3 2.75H9L10.5 6.75V9.25H1.5Z"/></svg>"#
            ),
            Self::Reject => concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round">"#,
                r#"<path d="M3 3L9 9M9 3L3 9"/></svg>"#
            ),
            Self::NameTag => concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round">"#,
                r#"<path d="M1.75 2.75H6.5L10.25 6L6.5 9.25H1.75Z"/></svg>"#
            ),
            Self::Link => concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round">"#,
                r#"<path d="M5 6.5A2.5 2.5 0 0 0 8.77 6.77L10.27 5.27A2.5 2.5 0 0 0 6.73 1.73L5.87 2.59M7 5.5A2.5 2.5 0 0 0 3.23 5.23L1.73 6.73A2.5 2.5 0 0 0 5.27 10.27L6.12 9.42"/></svg>"#
            ),
            Self::Owed => concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round">"#,
                r#"<path d="M4.25 2.25L2 4.5L4.25 6.75M2 4.5H7.25A2.75 2.75 0 0 1 7.25 10H5.5"/></svg>"#
            ),
            // Paper draws the 12px path at 16px with its default 1px
            // stroke; scaled by 4/3 into a 16px viewBox, so it renders the
            // same.
            Self::OwedLarge => concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.333" stroke-linecap="round" stroke-linejoin="round">"#,
                r#"<path d="M5.667 3L2.667 6L5.667 9M2.667 6H9.667A3.667 3.667 0 0 1 9.667 13.333H7.333"/></svg>"#
            ),
            Self::Arrow => concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round">"#,
                r#"<path d="M2 6H9.5M7 3.5L9.5 6L7 8.5"/></svg>"#
            ),
            Self::YouSet => concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10" fill="none" stroke="currentColor" stroke-width="1.1" stroke-linecap="round">"#,
                r#"<circle cx="5" cy="3.25" r="1.75"/><path d="M1.75 9C1.75 7.2 3.2 6.25 5 6.25C6.8 6.25 8.25 7.2 8.25 9"/></svg>"#
            ),
            // Paper fills the exclamation's dot (r 0.65); a round cap 1.3
            // wide on a zero-length stroke draws the same dot and keeps
            // the icon an outline.
            Self::Warning => concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 14 14" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round">"#,
                r#"<path d="M7 2.25L12.25 11.25H1.75Z"/><path d="M7 5.75V8"/><path d="M7 9.6L7 9.6" stroke-width="1.3"/></svg>"#
            ),
            Self::Chosen => concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round">"#,
                r#"<path d="M2.5 6.25L4.75 8.5L9.5 3.5"/></svg>"#
            ),
            Self::Plug => concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round">"#,
                r#"<path d="M4.5 1.5V3.5M7.5 1.5V3.5M3 3.5H9V5.5A3 3 0 0 1 3 5.5ZM6 8.5V10.5"/></svg>"#
            ),
            Self::Log => concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round">"#,
                r#"<path d="M4.5 3H10M4.5 6H10M4.5 9H10M2 3H2.5M2 6H2.5M2 9H2.5"/></svg>"#
            ),
            Self::Calendar => concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round">"#,
                r#"<path d="M2 3.5C2 2.95 2.45 2.5 3 2.5H9C9.55 2.5 10 2.95 10 3.5V9.5C10 10.05 9.55 10.5 9 10.5H3C2.45 10.5 2 10.05 2 9.5ZM2 5H10M4.25 1.5V3M7.75 1.5V3"/></svg>"#
            ),
            Self::Backup => concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round">"#,
                r#"<path d="M2 6A4 4 0 1 0 3.2 3.2M2 1.5V3.5H4M6 4V6L7.5 7"/></svg>"#
            ),
            Self::Export => concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round">"#,
                r#"<path d="M6 7.5V1.5M3.75 3.75L6 1.5L8.25 3.75M2 7V10H10V7"/></svg>"#
            ),
            Self::Refused => concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round">"#,
                r#"<circle cx="6" cy="6" r="4.25"/><path d="M3 9L9 3"/></svg>"#
            ),
            Self::Copy => concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round">"#,
                r#"<rect x="4" y="4" width="6.5" height="6.5" rx="1.25"/><path d="M8 2.5V2.25A0.75 0.75 0 0 0 7.25 1.5H2.25A0.75 0.75 0 0 0 1.5 2.25V7.25A0.75 0.75 0 0 0 2.25 8H2.5"/></svg>"#
            ),
            Self::Alert => concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round">"#,
                r#"<circle cx="6" cy="6" r="4.75"/><path d="M6 3.5V6.25M6 8.25V8.3"/></svg>"#
            ),
            Self::Dismiss => concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round">"#,
                r#"<path d="M3 3L9 9M9 3L3 9"/></svg>"#
            ),
            Self::Download => concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 14 14" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round">"#,
                r#"<path d="M7 2V9M4 6L7 9L10 6M2.5 11.5H11.5"/></svg>"#
            ),
            Self::Info => concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 14 14" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round">"#,
                r#"<circle cx="7" cy="7" r="5.5"/><path d="M7 6.25V9.75M7 4.25V4.3"/></svg>"#
            ),
            Self::Reconciled => concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 14 14" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round">"#,
                r#"<path d="M3 7.25L6 10.25L11 4.25"/></svg>"#
            ),
            Self::Mismatch => concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 14 14" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round">"#,
                r#"<circle cx="7" cy="7" r="5.5"/><path d="M7 4.25V7.75M7 9.7V9.75"/></svg>"#
            ),
            Self::Duplicate => concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round">"#,
                r#"<rect x="1.75" y="3.75" width="6.5" height="6.5" rx="1.25"/><path d="M3.75 1.75H9C9.69 1.75 10.25 2.31 10.25 3V8.25"/></svg>"#
            ),
            Self::Balance => concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.1" stroke-linecap="round" stroke-linejoin="round">"#,
                r#"<path d="M6 2V10.25M4 10.25H8M2.25 3.25H9.75M2.25 3.25L1 7H3.5L2.25 3.25ZM9.75 3.25L8.5 7H11L9.75 3.25Z"/></svg>"#
            ),
            Self::Differs => concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round">"#,
                r#"<path d="M2.5 4.5H9.5M2.5 7.5H9.5M7.5 2.25L4.5 9.75"/></svg>"#
            ),
            Self::Excluded => concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round">"#,
                r#"<path d="M6 10.5A4.5 4.5 0 1 0 6 1.5A4.5 4.5 0 0 0 6 10.5ZM2.8 9.2L9.2 2.8"/></svg>"#
            ),
            Self::Locked => concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round">"#,
                r#"<rect x="2.5" y="5.25" width="7" height="4.75" rx="1.1"/><path d="M4 5.25V3.9C4 2.8 4.9 2 6 2C7.1 2 8 2.8 8 3.9V5.25"/></svg>"#
            ),
            Self::DuplicateLarge => concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round">"#,
                r#"<rect x="2.333" y="5" width="8.667" height="8.667" rx="1.667"/><path d="M5 2.333H12C12.92 2.333 13.667 3.08 13.667 4V11"/></svg>"#
            ),
            Self::BalanceLarge => concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round">"#,
                r#"<path d="M8 2.667V13.667M5.333 13.667H10.667M3 4.333H13M3 4.333L1.333 9.333H4.667L3 4.333ZM13 4.333L11.333 9.333H14.667L13 4.333Z"/></svg>"#
            ),
            Self::History => concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round">"#,
                r#"<path d="M2.4 7.25A3.75 3.75 0 1 0 2.9 3.6M2.25 1.75V4H4.5M6 4V6.25L7.5 7.25"/></svg>"#
            ),
            Self::SetCategory => concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.2">"#,
                r#"<rect x="2.5" y="2.5" width="7" height="7" rx="1.5"/></svg>"#
            ),
            Self::Hash => concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round">"#,
                r#"<path d="M4.75 2L3.75 10M8.25 2L7.25 10M2.25 4.5H10M2 7.5H9.75"/></svg>"#
            ),
            Self::Note => concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round">"#,
                r#"<path d="M2.5 3.5H9.5M2.5 6H9.5M2.5 8.5H6.5"/></svg>"#
            ),
            Self::Split => concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round">"#,
                r#"<path d="M1.75 6H4.5L7.25 3.25H10.25M4.5 6L7.25 8.75H10.25"/></svg>"#
            ),
            Self::Share => concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.2">"#,
                r#"<circle cx="6" cy="6" r="4"/><path d="M6 2V10"/></svg>"#
            ),
            Self::Exclude => concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.2">"#,
                r#"<circle cx="6" cy="6" r="4"/><path d="M3.25 8.75L8.75 3.25"/></svg>"#
            ),
            Self::Equals => concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round">"#,
                r#"<path d="M2.5 4.5H9.5M2.5 7.5H9.5"/></svg>"#
            ),
            Self::StartsWith => concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round">"#,
                r#"<path d="M2.5 2.5V9.5M5 6H9.5"/></svg>"#
            ),
            Self::Asterisk => concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round">"#,
                r#"<path d="M6 2.5V9.5M3 4.25L9 7.75M9 4.25L3 7.75"/></svg>"#
            ),
            Self::Lines => concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round">"#,
                r#"<path d="M2.5 3.25H9.5M2.5 6H9.5M2.5 8.75H9.5"/></svg>"#
            ),
            Self::Back => concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round">"#,
                r#"<path d="M7.5 2.5L4 6L7.5 9.5"/></svg>"#
            ),
            Self::Forward => concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round">"#,
                r#"<path d="M4.5 2.5L8 6L4.5 9.5"/></svg>"#
            ),
            Self::ArrowLarge => concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round">"#,
                r#"<path d="M2.667 8H12.667M9.333 4.667L12.667 8L9.333 11.333"/></svg>"#
            ),
            Self::LockedPeriod => concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 14 14" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round">"#,
                r#"<rect x="3" y="6.25" width="8" height="5.25" rx="1.25"/><path d="M4.75 6.25V4.75C4.75 3.5 5.75 2.5 7 2.5C8.25 2.5 9.25 3.5 9.25 4.75V6.25"/></svg>"#
            ),
            Self::Home => concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">"#,
                r#"<path d="M2.5 7L8 2.5L13.5 7V13.25A0.75 0.75 0 0 1 12.75 14H3.25A0.75 0.75 0 0 1 2.5 13.25Z"/><path d="M6.25 14V10H9.75V14"/></svg>"#
            ),
            Self::Ledger => concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">"#,
                r#"<path d="M5.5 4H13.5M5.5 8H13.5M5.5 12H13.5M2.5 4H2.75M2.5 8H2.75M2.5 12H2.75"/></svg>"#
            ),
            Self::Drive => concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">"#,
                r#"<rect x="2" y="9" width="12" height="4.5" rx="1"/><path d="M2 10L4 3.5H12L14 10M11 11.25H11.25"/></svg>"#
            ),
        }
    }

    /// The icon as an element at its own size, in the inherited text
    /// colour until the caller sets one.
    pub fn render(self) -> Svg {
        self.render_at(self.size())
    }

    /// The icon scaled to `side`, strokes included. Only where a spec draws
    /// an icon off its own size, such as the 10px sparkle before an
    /// AI-suggested category.
    pub fn render_at(self, side: Pixels) -> Svg {
        svg()
            .data(self.markup().as_bytes())
            .flex_none()
            .w(side)
            .h(side)
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::px;

    use super::*;

    const ALL: [Glyph; 66] = [
        Glyph::Account,
        Glyph::Pot,
        Glyph::Plus,
        Glyph::Transfer,
        Glyph::Sparkle,
        Glyph::Check,
        Glyph::Close,
        Glyph::ChevronDown,
        Glyph::Panel,
        Glyph::Search,
        Glyph::Minimize,
        Glyph::Maximize,
        Glyph::Settings,
        Glyph::Mark,
        Glyph::Cash,
        Glyph::Asset,
        Glyph::Liability,
        Glyph::Lock,
        Glyph::Chosen,
        Glyph::Inbox,
        Glyph::Reject,
        Glyph::NameTag,
        Glyph::Link,
        Glyph::Arrow,
        Glyph::YouSet,
        Glyph::Warning,
        Glyph::Plug,
        Glyph::Log,
        Glyph::Backup,
        Glyph::Export,
        Glyph::Calendar,
        Glyph::Refused,
        Glyph::Copy,
        Glyph::Alert,
        Glyph::Dismiss,
        Glyph::Download,
        Glyph::Info,
        Glyph::Reconciled,
        Glyph::Mismatch,
        Glyph::Duplicate,
        Glyph::Balance,
        Glyph::Differs,
        Glyph::Excluded,
        Glyph::Locked,
        Glyph::LockedPeriod,
        Glyph::DuplicateLarge,
        Glyph::BalanceLarge,
        Glyph::History,
        Glyph::SetCategory,
        Glyph::Hash,
        Glyph::Note,
        Glyph::Split,
        Glyph::Share,
        Glyph::Exclude,
        Glyph::Equals,
        Glyph::StartsWith,
        Glyph::Asterisk,
        Glyph::Lines,
        Glyph::ArrowLarge,
        Glyph::Back,
        Glyph::Forward,
        Glyph::Owed,
        Glyph::OwedLarge,
        Glyph::Home,
        Glyph::Ledger,
        Glyph::Drive,
    ];

    /// The `viewBox` side in the markup, which `size` must match so strokes
    /// render at their designed width.
    fn view_box_side(markup: &str) -> f32 {
        let start = markup.find("viewBox=\"").expect("has a viewBox") + "viewBox=\"".len();
        let value = &markup[start..start + markup[start..].find('"').expect("closed")];
        let parts: Vec<f32> = value
            .split(' ')
            .map(|n| n.parse().expect("number"))
            .collect();
        assert_eq!(parts[..2], [0., 0.], "viewBox starts at the origin");
        assert_eq!(parts[2], parts[3], "icons are square");
        parts[2]
    }

    #[test]
    fn every_glyph_is_drawn_at_its_view_box() {
        for glyph in ALL {
            let markup = glyph.markup();
            assert_eq!(px(view_box_side(markup)), glyph.size(), "{glyph:?}");
        }
    }

    #[test]
    fn markup_carries_no_colour() {
        // The element's text colour paints the icon; a literal colour in the
        // markup would be a colour outside the theme.
        for glyph in ALL {
            let markup = glyph.markup();
            assert!(!markup.contains('#'), "{glyph:?}");
            for attribute in ["stroke=\"", "fill=\""] {
                for value in markup.split(attribute).skip(1) {
                    let value = &value[..value.find('"').expect("closed")];
                    assert!(
                        value == "currentColor" || value == "none",
                        "{glyph:?}: {attribute}{value}"
                    );
                }
            }
        }
    }

    #[test]
    fn only_the_sparkle_and_the_mark_are_filled() {
        for glyph in ALL {
            let filled = glyph.markup().contains("fill=\"currentColor\"");
            let solid = matches!(glyph, Glyph::Sparkle | Glyph::Mark);
            assert_eq!(filled, solid, "{glyph:?}");
        }
    }

    /// The `d` attributes of every path in `markup`, in order.
    fn path_data(markup: &str) -> Vec<&str> {
        markup
            .split(" d=\"")
            .skip(1)
            .map(|rest| &rest[..rest.find('"').expect("closed")])
            .collect()
    }

    #[test]
    fn the_mark_matches_the_brand_assets() {
        // The SVGs in `assets/brand/` are the mark outside the app (app icon,
        // README); they must draw the same mark as the title bar.
        let mark = path_data(Glyph::Mark.markup());
        assert_eq!(mark.len(), 3, "two arcs and the lens");
        for asset in [
            include_str!("../../../../assets/brand/orre-mark.svg"),
            include_str!("../../../../assets/brand/orre-mark-molten.svg"),
            include_str!("../../../../assets/brand/orre-mark-dark.svg"),
            include_str!("../../../../assets/brand/orre-mark-white.svg"),
            include_str!("../../../../assets/brand/orre-app-icon.svg"),
        ] {
            assert_eq!(path_data(asset), mark);
        }
    }
}
