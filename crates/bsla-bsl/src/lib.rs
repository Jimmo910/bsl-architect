#![forbid(unsafe_code)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! BSL lexer, module structure and local call extraction.
mod branches;
mod extract;
mod lexer;
mod structure;
mod tables;

pub use extract::extract;
pub use lexer::*;
pub use structure::*;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod method_facts_tests;
