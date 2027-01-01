//! Inputs and helpers shared by page sections.
use bsla_core::label::LabelContext;
use bsla_core::{Edge, Report, ReportMode, Target};
use serde_json::Value;
use std::collections::BTreeSet;

/// Page limit for partial lists of discrepancies and external calls.
pub(super) const LIMIT: usize = 300;

/// Inputs shared by all page sections.
pub(super) struct Context<'a> {
    pub(super) report: &'a Report,
    pub(super) labels: LabelContext,
    /// Modules in the diff or query. `None` includes every module.
    pub(super) scope: Option<BTreeSet<String>>,
    /// Selected query sites, `None` outside query mode.
    pub(super) query_sites: Option<&'a [Edge]>,
}

impl<'a> Context<'a> {
    pub(super) fn new(report: &'a Report) -> Self {
        Self {
            report,
            labels: LabelContext::new(&report.head, report.base.as_ref()),
            scope: scope(report),
            query_sites: (report.mode == ReportMode::Query)
                .then(|| report.query.as_ref().map_or(&[][..], |q| q.sites.as_slice())),
        }
    }

    /// Check module visibility. Only edge endpoints remain outside the scope.
    pub(super) fn selected(&self, key: &str) -> bool {
        self.scope.as_ref().is_none_or(|scope| scope.contains(key))
    }
}

/// Page scope includes modules with metric changes or selected query nodes.
fn scope(report: &Report) -> Option<BTreeSet<String>> {
    match report.mode {
        ReportMode::Diff => Some(
            report
                .diff
                .iter()
                .flat_map(|d| &d.metric_deltas)
                .flat_map(|d| [d.base_module.as_ref(), d.head_module.as_ref()])
                .flatten()
                .map(|k| k.0.clone())
                .collect(),
        ),
        ReportMode::Query => Some(
            report
                .query
                .iter()
                .flat_map(|q| q.nodes.iter().chain(&q.roots))
                .map(|n| n.module.0.clone())
                .collect(),
        ),
        ReportMode::Project => None,
    }
}

/// Keep only the specified fields.
pub(super) fn fields(mut value: Value, names: &[&str]) -> Value {
    if let Value::Object(map) = &mut value {
        map.retain(|key, _| names.contains(&key.as_str()));
    }
    value
}

/// An edge is in scope if its source or internal target is selected.
pub(super) fn touches_scope(context: &Context, edge: &Edge) -> bool {
    edge.from_module.as_ref().is_some_and(|m| context.selected(&m.0))
        || matches!(&edge.to, Target::Internal { module, .. } if context.selected(&module.0))
}
