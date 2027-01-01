#![forbid(unsafe_code)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! Merge call sources, build the graph and calculate metrics.

pub mod boundaries;
pub mod components;
mod components_history;
pub mod components_quality;
pub mod history;
pub mod hooks;
mod merge;
mod metrics;
mod quality_graph;
mod query;
pub mod reference;
mod signals;
pub mod suggestions;

pub use merge::{KNOWN_DIFFERENCES, known_differences_markdown, merge};
pub use metrics::{TopicHints, metrics};
pub use query::{neighbors, query, query_with_reference};

#[cfg(test)]
mod tests;
