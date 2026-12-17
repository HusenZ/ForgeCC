//! Source files and the map that owns them.

use std::fmt;
use std::ops::Range;

use crate::span::{FileId, Span};

/// The largest source file, in bytes, that ForgeCC accepts.
///
/// Spans store `u32` byte offsets, so every offset in a file, including the
/// end-of-file offset, must fit in 32 bits.
pub const MAX_SOURCE_LEN: usize = u32::MAX as usize;

/// Why a file could not be added to a [`SourceMap`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SourceError {
    /// The file is larger than [`MAX_SOURCE_LEN`] bytes.
    TooLarge {
        /// The name the file was added under.
        name: String,
        /// The file's length in bytes.
        len: usize,
    },
    /// The map already holds `u32::MAX` files.
    TooManyFiles,
}

impl fmt::Display for SourceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SourceError::TooLarge { name, len } => write!(
                f,
                "source file `{name}` is {len} bytes; the maximum is {MAX_SOURCE_LEN} bytes"
            ),
            SourceError::TooManyFiles => write!(f, "too many source files"),
        }
    }
}

impl std::error::Error for SourceError {}

/// A 1-based line and column position.
///
/// Only `\n` ends a line (so `\r\n` works as expected and a lone `\r` does
/// not start a new line). `col` counts Unicode scalar values (Rust `char`s)
/// from the start of the line: not bytes, and not terminal cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LineCol {
    /// The 1-based line number.
    pub line: u32,
    /// The 1-based column number, in characters.
    pub col: u32,
}

impl fmt::Display for LineCol {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.line, self.col)
    }
}

/// One source file: its display name, its text and a precomputed line table.
#[derive(Debug)]
pub struct SourceFile {
    id: FileId,
    name: String,
    text: String,
    /// Byte offset of the first character of each line. Starts with 0, so a
    /// file always has at least one (possibly empty) line.
    line_starts: Vec<u32>,
    /// Whether each line is pure ASCII, which makes column lookup O(1).
    ascii_lines: Vec<bool>,
}

impl SourceFile {
    fn new(id: FileId, name: String, text: String) -> SourceFile {
        let mut line_starts = vec![0];
        let mut ascii_lines = Vec::new();
        let mut line_is_ascii = true;
        for (offset, byte) in text.bytes().enumerate() {
            if byte == b'\n' {
                ascii_lines.push(line_is_ascii);
                line_is_ascii = true;
                line_starts.push(to_u32(offset + 1));
            } else if !byte.is_ascii() {
                line_is_ascii = false;
            }
        }
        ascii_lines.push(line_is_ascii);
        SourceFile {
            id,
            name,
            text,
            line_starts,
            ascii_lines,
        }
    }

    /// This file's ID in its [`SourceMap`].
    pub fn id(&self) -> FileId {
        self.id
    }

    /// The name shown in diagnostics, usually the path as the user typed it.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The full source text.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The length of the text in bytes.
    pub fn len(&self) -> u32 {
        to_u32(self.text.len())
    }

    /// Whether the file is empty.
    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// Creates a span in this file from a byte range.
    ///
    /// The range is clamped to the file, so this never produces a span that
    /// points past the end of the text.
    pub fn span(&self, range: Range<usize>) -> Span {
        let hi = range.end.min(self.text.len());
        let lo = range.start.min(hi);
        Span::new(self.id, to_u32(lo), to_u32(hi))
    }

    /// An empty span at the very end of the file.
    pub fn end_span(&self) -> Span {
        Span::empty(self.id, self.len())
    }

    /// The number of lines. A file ending in `\n` has a final empty line, so
    /// `"a\n"` has two lines and `""` has one.
    pub fn line_count(&self) -> u32 {
        to_u32(self.line_starts.len())
    }

    /// Converts a byte offset to a 1-based line and column.
    ///
    /// Offsets past the end are clamped to the end. An offset inside a
    /// multi-byte character is treated as the start of that character.
    pub fn line_col(&self, offset: u32) -> LineCol {
        let offset = self.floor_char_boundary((offset as usize).min(self.text.len()));
        let index = self
            .line_starts
            .partition_point(|&start| start as usize <= offset)
            .saturating_sub(1);
        let start = self.line_starts[index] as usize;
        let col = if self.ascii_lines[index] {
            offset - start
        } else {
            self.text[start..offset].chars().count()
        };
        LineCol {
            line: to_u32(index + 1),
            col: to_u32(col + 1),
        }
    }

    /// The byte range of a 1-based line, excluding its `\n` terminator.
    ///
    /// A `\r` before the `\n` is included; [`line_text`](Self::line_text)
    /// strips it. Returns `None` for line 0 or lines past the end.
    pub fn line_range(&self, line: u32) -> Option<Range<usize>> {
        let index = (line as usize).checked_sub(1)?;
        let start = *self.line_starts.get(index)? as usize;
        let end = match self.line_starts.get(index + 1) {
            Some(&next) => next as usize - 1,
            None => self.text.len(),
        };
        Some(start..end)
    }

