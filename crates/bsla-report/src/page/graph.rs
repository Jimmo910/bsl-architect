//! Snapshot graph with module metrics, cycles and chains beyond the diff scope.
use super::context::Context;
use super::metrics;
use bsla_core::{GraphMetrics, ModuleKey, ModuleMetrics};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

type Index<'a> = BTreeMap<&'a ModuleKey, &'a ModuleMetrics>;

/// Query mode leaves this section empty and displays metrics separately.
pub(super) fn section(context: &Context, stats: &GraphMetrics, is_query: bool) -> Value {
    if is_query {
        return json!({"modules":[],"cycles":[],"sdp_violations":[]});
    }
    let index: Index = stats.modules.iter().map(|m| (&m.module, m)).collect();
    let chain_nodes = chain_nodes(context, stats, &index);
    let mut graph = json!({"modules":stats.modules.iter().filter(|m|context.selected(&m.module.0)).map(|m| metrics::module(context,m)).collect::<Vec<_>>(),
    "cycles":stats.cycles.iter().filter(|c|c.modules.iter().any(|m|chain_nodes.contains(m))).map(|c| {
        if context.scope.is_some() { json!({"modules":c.modules}) } else { json!(c) }
    }).collect::<Vec<_>>()});
    if context.scope.is_some() {
        graph["chain_next"] = json!(
            chain_nodes
                .iter()
                .filter(|k| !context.selected(&k.0))
                .filter_map(|k| index.get(k).map(|m| (*k, &m.depth_next)))
                .collect::<BTreeMap<_, _>>()
        );
    }
    graph
}

/// Chains for selected modules only need successor vertices outside the diff.
/// Skip other metrics and methods for those modules.
fn chain_nodes<'a>(context: &Context, stats: &'a GraphMetrics, index: &Index<'a>) -> BTreeSet<&'a ModuleKey> {
    let mut chain_nodes = BTreeSet::new();
    for root in stats.modules.iter().filter(|m| context.selected(&m.module.0)) {
        let mut key = Some(&root.module);
        while let Some(current) = key {
            if !chain_nodes.insert(current) {
                break;
            }
            key = index.get(current).and_then(|m| m.depth_next.as_ref());
        }
    }
    chain_nodes
}
