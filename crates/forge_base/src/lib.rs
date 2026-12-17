//! Foundational types shared by every ForgeCC compiler stage.
//!
//! This crate has no dependencies and knows nothing about tokens, syntax or
//! diagnostics. It provides:
//!
//! - [`SourceMap`] and [`SourceFile`]: the text of every loaded file, with
//!   line and column lookup.
//! - [`Span`] and [`FileId`]: byte ranges into a source file. Every token,
//!   syntax node and diagnostic carries a span.
//! - [`Interner`] and [`Symbol`]: deduplicated identifier strings.
//!
//! Every other ForgeCC crate depends on this one and it depends on nothing, so
//! it can never take part in a dependency cycle.

mod source;
mod span;
mod symbol;

pub use source::{LineCol, MAX_SOURCE_LEN, SourceError, SourceFile, SourceMap};
pub use span::{FileId, Span};
pub use symbol::{Interner, Symbol};
