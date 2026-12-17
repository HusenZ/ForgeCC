//! Byte-based source locations.

use std::fmt;
use std::ops::Range;

/// Identifies one file in a [`SourceMap`](crate::SourceMap).
///
/// IDs are handed out by [`SourceMap::add`](crate::SourceMap::add) in
/// insertion order, starting at zero. Using an ID with a map that did not
/// create it is a logic error, but never undefined behaviour: lookups return
/// `None` or an unrelated file.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FileId(u32);

impl FileId {
    /// Creates a file ID from its raw index.
    ///
    /// Normally IDs come from [`SourceMap::add`](crate::SourceMap::add). This
    /// constructor exists for tests and tools that build spans by hand.
    pub const fn from_raw(raw: u32) -> FileId {
        FileId(raw)
    }

    /// Returns the raw index of this file.
    pub const fn raw(self) -> u32 {
        self.0
    }

    /// Returns the index of this file as a `usize`.
    pub const fn index(self) -> usize {
        self.0 as usize
    }
}

impl fmt::Debug for FileId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "FileId({})", self.0)
    }
}

/// A half-open byte range `lo..hi` in one source file.
///
/// Offsets count bytes of the file's UTF-8 text. Spans produced by the
/// compiler always start and end on character boundaries. Line and column
/// numbers are not stored; they are computed on demand with
/// [`SourceFile::line_col`](crate::SourceFile::line_col), which keeps spans
/// small (12 bytes) and cheap to copy.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Span {
    file: FileId,
    lo: u32,
    hi: u32,
}

impl Span {
    /// Creates a span covering bytes `lo..hi` of `file`.
    ///
    /// `lo` must not be greater than `hi`. Debug builds assert this; release
    /// builds raise `hi` to `lo`, producing an empty span.
    pub fn new(file: FileId, lo: u32, hi: u32) -> Span {
        debug_assert!(lo <= hi, "span start {lo} is after its end {hi}");
        Span {
            file,
            lo,
            hi: hi.max(lo),
        }
    }

    /// Creates an empty span at byte offset `at`.
    pub fn empty(file: FileId, at: u32) -> Span {
        Span::new(file, at, at)
    }

    /// The file this span points into.
    pub const fn file(self) -> FileId {
        self.file
    }

    /// The offset of the first byte in the span.
    pub const fn lo(self) -> u32 {
        self.lo
    }

    /// The offset one past the last byte in the span.
    pub const fn hi(self) -> u32 {
        self.hi
    }

    /// The number of bytes covered.
    pub const fn len(self) -> u32 {
        self.hi - self.lo
    }

    /// Whether the span covers no bytes.
    pub const fn is_empty(self) -> bool {
        self.lo == self.hi
    }

    /// The span as a `usize` range, for slicing source text.
    pub const fn range(self) -> Range<usize> {
        self.lo as usize..self.hi as usize
    }

    /// The smallest span covering both `self` and `other`.
    ///
    /// Both spans must be in the same file (asserted in debug builds).
    pub fn to(self, other: Span) -> Span {
        debug_assert_eq!(
            self.file, other.file,
            "cannot join spans from different files"
        );
        Span::new(self.file, self.lo.min(other.lo), self.hi.max(other.hi))
    }

    /// An empty span at the start of `self`.
    pub fn shrink_to_lo(self) -> Span {
        Span::empty(self.file, self.lo)
    }

    /// An empty span at the end of `self`.
    pub fn shrink_to_hi(self) -> Span {
        Span::empty(self.file, self.hi)
    }

    /// Whether `other` lies entirely within `self` (in the same file).
    pub const fn contains(self, other: Span) -> bool {
        self.file.0 == other.file.0 && self.lo <= other.lo && other.hi <= self.hi
    }
}

impl fmt::Debug for Span {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Span({}, {}..{})", self.file.0, self.lo, self.hi)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const F: FileId = FileId::from_raw(0);

    #[test]
    fn accessors_report_the_range() {
        let span = Span::new(F, 3, 7);
        assert_eq!(span.file(), F);
        assert_eq!((span.lo(), span.hi(), span.len()), (3, 7, 4));
        assert!(!span.is_empty());
        assert_eq!(span.range(), 3..7);
    }

    #[test]
    fn empty_spans() {
        let span = Span::empty(F, 5);
        assert!(span.is_empty());
        assert_eq!(span.len(), 0);
        assert_eq!(span.range(), 5..5);
    }

    #[test]
    fn to_covers_both_spans_in_either_order() {
        let a = Span::new(F, 2, 4);
        let b = Span::new(F, 10, 12);
        assert_eq!(a.to(b), Span::new(F, 2, 12));
        assert_eq!(b.to(a), Span::new(F, 2, 12));
        assert_eq!(a.to(a), a);
    }

    #[test]
    fn shrinking_keeps_one_end() {
        let span = Span::new(F, 2, 9);
        assert_eq!(span.shrink_to_lo(), Span::empty(F, 2));
        assert_eq!(span.shrink_to_hi(), Span::empty(F, 9));
    }

    #[test]
    fn contains_checks_bounds_and_file() {
        let outer = Span::new(F, 2, 10);
        assert!(outer.contains(Span::new(F, 2, 10)));
        assert!(outer.contains(Span::new(F, 4, 6)));
        assert!(outer.contains(Span::empty(F, 10)));
        assert!(!outer.contains(Span::new(F, 1, 3)));
        assert!(!outer.contains(Span::new(F, 9, 11)));
        assert!(!outer.contains(Span::new(FileId::from_raw(1), 4, 6)));
    }

    #[test]
    fn debug_format_is_compact() {
        assert_eq!(format!("{:?}", Span::new(F, 3, 7)), "Span(0, 3..7)");
        assert_eq!(format!("{:?}", FileId::from_raw(4)), "FileId(4)");
    }

    #[test]
    fn file_id_round_trips() {
        let id = FileId::from_raw(42);
        assert_eq!(id.raw(), 42);
        assert_eq!(id.index(), 42);
    }
}