    /// The text of a 1-based line without its line terminator (`\n` or
    /// `\r\n`). Returns `None` for line 0 or lines past the end.
    pub fn line_text(&self, line: u32) -> Option<&str> {
        let text = &self.text[self.line_range(line)?];
        Some(text.strip_suffix('\r').unwrap_or(text))
    }

    /// The text covered by `span`.
    ///
    /// Returns `None` if the span belongs to another file, extends past the
    /// end of the text or does not fall on character boundaries.
    pub fn slice(&self, span: Span) -> Option<&str> {
        if span.file() != self.id {
            return None;
        }
        self.text.get(span.range())
    }

    fn floor_char_boundary(&self, mut offset: usize) -> usize {
        while offset > 0 && !self.text.is_char_boundary(offset) {
            offset -= 1;
        }
        offset
    }
}

/// Owns every source file in a compilation and hands out their [`FileId`]s.
#[derive(Debug, Default)]
pub struct SourceMap {
    files: Vec<SourceFile>,
}

impl SourceMap {
    /// Creates an empty map.
    pub fn new() -> SourceMap {
        SourceMap::default()
    }

    /// Adds a file and returns its ID.
    ///
    /// `name` is only used for display. Fails if the text is longer than
    /// [`MAX_SOURCE_LEN`] bytes or the map is full.
    pub fn add(
        &mut self,
        name: impl Into<String>,
        text: impl Into<String>,
    ) -> Result<FileId, SourceError> {
        let name = name.into();
        let text = text.into();
        check_len(&name, text.len())?;
        let raw = u32::try_from(self.files.len()).map_err(|_| SourceError::TooManyFiles)?;
        let id = FileId::from_raw(raw);
        self.files.push(SourceFile::new(id, name, text));
        Ok(id)
    }

    /// Looks up a file, returning `None` for an ID this map did not create.
    pub fn get(&self, id: FileId) -> Option<&SourceFile> {
        self.files.get(id.index())
    }

    /// Looks up a file.
    ///
    /// # Panics
    ///
    /// Panics if `id` was not created by this map. Use [`get`](Self::get)
    /// when that can happen.
    pub fn file(&self, id: FileId) -> &SourceFile {
        match self.get(id) {
            Some(file) => file,
            None => panic!("{id:?} does not belong to this source map"),
        }
    }

    /// All files, in the order they were added.
    pub fn files(&self) -> impl Iterator<Item = &SourceFile> {
        self.files.iter()
    }

    /// The number of files.
    pub fn len(&self) -> usize {
        self.files.len()
    }

    /// Whether the map holds no files.
    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }
}

fn check_len(name: &str, len: usize) -> Result<(), SourceError> {
    if len > MAX_SOURCE_LEN {
        return Err(SourceError::TooLarge {
            name: name.to_owned(),
            len,
        });
    }
    Ok(())
}

