//! Count reference sites by declaration and measure depth on the condensed graph.
mod adjacency;

use adjacency::Adjacency;
use bsla_core::*;
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};

/// Populate reference metrics without changing edges or existing metrics.
pub fn enrich(snapshot: &Snapshot, metrics: &mut GraphMetrics) {
    let modules: BTreeMap<_, _> = snapshot.modules.iter().map(|m| (&m.key, m)).collect();
    let mut outgoing: BTreeMap<_, Vec<_>> = BTreeMap::new();
    for edge in snapshot.edges.iter().filter(|e| e.kind == EdgeKind::Call) {
        if let Some(key) = &edge.from_module {
            outgoing.entry(key).or_default().push(edge);
        }
    }
    let depths = depths(snapshot);
    for measured in &mut metrics.modules {
        let Some(module) = modules.get(&measured.module) else {
            continue;
        };
        (measured.depth, measured.depth_next) = depths.get(&module.key).cloned().unwrap_or_default();
        let mut methods: Vec<_> = module.methods.iter().collect();
        methods.sort_by_key(|m| (m.line_start, m.name_line, m.name_col));
        let mut sites = vec![vec![]; methods.len()];
        let callers = reference::CallerIndex::new(module);
        let method_indices: BTreeMap<_, _> = methods
            .iter()
            .enumerate()
            .map(|(index, method)| {
                (
                    (method.name_line, method.name_col, name::fold(&method.name)),
                    index,
                )
            })
            .collect();
        for edge in outgoing.get(&module.key).into_iter().flatten() {
            if let Some(method) = callers.method(edge) {
                if let Some(&index) =
                    method_indices.get(&(method.name_line, method.name_col, name::fold(&method.name)))
                {
                    sites[index].push(*edge);
                }
            }
        }
        measured.envy.clear();
        measured.server_calls.clear();
        measured.pass_through = 0;
        let mut entry_points = BTreeMap::new();
        for (method, sites) in methods.into_iter().zip(sites) {
            let internal = sites
                .iter()
                .filter(|e| matches!(&e.to, Target::Internal { module: key, .. } if key == &module.key))
                .count() as u32;
            let mut targets = BTreeMap::new();
            for edge in &sites {
                if let Target::Internal { module: key, .. } = &edge.to {
                    if key != &module.key {
                        *targets.entry(key).or_insert(0_u32) += 1;
                    }
                }
            }
            for (key, count) in targets {
                let Some(target) = modules.get(key) else { continue };
                if count >= 5
                    && u64::from(count) * 10 >= sites.len() as u64 * 7
                    && u64::from(count) > u64::from(internal) * 2
                    && !name::eq(family::of(module), family::of(target))
                    && !(module.project == target.project && name::eq(&module.owner, &target.owner))
                {
                    measured.envy.push(Envy {
                        method: method.name.clone(),
                        line: method.name_line,
                        target: key.clone(),
                        sites: count,
                        internal_sites: internal,
                    });
                }
            }
            if reference::effective_context(module, method) == MethodContext::Client {
                let server: Vec<_> = sites
                    .iter()
                    .filter(|edge| {
                        reference::is_server_call(
                            module,
                            method,
                            edge,
                            match &edge.to {
                                Target::Internal { module, .. } => modules.get(module).copied(),
                                Target::External { .. } => None,
                            },
                        )
                    })
                    .collect();
                measured.server_calls.push(ServerCalls {
                    method: method.name.clone(),
                    line: method.name_line,
                    sites: server.len() as u32,
                    in_loop: server
                        .iter()
                        .filter(|e| {
                            method.loops.iter().any(|span| {
                                (e.line, e.col) >= (span.start_line, span.start_col)
                                    && (e.line, e.col) < (span.end_line, span.end_col)
                            })
                        })
                        .count() as u32,
                });
            }
            if module.common.as_ref().is_some_and(|c| c.server_call) && method.export {
                let delegates = method.complexity == 1
                    && sites.len() == 1
                    && method
                        .line_end
                        .saturating_sub(method.header_end_line)
                        .saturating_sub(1)
                        <= 5;
                *entry_points.entry(name::fold(&method.name)).or_insert(true) &= delegates;
            }
        }
        measured.pass_through = entry_points.values().filter(|&&delegates| delegates).count() as u32;
    }
}

/// Collapse cycles iteratively. Dynamic programming on the DAG takes O(V + E) without storing chains.
pub fn depths(snapshot: &Snapshot) -> BTreeMap<ModuleKey, (u32, Option<ModuleKey>)> {
    let graph = working_graph(snapshot);
    depth_values(snapshot, &graph)
}

fn working_graph(snapshot: &Snapshot) -> Vec<Vec<usize>> {
    let modules = &snapshot.modules;
    // Use HashMap only for lookup so traversal order cannot affect results.
    let indices: HashMap<_, _> = modules
        .iter()
        .enumerate()
        .map(|(i, m)| (m.key.0.as_str(), i))
        .collect();
    let mut graph = vec![vec![]; modules.len()];
    for edge in &snapshot.edges {
        if edge.kind != EdgeKind::Call {
            continue;
        }
        if let (Some(from), Target::Internal { module: to, .. }) = (&edge.from_module, &edge.to) {
            if let (Some(&from), Some(&to)) = (indices.get(from.0.as_str()), indices.get(to.0.as_str())) {
                if modules[from].role == ProjectRole::Production
                    && modules[to].role == ProjectRole::Production
                {
                    graph[from].push(to);
                }
            }
        }
    }
    graph
}

