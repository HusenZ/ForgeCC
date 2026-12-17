//! Plain-text rendering of diagnostics for terminals.
//!
//! The format follows rustc's, which many programmers already know:
//!
//! ```text
//! error[E0105]: integer literal `007` has leading zeros
//!  --> demo.forge:2:13
//!   |
//! 2 |     let x = 007;
//!   |             ^^^
//!   |
//!   = note: leading zeros are not allowed
//!   = help: write `7`
//! ```
//!
//! Rendering never panics: a label whose file is missing from the
//! [`SourceMap`] is shown without a snippet, and spans are clamped to their
//! line.

use forge_base::{FileId, SourceFile, SourceMap};

use crate::diagnostic::{Diagnostic, Label, Severity};
use crate::text::{char_width, escape_for_display, is_invisible};

/// Options that control how diagnostics are rendered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RenderOptions {
    /// Emit ANSI colour escape codes.
    pub color: bool,
    /// Number of spaces a tab character expands to in source snippets.
    pub tab_width: usize,
}

impl Default for RenderOptions {
    fn default() -> RenderOptions {
        RenderOptions {
            color: false,
            tab_width: 4,
        }
    }
}

/// Renders one diagnostic. The result ends with a newline.
pub fn render(diagnostic: &Diagnostic, sources: &SourceMap, options: &RenderOptions) -> String {
    let painter = Painter {
        enabled: options.color,
    };
    let severity = severity_style(diagnostic.severity);
    let mut lines = Vec::new();

    lines.push(format!(
        "{}{}",
        painter.paint(
            &format!("{}[{}]", diagnostic.severity.as_str(), diagnostic.code),
            severity
        ),
        painter.paint(
            &format!(": {}", escape_for_display(&diagnostic.message)),
            BOLD
        ),
    ));

    let groups = group_by_file(diagnostic);
    let width = gutter_width(&groups, sources);
    let pad = " ".repeat(width);
    let bar = painter.paint("|", GUTTER);

    for (index, (file_id, marks)) in groups.iter().enumerate() {
        let arrow = painter.paint(if index == 0 { "-->" } else { ":::" }, GUTTER);
        let Some(file) = sources.get(*file_id) else {
            lines.push(format!("{pad}{arrow} <unknown file {}>", file_id.raw()));
            continue;
        };
        let at = file.line_col(marks[0].label.span.lo());
        lines.push(format!(
            "{pad}{arrow} {}:{}:{}",
            escape_for_display(file.name()),
            at.line,
            at.col
        ));
        lines.push(format!("{pad} {bar}"));
        let snippet = Snippet {
            file,
            width,
            options,
            painter,
            primary_style: severity,
        };
        snippet.render(marks, &mut lines);
    }

    if !diagnostic.notes.is_empty() || !diagnostic.help.is_empty() {
        lines.push(format!("{pad} {bar}"));
        for note in &diagnostic.notes {
            let kind = painter.paint("note", BOLD);
            lines.push(format!("{pad} = {kind}: {}", escape_for_display(note)));
        }
        for help in &diagnostic.help {
            let kind = painter.paint("help", BOLD);
            lines.push(format!("{pad} = {kind}: {}", escape_for_display(help)));
        }
    }

    let mut out = String::new();
    for line in &lines {
        out.push_str(line.trim_end());
        out.push('\n');
    }
    out
}

/// Renders several diagnostics, separated by blank lines.
pub fn render_all(
    diagnostics: &[Diagnostic],
    sources: &SourceMap,
    options: &RenderOptions,
) -> String {
    diagnostics
        .iter()
        .map(|diagnostic| render(diagnostic, sources, options))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The closing line printed after a run's diagnostics, such as
/// `error: aborting due to 2 previous errors`. Returns `None` for zero errors.
pub fn render_summary(errors: usize, options: &RenderOptions) -> Option<String> {
    let painter = Painter {
        enabled: options.color,
    };
    let label = painter.paint("error", severity_style(Severity::Error));
    match errors {
        0 => None,
        1 => Some(format!("{label}: aborting due to 1 previous error\n")),
        n => Some(format!("{label}: aborting due to {n} previous errors\n")),
    }
}

/// A label and whether it is the diagnostic's primary label.
struct Mark<'a> {
    label: &'a Label,
    primary: bool,
}

