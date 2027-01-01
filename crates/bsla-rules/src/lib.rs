#![forbid(unsafe_code)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! Settings, deviations from defaults, rules and exit codes.

mod base_architecture;
mod evaluate;
mod input;
mod load;
mod rules;
pub use evaluate::{Evaluation, ExitDecision, decide, evaluate};
pub use input::{HistoryModules, RuleInput};
pub use load::{LoadedSettings, SettingsError, load, load_base};

#[cfg(test)]
mod tests;