fn depth_values(snapshot: &Snapshot, graph: &[Vec<usize>]) -> BTreeMap<ModuleKey, (u32, Option<ModuleKey>)> {
    let modules = &snapshot.modules;
    let groups = crate::metrics::components(graph);
    let mut membership = vec![0; modules.len()];
    let mut representatives = vec![];
    for (group, members) in groups.iter().enumerate() {
        let mut representative = &modules[members[0]].key;
        for &member in members {
            membership[member] = group;
            representative = representative.min(&modules[member].key);
        }
        representatives.push(representative);
    }
    let mut incoming = Adjacency::new(groups.len());
    let mut remaining = vec![0_usize; groups.len()];
    for (from, neighbors) in graph.iter().enumerate() {
        for &to in neighbors {
            let (from, to) = (membership[from], membership[to]);
            if from != to {
                incoming.add(to, from);
                remaining[from] += 1;
            }
        }
    }
    let mut queue: VecDeque<_> = (0..groups.len()).filter(|&g| remaining[g] == 0).collect();
    let mut depth = vec![0_u32; groups.len()];
    let mut next: Vec<Option<usize>> = vec![None; groups.len()];
    while let Some(to) = queue.pop_front() {
        for from in incoming.neighbors(to) {
            let candidate = depth[to] + 1;
            if candidate > depth[from]
                || (candidate == depth[from]
                    && next[from].is_none_or(|old| representatives[to] < representatives[old]))
            {
                depth[from] = candidate;
                next[from] = Some(to);
            }
            remaining[from] -= 1;
            if remaining[from] == 0 {
                #[cfg(test)]
                ops::record("depth-enqueue");
                queue.push_back(from);
            }
        }
    }
    modules
        .iter()
        .enumerate()
        .map(|(i, m)| {
            let group = membership[i];
            (
                m.key.clone(),
                (depth[group], next[group].map(|g| representatives[g].clone())),
            )
        })
        .collect()
}

pub(crate) fn query_metrics(snapshot: &Snapshot) -> GraphMetrics {
    let mut metrics = GraphMetrics {
        modules: snapshot
            .modules
            .iter()
            .map(|m| ModuleMetrics {
                module: m.key.clone(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    enrich(snapshot, &mut metrics);
    metrics.cycles = crate::metrics::components(&working_graph(snapshot))
        .into_iter()
        .filter(|g| g.len() > 1)
        .map(|group| {
            let mut modules: Vec<_> = group
                .into_iter()
                .map(|i| snapshot.modules[i].key.clone())
                .collect();
            modules.sort();
            Cycle {
                modules,
                edges: vec![],
            }
        })
        .collect();
    metrics.normalize();
    metrics
}

/// Reconstruct only the displayed chain using one pointer per module.
pub fn chain(metrics: &GraphMetrics, root: &ModuleKey) -> Vec<ModuleKey> {
    let index: BTreeMap<_, _> = metrics.modules.iter().map(|m| (&m.module, m)).collect();
    let root = metrics
        .cycles
        .iter()
        .find(|c| c.modules.contains(root))
        .and_then(|c| c.modules.iter().min())
        .unwrap_or(root);
    let mut result = vec![root.clone()];
    let mut current = root;
    let mut seen = BTreeSet::from([root]);
    while let Some(next) = index.get(current).and_then(|m| m.depth_next.as_ref()) {
        if !seen.insert(next) {
            break;
        }
        result.push(next.clone());
        current = next;
    }
    result
}

/// Add reference data for every root regardless of query direction and depth.
pub fn query_reference(
    snapshot: &Snapshot,
    metrics: &GraphMetrics,
    history: Option<&HistoryInfo>,
    query: &mut QueryResult,
) {
    let measured: BTreeMap<_, _> = metrics.modules.iter().map(|m| (&m.module, m)).collect();
    let mut callers: BTreeMap<(&ModuleKey, Option<String>), BTreeSet<&ModuleKey>> = BTreeMap::new();
    for edge in &snapshot.edges {
        if !matches!(edge.kind, EdgeKind::Call | EdgeKind::ByName) {
            continue;
        }
        if let (Some(from), Target::Internal { module, method }) = (&edge.from_module, &edge.to) {
            if from != module {
                callers.entry((module, None)).or_default().insert(from);
                callers
                    .entry((module, Some(name::fold(method))))
                    .or_default()
                    .insert(from);
            }
        }
    }
    let representatives: BTreeMap<_, _> = metrics
        .cycles
        .iter()
        .flat_map(|c| {
            c.modules
                .iter()
                .min()
                .into_iter()
                .flat_map(|representative| c.modules.iter().map(move |m| (m, representative)))
        })
        .collect();
    query.reference = query
        .roots
        .iter()
        .map(|root| {
            let metric = measured.get(&root.module);
            let caller_count = callers
                .get(&(&root.module, root.method.as_deref().map(name::fold)))
                .map_or(0, |v| v.len() as u32);
            let first = representatives.get(&root.module).copied().unwrap_or(&root.module);
            let mut chain = vec![first.clone()];
            let mut next = metric.and_then(|m| m.depth_next.as_ref());
            let mut seen = BTreeSet::from([first]);
            while let Some(key) = next {
                if !seen.insert(key) {
                    break;
                }
                chain.push(key.clone());
                next = measured.get(key).and_then(|m| m.depth_next.as_ref());
            }
            QueryReference {
                module: root.module.clone(),
                method: root.method.clone(),
                depth: metric.map_or(0, |m| m.depth),
                chain,
                callers: caller_count,
                wide_commit_share: history
                    .and_then(|h| h.modules.iter().find(|m| m.module == root.module))
                    .map(|m| m.wide_commit_share),
                envy: metric
                    .into_iter()
                    .flat_map(|m| &m.envy)
                    .filter(|e| root.method.as_ref().is_none_or(|m| name::eq(m, &e.method)))
                    .cloned()
                    .collect(),
            }
        })
        .collect();
}

#[cfg(test)]
mod ops;
#[cfg(test)]
mod tests;