/// Groups labels by file, keeping the primary label's file first.
fn group_by_file(diagnostic: &Diagnostic) -> Vec<(FileId, Vec<Mark<'_>>)> {
    let primary = Mark {
        label: &diagnostic.primary,
        primary: true,
    };
    let secondary = diagnostic.secondary.iter().map(|label| Mark {
        label,
        primary: false,
    });
    let mut groups: Vec<(FileId, Vec<Mark<'_>>)> = Vec::new();
    for mark in std::iter::once(primary).chain(secondary) {
        let file = mark.label.span.file();
        match groups.iter_mut().find(|(id, _)| *id == file) {
            Some((_, marks)) => marks.push(mark),
            None => groups.push((file, vec![mark])),
        }
    }
    groups
}

/// The width of the line-number gutter: the digits in the largest line shown.
fn gutter_width(groups: &[(FileId, Vec<Mark<'_>>)], sources: &SourceMap) -> usize {
    let largest = groups
        .iter()
        .filter_map(|(id, marks)| sources.get(*id).map(|file| (file, marks)))
        .flat_map(|(file, marks)| marks.iter().map(|m| file.line_col(m.label.span.lo()).line))
        .max()
        .unwrap_or(1);
    largest.to_string().len()
}

/// A label resolved to a line and a byte range within that line.
struct Placed<'a> {
    line: u32,
    start: usize,
    end: usize,
    primary: bool,
    message: &'a str,
}

/// Renders the source lines of one file with markers under them.
struct Snippet<'a> {
    file: &'a SourceFile,
    width: usize,
    options: &'a RenderOptions,
    painter: Painter,
    primary_style: Style,
}

impl Snippet<'_> {
    fn render(&self, marks: &[Mark<'_>], lines: &mut Vec<String>) {
        let mut placed: Vec<Placed<'_>> = marks.iter().map(|mark| self.place(mark)).collect();
        placed.sort_by_key(|p| (p.line, p.start));

        let pad = " ".repeat(self.width);
        let bar = self.painter.paint("|", GUTTER);
        let mut previous: Option<u32> = None;
        let mut index = 0;
        while index < placed.len() {
            let line = placed[index].line;
            let next = placed[index..]
                .iter()
                .position(|p| p.line != line)
                .map_or(placed.len(), |offset| index + offset);

            if let Some(previous) = previous {
                if line == previous + 2 {
                    self.source_line(previous + 1, lines);
                } else if line > previous + 2 {
                    lines.push("...".to_owned());
                }
            }
            let display = self.source_line(line, lines);
            for p in &placed[index..next] {
                let start = display.column(p.start);
                let end = display.column(p.end).max(start + 1);
                let (marker, style) = if p.primary {
                    ("^", self.primary_style)
                } else {
                    ("-", GUTTER)
                };
                let markers = marker.repeat(end - start);
                let message = escape_for_display(p.message);
                let text = if message.is_empty() {
                    markers
                } else {
                    format!("{markers} {message}")
                };
                lines.push(format!(
                    "{pad} {bar} {}{}",
                    " ".repeat(start),
                    self.painter.paint(&text, style)
                ));
            }
            previous = Some(line);
            index = next;
        }
    }

    /// Pushes one numbered source line and returns its display form.
    fn source_line(&self, line: u32, lines: &mut Vec<String>) -> DisplayLine {
        let display = DisplayLine::new(
            self.file.line_text(line).unwrap_or(""),
            self.options.tab_width,
        );
        let number = self
            .painter
            .paint(&format!("{line:>width$}", width = self.width), GUTTER);
        let bar = self.painter.paint("|", GUTTER);
        lines.push(format!("{number} {bar} {}", display.text));
        display
    }

    /// Resolves a label to its first line. A span that runs onto later lines
    /// is marked to the end of its first line.
    fn place<'m>(&self, mark: &Mark<'m>) -> Placed<'m> {
        let span = mark.label.span;
        let line = self.file.line_col(span.lo()).line;
        let range = self.file.line_range(line).unwrap_or(0..0);
        let text_len = self.file.line_text(line).map_or(0, str::len);
        let line_end = range.start + text_len;
        let lo = (span.lo() as usize).clamp(range.start, line_end);
        let hi = (span.hi() as usize).clamp(lo, line_end);
        Placed {
            line,
            start: lo - range.start,
            end: hi - range.start,
            primary: mark.primary,
            message: &mark.label.message,
        }
    }
}

