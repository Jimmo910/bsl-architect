use crate::metrics::working_edges;
use bsla_core::{mask::Mask, name, *};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Scope {
    Module,
    Body,
    Method(String),
}

type Node = (ModuleKey, Scope);

/// Select roots by pattern and traverse calls and name references breadth-first from depth zero. Include external
/// targets as sites without adding snapshot nodes.
pub fn query(snapshot: &Snapshot, masks: &[String], direction: Direction, depth: u32) -> QueryResult {
    let metrics = crate::reference::query_metrics(snapshot);
    query_with_reference(snapshot, masks, direction, depth, &metrics, None)
}

/// Traverse using existing metrics and available history without recomputing metrics.
pub fn query_with_reference(
    snapshot: &Snapshot,
    masks: &[String],
    direction: Direction,
    depth: u32,
    metrics: &GraphMetrics,
    history: Option<&HistoryInfo>,
) -> QueryResult {
    let declarations: BTreeMap<_, BTreeMap<_, _>> = snapshot
        .modules
        .iter()
        .map(|module| {
            (
                &module.key,
                module.methods.iter().fold(BTreeMap::new(), |mut names, method| {
                    names.entry(name::fold(&method.name)).or_insert(&method.name);
                    names
                }),
            )
        })
        .collect();
    let canonical = |module: &ModuleKey, method: Option<&str>| -> Node {
        (
            module.clone(),
            method
                .map(|method| {
                    declarations
                        .get(module)
                        .and_then(|methods| methods.get(&name::fold(method)))
                        .map_or_else(|| method.to_owned(), |name| (*name).clone())
                })
                .map_or(Scope::Body, Scope::Method),
        )
    };
    let mut roots = BTreeSet::new();
    for mask in masks {
        for module in &snapshot.modules {
            if Mask::new(mask).matches(&module.name) {
                roots.insert((module.key.clone(), Scope::Module));
            }
            if let Some((module_mask, method_mask)) = mask.rsplit_once('.') {
                if Mask::new(module_mask).matches(&module.name) {
                    for method in &module.methods {
                        if Mask::new(method_mask).matches(&method.name) {
                            roots.insert(canonical(&module.key, Some(&method.name)));
                        }
                    }
                }
            }
        }
    }
    let mut outgoing: BTreeMap<Node, Vec<usize>> = BTreeMap::new();
    let mut incoming: BTreeMap<Node, Vec<usize>> = BTreeMap::new();
    // Index each edge for its method or body and for the whole module root. Expand each node at most once per
    // direction.
    let endpoints: Vec<_> = snapshot
        .edges
        .iter()
        .enumerate()
        .map(|(index, edge)| {
            if !matches!(edge.kind, EdgeKind::Call | EdgeKind::ByName) {
                return (None, None);
            }
            let from = edge.from_module.as_ref().map(|module| {
                let node = canonical(module, edge.from_method.as_deref());
                outgoing.entry(node.clone()).or_default().push(index);
                outgoing
                    .entry((module.clone(), Scope::Module))
                    .or_default()
                    .push(index);
                node
            });
            let to = if let Target::Internal { module, method } = &edge.to {
                let node = canonical(module, Some(method));
                incoming.entry(node.clone()).or_default().push(index);
                incoming
                    .entry((module.clone(), Scope::Module))
                    .or_default()
                    .push(index);
                Some(node)
            } else {
                None
            };
            (from, to)
        })
        .collect();
    let directions: &[Direction] = match direction {
        Direction::Both => &[Direction::Callers, Direction::Callees],
        Direction::Callers => &[Direction::Callers],
        Direction::Callees => &[Direction::Callees],
    };
    let mut distances: BTreeMap<Node, u32> = BTreeMap::new();
    let mut sites = BTreeSet::new();
    for direction in directions {
        let adjacency = if *direction == Direction::Callees {
            &outgoing
        } else {
            &incoming
        };
        let mut current: BTreeMap<Node, u32> = roots.iter().cloned().map(|node| (node, 0)).collect();
        let mut queue: VecDeque<_> = roots.iter().cloned().collect();
        while let Some(node) = queue.pop_front() {
            let distance = current[&node];
            if distance >= depth {
                continue;
            }
            for &index in adjacency.get(&node).into_iter().flatten() {
                sites.insert(index);
                let (from, to) = &endpoints[index];
                let next = if *direction == Direction::Callees {
                    to
                } else {
                    from
                };
                if let Some(next) = next {
                    if let std::collections::btree_map::Entry::Vacant(entry) = current.entry(next.clone()) {
                        entry.insert(distance + 1);
                        queue.push_back(next.clone());
                    }
                }
            }
        }
        for (node, distance) in current {
            distances
                .entry(node)
                .and_modify(|value| *value = (*value).min(distance))
                .or_insert(distance);
        }
    }
    let to_node = |((module, scope), depth)| QueryNode {
        module,
        method: match scope {
            Scope::Method(method) => Some(method),
            Scope::Module | Scope::Body => None,
        },
        depth,
    };
    // The output uses method=None for both the body and the module root. Merge them after traversal and keep the
    // minimum depth.
    let mut nodes: BTreeMap<_, u32> = BTreeMap::new();
    for (node, distance) in distances {
        let node = to_node((node, distance));
        nodes
            .entry((node.module, node.method))
            .and_modify(|value| *value = (*value).min(distance))
            .or_insert(distance);
    }
    let mut result = QueryResult {
        reference: vec![],
        masks: masks.to_vec(),
        direction,
        depth,
        roots: roots.into_iter().map(|node| to_node((node, 0))).collect(),
        nodes: nodes
            .into_iter()
            .map(|((module, method), depth)| QueryNode {
                module,
                method,
                depth,
            })
            .collect(),
        sites: sites
            .into_iter()
            .map(|index| snapshot.edges[index].clone())
            .collect(),
    };
    crate::reference::query_reference(snapshot, metrics, history, &mut result);
    result.normalize();
    result
}

/// Return direct neighbors in the production graph, including neighbors in the supplied module list.
pub fn neighbors(snapshot: &Snapshot, modules: &[ModuleKey]) -> Vec<ModuleKey> {
    let selected: BTreeSet<_> = modules.iter().collect();
    let mut result = BTreeSet::new();
    for (from, to) in working_edges(snapshot).into_keys() {
        if selected.contains(&from) {
            result.insert(to.clone());
        }
        if selected.contains(&to) {
            result.insert(from);
        }
    }
    result.into_iter().collect()
}
