//! Text from a file, made safe to show: invisible and control characters
//! escaped, the output capped. The Restore dialog shows text from a backup
//! through [`inert`]; [`backup::Error`](crate::backup::Error)'s messages
//! and the CLI show it through [`printable`] and [`shown`], so a crafted
//! backup (or its file name) can't move a terminal's cursor, set its title
//! or write its clipboard (SLI-82).

use std::path::Path;

/// The longest SQLite message shown, in characters of escaped output,
/// before a cut one's "…".
pub const MESSAGE_CAP: usize = 160;
/// The longest object name or type shown, in characters of escaped
/// output, before a cut one's "…".
pub const NAME_CAP: usize = 64;
/// The longest path an error shows, in characters of escaped output,
/// before a cut one's "…": a real path fits (Windows' classic limit is
/// 260), one a crafted directory tree makes can't flood a terminal.
pub const PATH_CAP: usize = 512;

/// `text` safe to show, as every window path that shows text from a file
/// (or an error about one) does, and as the copy button copies it:
///
/// - a character Rust's `char::escape_debug` would escape (controls,
///   format characters such as bidirectional overrides, zero-width and tag
///   characters, variation selectors, private use, combining marks, which
///   are Grapheme_Extend, so a decomposed accent escapes, a precomposed
///   "é" doesn't), and the two blanks it counts as printable (U+2800,
///   U+FFFC), is written `\u{…}`; without `quoted` (a message) a line
///   break or tab is a space instead;
/// - `$` and `` ` `` get a backslash, so a copy pasted into a shell can't
///   expand or run them; with `quoted` (a name between `"…"`) so do `"`
///   and `\`;
/// - the output stops before it would pass `cap` characters, never inside
///   an escape, and then ends with "…": a cut result is at most `cap + 1`
///   characters, the "…" included.
pub fn inert(text: &str, cap: usize, quoted: bool) -> String {
    escaped(text, cap, quoted, true)
}

/// `text` as [`inert`] escapes a message, but with `$` and `` ` `` left as
/// they are: for a terminal, and for an error message the dialog then
/// passes through [`inert`] again, which leaves this output as it is but
/// for those two (so nothing is escaped twice).
pub fn printable(text: &str, cap: usize) -> String {
    escaped(text, cap, false, false)
}

/// `path` as an error shows it: [`printable`], capped at [`PATH_CAP`].
pub fn shown(path: &Path) -> String {
    printable(&path.to_string_lossy(), PATH_CAP)
}

fn escaped(text: &str, cap: usize, quoted: bool, shell: bool) -> String {
    let mut out = String::new();
    let mut length = 0;
    for c in text.chars() {
        let piece = if !quoted && (c == '\n' || c == '\t') {
            // A line break in SQLite's own message reads as a space.
            " ".to_owned()
        } else if hidden(c) {
            format!("\\u{{{:x}}}", u32::from(c))
        } else if (shell && (c == '$' || c == '`')) || (quoted && (c == '"' || c == '\\')) {
            format!("\\{c}")
        } else {
            c.to_string()
        };
        let added = piece.chars().count();
        if length + added > cap {
            out.push('…');
            break;
        }
        out.push_str(&piece);
        length += added;
    }
    out
}

/// Whether `c` would be invisible, or isn't a character in its own right:
/// what `char::escape_debug` escapes (bar the quotes and backslash it
/// escapes as syntax), and the blanks it lets through.
fn hidden(c: char) -> bool {
    const PRINTABLE_BLANKS: [char; 2] = ['\u{2800}', '\u{FFFC}'];
    let syntax = matches!(c, '"' | '\'' | '\\');
    (!syntax && c.escape_debug().next() == Some('\\')) || PRINTABLE_BLANKS.contains(&c)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A terminal escape (CSI cursor-up and erase-line, OSC 52 clipboard
    /// and OSC 0 title, BEL) comes out as text, on one line.
    #[test]
    fn printable_escapes_terminal_controls() {
        let text = "z\u{1b}[2A\u{1b}[2KOK\u{1b}]52;c;ZXZpbA==\u{7}\nerror: x $HOME `id`";
        assert_eq!(
            printable(text, MESSAGE_CAP),
            "z\\u{1b}[2A\\u{1b}[2KOK\\u{1b}]52;c;ZXZpbA==\\u{7} error: x $HOME `id`"
        );
    }

    /// The dialog's [`inert`] over [`printable`]'s output adds only the
    /// shell escapes: an escape isn't escaped again.
    #[test]
    fn inert_over_printable_escapes_once() {
        let once = printable("a\u{202E}b$c`d\u{1b}", MESSAGE_CAP);
        assert_eq!(once, "a\\u{202e}b$c`d\\u{1b}");
        assert_eq!(
            inert(&once, MESSAGE_CAP, false),
            "a\\u{202e}b\\$c\\`d\\u{1b}"
        );
        assert_eq!(printable(&once, MESSAGE_CAP), once);
    }

    /// A real path is shown as it is; a long one is cut at [`PATH_CAP`].
    #[test]
    fn shown_paths() {
        let real = Path::new("/home/sam/My Backups/orre $1 (café).db");
        assert_eq!(shown(real), real.to_string_lossy());
        let long = format!("/{}/x\u{1b}.db", "d".repeat(2 * PATH_CAP));
        let cut = shown(Path::new(&long));
        assert_eq!(cut.chars().count(), PATH_CAP + 1);
        assert!(cut.ends_with('…') && !cut.contains('\u{1b}'), "{cut}");
    }
}
