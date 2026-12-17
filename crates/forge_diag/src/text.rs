//! Showing text taken from source files safely.
//!
//! Source files may contain control characters, terminal escape sequences or
//! invisible characters that reorder or hide text. Anything quoted from a
//! source file goes through these helpers before it reaches a terminal.

/// Whether `c` is invisible or changes how surrounding text is displayed.
///
/// This covers zero-width characters, bidirectional embedding, override and
/// isolate controls (the "Trojan Source" characters), variation selectors and
/// the byte order mark. Control characters such as `\0` are handled
/// separately with [`char::is_control`].
pub fn is_invisible(c: char) -> bool {
    matches!(
        c,
        '\u{00AD}'                 // soft hyphen
            | '\u{034F}'           // combining grapheme joiner
            | '\u{061C}'           // Arabic letter mark
            | '\u{115F}'..='\u{1160}' // Hangul fillers
            | '\u{17B4}'..='\u{17B5}' // Khmer inherent vowels
            | '\u{180E}'           // Mongolian vowel separator
            | '\u{200B}'..='\u{200F}' // zero-width space, joiners, LRM, RLM
            | '\u{202A}'..='\u{202E}' // bidirectional embeddings and overrides
            | '\u{2060}'..='\u{2064}' // word joiner and invisible operators
            | '\u{2066}'..='\u{206F}' // bidirectional isolates, deprecated formatting
            | '\u{3164}'           // Hangul filler
            | '\u{FE00}'..='\u{FE0F}' // variation selectors
            | '\u{FEFF}'           // zero-width no-break space / byte order mark
            | '\u{FFA0}' // halfwidth Hangul filler
    )
}

/// Escapes characters that would be invisible or harmful in a terminal.
///
/// Control characters, invisible characters and whitespace other than a
/// plain space become `\u{...}` escapes; everything else is kept as is. The
/// result never contains a control character, and escaping it again changes
/// nothing.
pub fn escape_for_display(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if c.is_control() || is_invisible(c) || (c.is_whitespace() && c != ' ') {
            out.extend(c.escape_unicode());
        } else {
            out.push(c);
        }
    }
    out
}

/// The number of terminal columns `c` usually occupies.
///
/// This is an approximation of Unicode East Asian Width without a lookup
/// table: CJK, Hangul, fullwidth forms and common emoji count as two columns,
/// everything else as one. It is only used to line up `^` markers.
pub(crate) fn char_width(c: char) -> usize {
    match c as u32 {
        0x1100..=0x115F
        | 0x2E80..=0x303E
        | 0x3041..=0x33FF
        | 0x3400..=0x4DBF
        | 0x4E00..=0x9FFF
        | 0xA000..=0xA4CF
        | 0xAC00..=0xD7A3
        | 0xF900..=0xFAFF
        | 0xFE30..=0xFE4F
        | 0xFF00..=0xFF60
        | 0xFFE0..=0xFFE6
        | 0x1F300..=0x1F64F
        | 0x1F680..=0x1F6FF
        | 0x1F900..=0x1F9FF
        | 0x1FA70..=0x1FAFF
        | 0x20000..=0x2FFFD
        | 0x30000..=0x3FFFD => 2,
        _ => 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_text_is_unchanged() {
        assert_eq!(
            escape_for_display("let x = 1; // café 名前 🦀"),
            "let x = 1; // café 名前 🦀"
        );
    }

    #[test]
    fn control_characters_are_escaped() {
        assert_eq!(escape_for_display("a\u{0}b"), "a\\u{0}b");
        assert_eq!(escape_for_display("\u{1b}[31m"), "\\u{1b}[31m");
        assert_eq!(escape_for_display("tab\there"), "tab\\u{9}here");
        assert_eq!(escape_for_display("\n"), "\\u{a}");
    }

    #[test]
    fn invisible_and_unusual_whitespace_are_escaped() {
        assert_eq!(escape_for_display("a\u{200B}b"), "a\\u{200b}b");
        assert_eq!(escape_for_display("\u{202E}"), "\\u{202e}");
        assert_eq!(escape_for_display("\u{FEFF}"), "\\u{feff}");
        assert_eq!(escape_for_display("a\u{A0}b"), "a\\u{a0}b");
        assert_eq!(escape_for_display("a b"), "a b");
    }

    #[test]
    fn escaping_is_idempotent_and_removes_all_controls() {
        let once = escape_for_display("\u{0}\u{7f}\u{200B}x\u{2028}");
        assert_eq!(escape_for_display(&once), once);
        assert!(!once.chars().any(|c| c.is_control() || is_invisible(c)));
    }

    #[test]
    fn invisible_set_matches_expectations() {
        for c in [
            '\u{200B}', '\u{200D}', '\u{202A}', '\u{2066}', '\u{FEFF}', '\u{00AD}',
        ] {
            assert!(is_invisible(c), "{:?}", c);
        }
        for c in ['a', ' ', 'é', '名', '🦀', '\u{0}'] {
            assert!(!is_invisible(c), "{:?}", c);
        }
    }

    #[test]
    fn wide_characters_take_two_columns() {
        assert_eq!(char_width('a'), 1);
        assert_eq!(char_width('é'), 1);
        assert_eq!(char_width('名'), 2);
        assert_eq!(char_width('한'), 2);
        assert_eq!(char_width('🦀'), 2);
        assert_eq!(char_width('Ａ'), 2); // fullwidth A
    }
}