/// A source line prepared for display: tabs expanded, control and invisible
/// characters replaced, and a map from byte offsets to display columns.
struct DisplayLine {
    text: String,
    /// `(byte offset in the line, display column)` for each character.
    columns: Vec<(usize, usize)>,
    len: usize,
    width: usize,
}

impl DisplayLine {
    const REPLACEMENT: char = '\u{FFFD}';

    fn new(line: &str, tab_width: usize) -> DisplayLine {
        let mut text = String::with_capacity(line.len());
        let mut columns = Vec::new();
        let mut width = 0;
        for (offset, c) in line.char_indices() {
            columns.push((offset, width));
            if c == '\t' {
                text.extend(std::iter::repeat_n(' ', tab_width));
                width += tab_width;
            } else if c.is_control() || is_invisible(c) {
                text.push(DisplayLine::REPLACEMENT);
                width += 1;
            } else {
                text.push(c);
                width += char_width(c);
            }
        }
        DisplayLine {
            text,
            columns,
            len: line.len(),
            width,
        }
    }

    /// The display column of the character at or containing `offset`, or the
    /// line's full width for offsets at or past its end.
    fn column(&self, offset: usize) -> usize {
        if offset >= self.len {
            return self.width;
        }
        match self
            .columns
            .binary_search_by_key(&offset, |&(start, _)| start)
        {
            Ok(index) => self.columns[index].1,
            Err(index) => self.columns[index.saturating_sub(1)].1,
        }
    }
}

