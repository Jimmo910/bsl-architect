//! Shared input for the evaluator and rule families.
use bsla_core::*;
use std::collections::BTreeSet;

/// Snapshot, metrics and optional base for rule evaluation.
pub struct RuleInput<'a> {
    pub head: &'a Snapshot,
    pub head_metrics: &'a GraphMetrics,
    pub base: Option<(&'a Snapshot, &'a GraphMetrics)>,
    pub diff: Option<&'a DiffResult>,
    pub settings: &'a Settings,
    pub history: Option<&'a HistoryInfo>,
    /// Changed BSL files or None for isolated calls without file comparison.
    pub history_changed_modules: Option<&'a HistoryModules>,
}

/// Two sets of modules changed in the MR for history rules.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HistoryModules {
    /// Substantive changes go beyond rewriting call targets.
    /// Only these receive hotspot, pain-zone and change-coupling hints.
    pub substantive: BTreeSet<ModuleKey>,
    /// All text changes including rewritten call targets and `substantive` changes.
    /// Use this set to identify co-changed modules missing from the MR.
    pub touched: BTreeSet<ModuleKey>,
}

impl From<BTreeSet<ModuleKey>> for HistoryModules {
    /// Both sets coincide when no call targets were rewritten.
    fn from(changed: BTreeSet<ModuleKey>) -> Self {
        Self {
            touched: changed.clone(),
            substantive: changed,
        }
    }
}
