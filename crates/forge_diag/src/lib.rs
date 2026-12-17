//! Structured diagnostics for ForgeCC.
//!
//! Compiler stages never print and never panic on bad input. They return
//! [`Diagnostic`] values: plain data with a stable [`DiagnosticCode`], a
//! [`Severity`], a message and labelled source [`Span`](forge_base::Span)s.
//! The driver decides how to show them; [`render`] turns one into the
//! familiar terminal format:
//!
//! ```text
//! error[E0101]: unexpected character `@`
//!  --> example.forge:1:11
//!   |
//! 1 | let x = 5 @ 3;
//!   |           ^
//! ```
//!
//! Keeping rendering separate from the data means tests can assert on codes
//! and spans instead of wording, and a future JSON or editor output needs no
//! changes to the stages.

mod code;
mod diagnostic;
mod render;
mod text;

pub use code::{DiagnosticCode, Stage};
pub use diagnostic::{Diagnostic, Label, Severity, error_count};
pub use render::{RenderOptions, render, render_all, render_summary};
pub use text::{escape_for_display, is_invisible};