#[derive(Clone, Copy)]
struct Style(&'static str);

const BOLD: Style = Style("\x1b[1m");
const GUTTER: Style = Style("\x1b[1;34m");
const RESET: &str = "\x1b[0m";

const fn severity_style(severity: Severity) -> Style {
    match severity {
        Severity::Error => Style("\x1b[1;31m"),
        Severity::Warning => Style("\x1b[1;33m"),
        Severity::Note => Style("\x1b[1;32m"),
    }
}

#[derive(Clone, Copy)]
struct Painter {
    enabled: bool,
}

impl Painter {
    fn paint(self, text: &str, style: Style) -> String {
        if self.enabled && !text.is_empty() {
            format!("{}{text}{RESET}", style.0)
        } else {
            text.to_owned()
        }
    }
}

#[cfg(test)]
mod tests {
    use forge_base::Span;

    use super::*;
    use crate::code::DiagnosticCode;

    const CODE: DiagnosticCode = DiagnosticCode::UnexpectedCharacter;

    fn setup(text: &str) -> (SourceMap, FileId) {
        let mut sources = SourceMap::new();
        let id = sources.add("t.forge", text).unwrap();
        (sources, id)
    }

    fn plain(diagnostic: &Diagnostic, sources: &SourceMap) -> String {
        render(diagnostic, sources, &RenderOptions::default())
    }

    #[test]
    fn single_unlabelled_span() {
        let (sources, f) = setup("let x = 5 @ 3;\n");
        let d = Diagnostic::error(CODE, "unexpected character `@`", Span::new(f, 10, 11));
        assert_eq!(
            plain(&d, &sources),
            "\
error[E0101]: unexpected character `@`
 --> t.forge:1:11
  |
1 | let x = 5 @ 3;
  |           ^
"
        );
    }

    #[test]
    fn label_notes_and_help() {
        let (sources, f) = setup("a = b & c;");
        let d = Diagnostic::error(CODE, "unexpected character `&`", Span::new(f, 6, 7))
            .with_primary_label("not an operator")
            .with_note("first note")
            .with_help("use `&&`");
        assert_eq!(
            plain(&d, &sources),
            "\
error[E0101]: unexpected character `&`
 --> t.forge:1:7
  |
1 | a = b & c;
  |       ^ not an operator
  |
  = note: first note
  = help: use `&&`
"
        );
    }

    #[test]
    fn multi_character_span_gets_one_marker_per_column() {
        let (sources, f) = setup("let x = 007;");
        let d = Diagnostic::error(
            DiagnosticCode::LeadingZeros,
            "leading zeros",
            Span::new(f, 8, 11),
        );
        assert!(plain(&d, &sources).ends_with("1 | let x = 007;\n  |         ^^^\n"));
    }

    #[test]
    fn secondary_label_on_an_earlier_line_with_a_gap() {
        let text = "fn f() {\n    let r = 1;\n    let a = 2;\n    let b = 3;\n    r = 2;\n}\n";
        let (sources, f) = setup(text);
        let d = Diagnostic::error(CODE, "cannot assign twice", Span::new(f, 58, 63))
            .with_primary_label("assigned again")
            .with_secondary(Span::new(f, 17, 18), "declared here");
        assert_eq!(
            plain(&d, &sources),
            "\
error[E0101]: cannot assign twice
 --> t.forge:5:5
  |
2 |     let r = 1;
  |         - declared here
...
5 |     r = 2;
  |     ^^^^^ assigned again
"
        );
    }

    #[test]
    fn a_single_skipped_line_is_printed_instead_of_dots() {
        let (sources, f) = setup("a\nb\nc\n");
        let d =
            Diagnostic::error(CODE, "m", Span::new(f, 4, 5)).with_secondary(Span::new(f, 0, 1), "");
        assert_eq!(
            plain(&d, &sources),
            "\
error[E0101]: m
 --> t.forge:3:1
  |
1 | a
  | -
2 | b
3 | c
  | ^
"
        );
    }

    #[test]
    fn two_labels_on_one_line_are_ordered_by_column() {
        let (sources, f) = setup("let y: bool = 3;");
        let d = Diagnostic::error(CODE, "mismatched types", Span::new(f, 14, 15))
            .with_primary_label("found `int`")
            .with_secondary(Span::new(f, 7, 11), "expected due to this");
        assert_eq!(
            plain(&d, &sources),
            "\
error[E0101]: mismatched types
 --> t.forge:1:15
  |
1 | let y: bool = 3;
  |        ---- expected due to this
  |               ^ found `int`
"
        );
    }

    #[test]
    fn tabs_are_expanded_and_markers_follow_them() {
        let (sources, f) = setup("\tx @");
        let d = Diagnostic::error(CODE, "m", Span::new(f, 3, 4));
        assert_eq!(
            plain(&d, &sources),
            "error[E0101]: m\n --> t.forge:1:4\n  |\n1 |     x @\n  |       ^\n"
        );
    }

    #[test]
    fn wide_characters_shift_markers_by_two_columns() {
        let (sources, f) = setup("名 @");
        let d = Diagnostic::error(CODE, "m", Span::new(f, 4, 5));
        assert!(plain(&d, &sources).ends_with("1 | 名 @\n  |    ^\n"));
    }

    #[test]
    fn marker_under_a_multibyte_character_is_one_column_wide() {
        let (sources, f) = setup("x é");
        let d = Diagnostic::error(CODE, "m", Span::new(f, 2, 4));
        assert!(plain(&d, &sources).ends_with("1 | x é\n  |   ^\n"));
    }

    #[test]
    fn control_characters_never_reach_the_terminal() {
        let (sources, f) = setup("a\u{1b}[2Jb");
        let d =
            Diagnostic::error(CODE, "bad \u{1b} char", Span::new(f, 1, 2)).with_note("note \u{7}");
        let out = plain(&d, &sources);
        assert!(!out.contains('\u{1b}') && !out.contains('\u{7}'), "{out:?}");
        assert!(out.contains("bad \\u{1b} char"));
        assert!(out.contains("1 | a\u{FFFD}[2Jb\n  |  ^\n"));
    }

    #[test]
    fn empty_span_at_end_of_file_after_newline() {
        let (sources, f) = setup("ab\n");
        let d = Diagnostic::error(CODE, "m", Span::empty(f, 3));
        assert_eq!(
            plain(&d, &sources),
            "error[E0101]: m\n --> t.forge:2:1\n  |\n2 |\n  | ^\n"
        );
    }

    #[test]
    fn gutter_widens_for_two_digit_lines() {
        let text = "\n".repeat(9) + "x";
        let (sources, f) = setup(&text);
        let d = Diagnostic::error(CODE, "m", Span::new(f, 9, 10));
        assert_eq!(
            plain(&d, &sources),
            "error[E0101]: m\n  --> t.forge:10:1\n   |\n10 | x\n   | ^\n"
        );
    }

    #[test]
    fn multi_line_span_is_marked_to_the_end_of_its_first_line() {
        let (sources, f) = setup("fn f() {\n}\n");
        let d = Diagnostic::error(CODE, "m", Span::new(f, 7, 10));
        assert!(plain(&d, &sources).ends_with("1 | fn f() {\n  |        ^\n"));
    }

    #[test]
    fn crlf_is_not_shown() {
        let (sources, f) = setup("ab\r\n@\r\n");
        let d = Diagnostic::error(CODE, "m", Span::new(f, 4, 5));
        assert!(plain(&d, &sources).ends_with("2 | @\n  | ^\n"));
    }

    #[test]
    fn missing_file_is_reported_without_a_snippet() {
        let sources = SourceMap::new();
        let d = Diagnostic::error(CODE, "m", Span::new(FileId::from_raw(9), 0, 1)).with_help("h");
        assert_eq!(
            plain(&d, &sources),
            "error[E0101]: m\n --> <unknown file 9>\n  |\n  = help: h\n"
        );
    }

    #[test]
    fn secondary_label_in_another_file() {
        let mut sources = SourceMap::new();
        let a = sources.add("a.forge", "x @").unwrap();
        let b = sources.add("b.forge", "y").unwrap();
        let d = Diagnostic::error(CODE, "m", Span::new(a, 2, 3))
            .with_secondary(Span::new(b, 0, 1), "there");
        assert_eq!(
            plain(&d, &sources),
            "\
error[E0101]: m
 --> a.forge:1:3
  |
1 | x @
  |   ^
 ::: b.forge:1:1
  |
1 | y
  | - there
"
        );
    }

    #[test]
    fn colour_wraps_parts_in_ansi_codes() {
        let (sources, f) = setup("@");
        let d = Diagnostic::error(CODE, "m", Span::new(f, 0, 1));
        let options = RenderOptions {
            color: true,
            ..RenderOptions::default()
        };
        let out = render(&d, &sources, &options);
        assert!(
            out.starts_with("\x1b[1;31merror[E0101]\x1b[0m\x1b[1m: m\x1b[0m\n"),
            "{out:?}"
        );
        assert!(out.contains("\x1b[1;31m^\x1b[0m"));
    }

    #[test]
    fn render_all_separates_diagnostics_with_blank_lines() {
        let (sources, f) = setup("@ #");
        let first = Diagnostic::error(CODE, "a", Span::new(f, 0, 1));
        let second = Diagnostic::error(CODE, "b", Span::new(f, 2, 3));
        let out = render_all(
            &[first.clone(), second.clone()],
            &sources,
            &RenderOptions::default(),
        );
        let expected = format!("{}\n{}", plain(&first, &sources), plain(&second, &sources));
        assert_eq!(out, expected);
        assert_eq!(render_all(&[], &sources, &RenderOptions::default()), "");
    }

    #[test]
    fn summary_line() {
        let options = RenderOptions::default();
        assert_eq!(render_summary(0, &options), None);
        assert_eq!(
            render_summary(1, &options).as_deref(),
            Some("error: aborting due to 1 previous error\n")
        );
        assert_eq!(
            render_summary(3, &options).as_deref(),
            Some("error: aborting due to 3 previous errors\n")
        );
    }

    #[test]
    fn display_line_columns() {
        let line = DisplayLine::new("\té名x", 4);
        assert_eq!(line.text, "    é名x");
        assert_eq!(line.column(0), 0);
        assert_eq!(line.column(1), 4); // 'é'
        assert_eq!(line.column(2), 4); // inside 'é'
        assert_eq!(line.column(3), 5); // '名'
        assert_eq!(line.column(6), 7); // 'x'
        assert_eq!(line.column(7), 8); // end
        assert_eq!(line.column(99), 8);
        assert_eq!(DisplayLine::new("", 4).column(0), 0);
    }
}
