#![forbid(unsafe_code)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! Compare snapshots for renames, splits, method moves and deltas.

mod changes;
mod compat;
mod matching;
mod sites;

pub use matching::{
    MethodMatch, ModuleMatch, RevisionMatch, match_revisions, ordered_methods, split_topic_hints,
    split_topic_hints_head,
};

use bsla_core::*;

/// Compare snapshots using base metrics that account for split hints.
pub fn diff(
    base: &Snapshot,
    base_metrics: &GraphMetrics,
    head: &Snapshot,
    head_metrics: &GraphMetrics,
    head_unbound: &[UnboundCall],
) -> DiffResult {
    diff_with_match(
        &match_revisions(base, head, head_unbound),
        base,
        base_metrics,
        head,
        head_metrics,
        head_unbound,
    )
}

/// Reuse matching results even after computing base topics. Call `match_revisions` with the same snapshots and
/// `head_unbound` to obtain them.
pub fn diff_with_match(
    matched: &RevisionMatch,
    base: &Snapshot,
    base_metrics: &GraphMetrics,
    head: &Snapshot,
    head_metrics: &GraphMetrics,
    head_unbound: &[UnboundCall],
) -> DiffResult {
    diff_with_match_public_api(matched, base, base_metrics, head, head_metrics, head_unbound, &[])
}

/// Recover call site pairs from a completed `DiffResult`.
///
/// Map each head site index in `head.edges` to its index in `base.edges`, or `None` for new sites. The result has
/// length `head.edges.len()`. Rebuild the shared matches from `diff` and pair sites using the same function that
/// computes `sites_added` and `sites_removed`.
pub fn site_partners(base: &Snapshot, head: &Snapshot, diff: &DiffResult) -> Vec<Option<usize>> {
    sites::site_pairs(&RevisionMatch::from_diff(base, head, diff), base, head)
}

#[cfg(test)]
mod tests;

/// Compare snapshots using public interface patterns from the head settings.
pub fn diff_with_public_api(
    base: &Snapshot,
    base_metrics: &GraphMetrics,
    head: &Snapshot,
    head_metrics: &GraphMetrics,
    head_unbound: &[UnboundCall],
    public_api: &[String],
) -> DiffResult {
    diff_with_match_public_api(
        &match_revisions(base, head, head_unbound),
        base,
        base_metrics,
        head,
        head_metrics,
        head_unbound,
        public_api,
    )
}

/// Use shared matches and public interface patterns.
#[allow(clippy::too_many_arguments)]
pub fn diff_with_match_public_api(
    matched: &RevisionMatch,
    base: &Snapshot,
    base_metrics: &GraphMetrics,
    head: &Snapshot,
    head_metrics: &GraphMetrics,
    head_unbound: &[UnboundCall],
    public_api: &[String],
) -> DiffResult {
    changes::compare(
        matched,
        base,
        base_metrics,
        head,
        head_metrics,
        head_unbound,
        public_api,
    )
}