/// Converts an in-file offset to `u32`. Files are at most
/// [`MAX_SOURCE_LEN`] bytes, so this never saturates for valid offsets.
fn to_u32(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(text: &str) -> (SourceMap, FileId) {
        let mut map = SourceMap::new();
        let id = map.add("test.forge", text).unwrap();
        (map, id)
    }

    fn lc(line: u32, col: u32) -> LineCol {
        LineCol { line, col }
    }

    #[test]
    fn ids_are_sequential_and_files_are_retrievable() {
        let mut map = SourceMap::new();
        assert!(map.is_empty());
        let a = map.add("a.forge", "fn").unwrap();
        let b = map.add("b.forge", "let").unwrap();
        assert_eq!((a.raw(), b.raw()), (0, 1));
        assert_eq!(map.len(), 2);
        assert_eq!(map.file(a).name(), "a.forge");
        assert_eq!(map.file(b).text(), "let");
        assert_eq!(map.file(b).id(), b);
        let names: Vec<&str> = map.files().map(SourceFile::name).collect();
        assert_eq!(names, ["a.forge", "b.forge"]);
    }

    #[test]
    fn unknown_ids_are_not_found() {
        let (map, _) = file("x");
        assert!(map.get(FileId::from_raw(7)).is_none());
    }

    #[test]
    #[should_panic(expected = "does not belong to this source map")]
    fn file_panics_on_unknown_id() {
        let (map, _) = file("x");
        let _ = map.file(FileId::from_raw(7));
    }

    #[test]
    fn line_col_in_ascii_text() {
        let (map, id) = file("ab\ncd");
        let f = map.file(id);
        assert_eq!(f.line_col(0), lc(1, 1));
        assert_eq!(f.line_col(1), lc(1, 2));
        assert_eq!(f.line_col(2), lc(1, 3)); // the newline itself
        assert_eq!(f.line_col(3), lc(2, 1));
        assert_eq!(f.line_col(5), lc(2, 3)); // end of file
        assert_eq!(f.line_count(), 2);
    }

    #[test]
    fn trailing_newline_starts_an_empty_last_line() {
        let (map, id) = file("a\n");
        let f = map.file(id);
        assert_eq!(f.line_count(), 2);
        assert_eq!(f.line_col(2), lc(2, 1));
        assert_eq!(f.line_text(2), Some(""));
    }

    #[test]
    fn empty_file_has_one_empty_line() {
        let (map, id) = file("");
        let f = map.file(id);
        assert!(f.is_empty());
        assert_eq!(f.len(), 0);
        assert_eq!(f.line_count(), 1);
        assert_eq!(f.line_col(0), lc(1, 1));
        assert_eq!(f.line_text(1), Some(""));
        assert_eq!(f.end_span(), Span::empty(id, 0));
    }

    #[test]
    fn crlf_line_endings() {
        let (map, id) = file("ab\r\ncd\r\n");
        let f = map.file(id);
        assert_eq!(f.line_count(), 3);
        assert_eq!(f.line_text(1), Some("ab"));
        assert_eq!(f.line_text(2), Some("cd"));
        assert_eq!(f.line_text(3), Some(""));
        assert_eq!(f.line_range(1), Some(0..3)); // includes the '\r'
        assert_eq!(f.line_col(2), lc(1, 3)); // the '\r'
        assert_eq!(f.line_col(4), lc(2, 1));
    }

    #[test]
    fn lone_carriage_return_does_not_end_a_line() {
        let (map, id) = file("a\rb");
        let f = map.file(id);
        assert_eq!(f.line_count(), 1);
        assert_eq!(f.line_text(1), Some("a\rb"));
        assert_eq!(f.line_col(2), lc(1, 3));
    }

    #[test]
    fn columns_count_characters_not_bytes() {
        // 'é' is 2 bytes and '🦀' is 4 bytes.
        let (map, id) = file("é🦀x");
        let f = map.file(id);
        assert_eq!(f.line_col(0), lc(1, 1));
        assert_eq!(f.line_col(2), lc(1, 2));
        assert_eq!(f.line_col(6), lc(1, 3));
        assert_eq!(f.line_col(7), lc(1, 4));
    }

    #[test]
    fn offsets_inside_a_character_snap_to_its_start() {
        let (map, id) = file("aé");
        let f = map.file(id);
        assert_eq!(f.line_col(2), lc(1, 2)); // middle byte of 'é'
    }

    #[test]
    fn offsets_past_the_end_are_clamped() {
        let (map, id) = file("ab");
        assert_eq!(map.file(id).line_col(99), lc(1, 3));
    }

    #[test]
    fn ascii_fast_path_is_per_line() {
        let (map, id) = file("é\nab\n名c");
        let f = map.file(id);
        assert_eq!(f.line_col(4), lc(2, 2)); // 'b' on the ASCII line
        assert_eq!(f.line_col(9), lc(3, 2)); // 'c' after a 3-byte character
    }

    #[test]
    fn line_text_and_range_reject_out_of_range_lines() {
        let (map, id) = file("one\ntwo");
        let f = map.file(id);
        assert_eq!(f.line_text(0), None);
        assert_eq!(f.line_text(1), Some("one"));
        assert_eq!(f.line_text(2), Some("two"));
        assert_eq!(f.line_text(3), None);
        assert_eq!(f.line_range(2), Some(4..7));
    }

    #[test]
    fn slice_checks_file_bounds_and_boundaries() {
        let (map, id) = file("let é = 1;");
        let f = map.file(id);
        assert_eq!(f.slice(Span::new(id, 0, 3)), Some("let"));
        assert_eq!(f.slice(Span::new(id, 4, 6)), Some("é"));
        assert_eq!(f.slice(Span::new(id, 4, 5)), None); // inside 'é'
        assert_eq!(f.slice(Span::new(id, 0, 99)), None);
        assert_eq!(f.slice(Span::new(FileId::from_raw(3), 0, 3)), None);
    }

    #[test]
    fn span_constructor_clamps_to_the_file() {
        let (map, id) = file("abc");
        let f = map.file(id);
        assert_eq!(f.span(1..2), Span::new(id, 1, 2));
        assert_eq!(f.span(1..99), Span::new(id, 1, 3));
        assert_eq!(f.span(50..99), Span::empty(id, 3));
    }

    #[test]
    #[cfg(target_pointer_width = "64")]
    fn oversized_files_are_rejected() {
        assert_eq!(check_len("ok.forge", MAX_SOURCE_LEN), Ok(()));
        let err = check_len("big.forge", MAX_SOURCE_LEN + 1).unwrap_err();
        assert_eq!(
            err,
            SourceError::TooLarge {
                name: "big.forge".into(),
                len: MAX_SOURCE_LEN + 1
            }
        );
        assert!(err.to_string().contains("big.forge"));
    }

    #[test]
    fn line_col_displays_as_line_colon_col() {
        assert_eq!(lc(3, 14).to_string(), "3:14");
    }
}
