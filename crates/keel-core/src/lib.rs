//! keel-core: pure, I/O-free parsing, editing and analysis of a Narai vault.
//!
//! This crate never touches a filesystem. It takes file text in and returns file text out, which
//! is what lets the format layer be tested exhaustively without a disk, and lets the desktop shell
//! be replaced without rewriting the product.
//!
//! The normative description of everything here is spec/FORMAT.md. If the two disagree, the spec
//! is correct and this is a bug.

pub mod buckets;
pub mod checkbox;
pub mod conflicts;
pub mod counters;
pub mod daily;
pub mod dates;
pub mod edits;
pub mod frontmatter;
pub mod goals;
pub mod habit;
pub mod ical;
pub mod matching;
pub mod resolve;
pub mod schedule;
pub mod tasks;
pub mod text;
pub mod vault;
