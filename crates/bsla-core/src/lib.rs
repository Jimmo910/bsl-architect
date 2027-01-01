#![forbid(unsafe_code)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! Shared data types, keys, sorting and text handling.
pub mod boundaries;
pub mod compat;
pub mod component_match;
pub mod components;
pub use components::*;
pub mod diff;
pub mod export_text;
pub mod family;
pub mod finding;
pub mod fs;
pub mod hash;
pub mod history;
mod history_filter;
pub mod hooks;
pub mod label;
pub mod mask;
pub mod metrics;
pub mod model;
pub mod name;
pub mod pos;
pub mod reference;
pub use reference::*;
pub mod report;
pub mod settings;
pub mod sketch;
pub mod sources;
pub mod subsystems;
pub use boundaries::*;
pub use compat::*;
pub use diff::*;
pub use finding::*;
pub use history::*;
pub use hooks::*;
pub use metrics::*;
pub use model::*;
pub use report::*;
pub use settings::*;
pub use sources::*;
pub use subsystems::*;
mod normalize;
mod required;
#[cfg(test)]
mod tests;
