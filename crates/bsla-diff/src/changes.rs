use crate::matching::{
    RevisionMatch, mapped, module_map, ordered_methods, receiver_matches, resolve_receiver,
};
use crate::sites::changed_sites;
use bsla_core::*;
use std::collections::{BTreeMap, BTreeSet};

#[allow(clippy::too_many_arguments)]
pub(crate) fn compare(
    matched: &RevisionMatch,
    base: &Snapshot,
    base_metrics: &GraphMetrics,
    head: &Snapshot,
    head_metrics: &GraphMetrics,
    head_unbound: &[UnboundCall],
    public_api: &[String],
) -> DiffResult {
    let mapping = matched.mapping();
    let old = module_map(base);
    let new = module_map(head);
    let changed: Vec<_> = matched
        .modules_matched
        .iter()
        .filter_map(|pair| {
            let (a, b) = (old.get(&pair.base)?, new.get(&pair.head)?);
            module_changed(a, b).then(|| pair.head.clone())
        })
        .collect();
    let base_edges = graph_edges(base);
    let head_edges = graph_edges(head);
    let canonical_base_edges: BTreeMap<_, _> = base_edges
        .iter()
        .map(|((a, b), sites)| ((mapped(a, &mapping), mapped(b, &mapping)), *sites))
        .collect();
    let edges_added = head_edges
        .iter()
        .filter(|(pair, _)| !canonical_base_edges.contains_key(*pair))
        .map(|((from, to), sites)| ModuleEdgeDelta {
            from: from.clone(),
            to: to.clone(),
            sites: *sites,
        })
        .collect();
    let edges_removed = base_edges
        .iter()
        .filter(|((a, b), _)| !head_edges.contains_key(&(mapped(a, &mapping), mapped(b, &mapping))))
        .map(|((from, to), sites)| ModuleEdgeDelta {
            from: from.clone(),
            to: to.clone(),
            sites: *sites,
        })
        .collect();
    let empty = BTreeMap::new();
    let (sites_added, sites_removed) = changed_sites(matched, base, head);
    let base_cycles: BTreeSet<_> = base_metrics
        .cycles
        .iter()
        .map(|c| cycle_key(c, &mapping))
        .collect();
    let head_cycles: BTreeSet<_> = head_metrics.cycles.iter().map(|c| cycle_key(c, &empty)).collect();
    let old_unresolved: Vec<_> = base
        .unresolved
        .iter()
        .map(|call| (unresolved_key(call, &mapping), call.clone()))
        .collect();
    let new_unresolved: Vec<_> = head
        .unresolved
        .iter()
        .map(|call| (unresolved_key(call, &empty), call.clone()))
        .collect();
    let old_methods: BTreeMap<_, _> = old
        .iter()
        .map(|(key, module)| (key, ordered_methods(module)))
        .collect();
    let new_methods: BTreeMap<_, _> = new
        .iter()
        .map(|(key, module)| (key, ordered_methods(module)))
        .collect();
    let paired_head: BTreeSet<_> = matched
        .methods_matched
        .iter()
        .map(|p| (&p.head_module, p.head_index))
        .collect();
    let mut removed = removed_calls(matched, base, head, head_unbound);
    removed.extend(crate::compat::export_removed_calls(
        matched,
        base,
        head,
        head_unbound,
    ));
    let mut result = DiffResult {
        subsystems_renamed: bsla_core::component_match::matching(base, head)
            .into_iter()
            .filter(|(from, to)| {
                from != to
                    && base.subsystems.iter().any(|s| {
                        ComponentKey::new(&s.project, &s.path) == *from
                            && !s.uuid.is_empty()
                            && head.subsystems.iter().any(|h| {
                                ComponentKey::new(&h.project, &h.path) == *to
                                    && h.uuid.eq_ignore_ascii_case(&s.uuid)
                                    && h.project == s.project
                            })
                    })
            })
            .map(|(from, to)| SubsystemRenamed { from, to })
            .collect(),
        modules_added: matched.modules_added.clone(),
        modules_removed: matched.modules_removed.clone(),
        modules_renamed: matched.modules_renamed.clone(),
        modules_split: matched.modules_split.clone(),
        modules_changed: changed.clone(),
        methods_moved: matched.methods_moved.clone(),
        methods_renamed: matched.methods_renamed.clone(),
        methods_added: head
            .modules
            .iter()
            .flat_map(|module| {
                ordered_methods(module)
                    .into_iter()
                    .enumerate()
                    .filter(|(index, _)| !paired_head.contains(&(&module.key, *index)))
                    .map(|(_, method)| MethodRef {
                        module: module.key.clone(),
                        method: method.name.clone(),
                        line: method.name_line,
                    })
            })
            .collect(),
        methods_changed: matched
            .methods_matched
            .iter()
            .filter_map(|pair| {
                let a = old_methods.get(&pair.base_module)?.get(pair.base_index)?;
                let b = new_methods.get(&pair.head_module)?.get(pair.head_index)?;
                (a.body_hash != b.body_hash
                    || (a.signature_hash != b.signature_hash
                        && (name::eq(&a.name, &b.name)
                            || a.kind != b.kind
                            || a.export != b.export
                            || a.is_async != b.is_async
                            || a.parameters.len() != b.parameters.len()
                            || a.parameters.iter().zip(&b.parameters).any(|(a, b)| {
                                !name::eq(&a.name, &b.name)
                                    || a.by_value != b.by_value
                                    || a.default != b.default
                            })
                            || a.params.iter().map(|p| name::fold(p)).collect::<Vec<_>>()
                                != b.params.iter().map(|p| name::fold(p)).collect::<Vec<_>>()))
                    || a.annotations != b.annotations
                    || a.calls_proceed != b.calls_proceed)
                    .then(|| MethodChange {
                        module: pair.head_module.clone(),
                        method: b.name.clone(),
                        base_module: pair.base_module.clone(),
                        base_method: a.name.clone(),
                        line: b.name_line,
                        base_line: a.name_line,
                    })
            })
            .collect(),
        edges_added,
        edges_removed,
        sites_added,
        sites_removed,
        cycles_added: head_metrics
            .cycles
            .iter()
            .filter(|c| bsla_core::component_match::is_new_cycle(&cycle_key(c, &empty), &base_cycles))
            .cloned()
            .collect(),
        cycles_removed: base_metrics
            .cycles
            .iter()
            .filter(|c| !head_cycles.contains(&cycle_key(c, &mapping)))
            .cloned()
            .collect(),
        metric_deltas: metric_deltas(
            matched,
            &changed,
            base_metrics,
            head_metrics,
            &base_edges,
            &head_edges,
        ),
        removed_calls: removed.clone(),
        exports_changed: exports_changed(matched, base, head, public_api, &removed),
        hooks_changed: crate::compat::hooks_changed(matched, base, head),
        unresolved_added: surplus(&old_unresolved, &new_unresolved),
    };
    result.normalize();
    result
}

fn module_changed(base: &Module, head: &Module) -> bool {
    let methods = |module: &Module| {
        let mut counts = BTreeMap::<_, Vec<_>>::new();
        for method in ordered_methods(module) {
            counts.entry(name::fold(&method.name)).or_default().push((
                method.body_hash.clone(),
                method.signature_hash.clone(),
                method.annotations.clone(),
                method.calls_proceed,
            ));
        }
        counts
    };
    base.lines != head.lines || base.common != head.common || methods(base) != methods(head)
}

type GraphEdges = BTreeMap<(ModuleKey, ModuleKey), u32>;
fn graph_edges(snapshot: &Snapshot) -> GraphEdges {
    let production: BTreeSet<_> = snapshot
        .modules
        .iter()
        .filter(|m| m.role == ProjectRole::Production)
        .map(|m| &m.key)
        .collect();
    let mut edges = BTreeMap::new();
    for edge in &snapshot.edges {
        if let (Some(from), Target::Internal { module: to, .. }, EdgeKind::Call) =
            (&edge.from_module, &edge.to, &edge.kind)
        {
            if from != to && production.contains(from) && production.contains(to) {
                *edges.entry((from.clone(), to.clone())).or_default() += 1;
            }
        }
    }
    edges
}

fn cycle_key(cycle: &Cycle, mapping: &BTreeMap<ModuleKey, ModuleKey>) -> BTreeSet<ModuleKey> {
    cycle.modules.iter().map(|key| mapped(key, mapping)).collect()
}

// Match exact call sites first, then match the rest by key without coordinates.
fn surplus<K: Ord + Clone, T: Ord + Clone>(base: &[(K, T)], head: &[(K, T)]) -> Vec<T> {
    let mut exact_counts = BTreeMap::<_, usize>::new();
    for pair in base {
        *exact_counts.entry(pair.clone()).or_default() += 1;
    }
    let mut head = head.to_vec();
    head.sort();
    let remaining: Vec<_> = head
        .into_iter()
        .filter(|pair| {
            let count = exact_counts.entry(pair.clone()).or_default();
            if *count == 0 {
                true
            } else {
                *count -= 1;
                false
            }
        })
        .collect();
    let mut counts = BTreeMap::<_, usize>::new();
    for ((key, _), count) in exact_counts {
        *counts.entry(key).or_default() += count;
    }
    remaining
        .into_iter()
        .filter_map(|(key, value)| {
            let count = counts.entry(key).or_default();
            if *count == 0 {
                Some(value)
            } else {
                *count -= 1;
                None
            }
        })
        .collect()
}

type UnresolvedKey = (
    ModuleKey,
    Option<String>,
    UnresolvedKind,
    Option<String>,
    Option<String>,
);
fn unresolved_key(call: &UnresolvedCall, mapping: &BTreeMap<ModuleKey, ModuleKey>) -> UnresolvedKey {
    (
        mapped(&call.module, mapping),
        call.method.as_deref().map(name::fold),
        call.kind.clone(),
        call.accessor.as_deref().map(name::fold),
        call.literal_module.as_deref().map(name::fold),
    )
}

fn metric_deltas(
    matched: &RevisionMatch,
    changed: &[ModuleKey],
    base_metrics: &GraphMetrics,
    head_metrics: &GraphMetrics,
    base_edges: &GraphEdges,
    head_edges: &GraphEdges,
) -> Vec<MetricDelta> {
    let mapping = matched.mapping();
    let inverse: BTreeMap<_, _> = mapping.iter().map(|(a, b)| (b.clone(), a.clone())).collect();
    let base: BTreeMap<_, _> = base_metrics
        .modules
        .iter()
        .map(|m| (m.module.clone(), m))
        .collect();
    let head: BTreeMap<_, _> = head_metrics
        .modules
        .iter()
        .map(|m| (m.module.clone(), m))
        .collect();
    let mut relations = BTreeMap::new();
    for key in &matched.modules_added {
        relations.insert(key.clone(), DeltaRelation::Added);
    }
    for key in &matched.modules_removed {
        relations.insert(key.clone(), DeltaRelation::Removed);
    }
    for key in changed {
        relations.insert(key.clone(), DeltaRelation::Changed);
    }
    for renamed in &matched.modules_renamed {
        relations.insert(renamed.to.clone(), DeltaRelation::Renamed);
    }
    let seeds: BTreeSet<_> = relations.keys().cloned().collect();
    let mut neighbors = BTreeSet::new();
    for (from, to) in base_edges
        .keys()
        .map(|(a, b)| (mapped(a, &mapping), mapped(b, &mapping)))
        .chain(head_edges.keys().cloned())
    {
        if seeds.contains(&from) {
            neighbors.insert(to.clone());
        }
        if seeds.contains(&to) {
            neighbors.insert(from);
        }
    }
    for key in neighbors {
        if relations.contains_key(&key) {
            continue;
        }
        let base_key = inverse.get(&key).unwrap_or(&key);
        if let (Some(a), Some(b)) = (base.get(base_key), head.get(&key)) {
            // Use only the five metrics that define a neighbor delta. Ignore changes in detail.
            if (a.ce, a.ca_files, a.ca_sites, a.topic_count, a.lines)
                != (b.ce, b.ca_files, b.ca_sites, b.topic_count, b.lines)
            {
                relations.insert(key, DeltaRelation::Neighbor);
            }
        }
    }
    relations
        .into_iter()
        .map(|(key, relation)| {
            let base_key = if relation == DeltaRelation::Added {
                None
            } else {
                Some(inverse.get(&key).unwrap_or(&key).clone())
            };
            let head_key = if relation == DeltaRelation::Removed {
                None
            } else {
                Some(key)
            };
            MetricDelta {
                relation,
                base: base_key
                    .as_ref()
                    .and_then(|key| base.get(key))
                    .map(|m| (*m).clone()),
                head: head_key
                    .as_ref()
                    .and_then(|key| head.get(key))
                    .map(|m| (*m).clone()),
                base_module: base_key,
                head_module: head_key,
            }
        })
        .collect()
}

fn eligible(module: &Module) -> bool {
    module.role == ProjectRole::Production
        && matches!(module.kind, ModuleKind::CommonModule | ModuleKind::ManagerModule)
}

pub(crate) fn callers(snapshot: &Snapshot, module: &ModuleKey, method: &str) -> Vec<SiteRef> {
    snapshot.edges.iter().filter(|edge| {
        matches!(edge.kind, EdgeKind::Call | EdgeKind::ByName)
            && edge.from_module.as_ref().is_some_and(|key| key != module)
            && matches!(&edge.to, Target::Internal { module: target, method: name } if target == module && name::eq(name, method))
    }).map(|edge| SiteRef { file: edge.file.clone(), line: edge.line }).collect()
}

fn exports_changed(
    matched: &RevisionMatch,
    base: &Snapshot,
    head: &Snapshot,
    public_api: &[String],
    removed: &[RemovedCall],
) -> Vec<ExportChange> {
    let mapping = matched.mapping();
    let head_modules: BTreeMap<_, _> = module_map(head)
        .into_iter()
        .map(|(key, module)| (key, ordered_methods(module)))
        .collect();
    let mut result = Vec::new();
    let paired_base: BTreeMap<_, _> = matched
        .methods_matched
        .iter()
        .map(|p| ((&p.base_module, p.base_index), p))
        .collect();
    for module in base.modules.iter().filter(|m| eligible(m)) {
        for (index, method) in ordered_methods(module)
            .into_iter()
            .enumerate()
            .filter(|(_, m)| m.export)
        {
            let pair = paired_base.get(&(&module.key, index)).copied();
            let public = crate::compat::is_public(module, method, public_api);
            let name_pair = pair
                .filter(|p| mapping.get(&module.key) == Some(&p.head_module))
                .filter(|p| {
                    head_modules
                        .get(&p.head_module)
                        .and_then(|m| m.get(p.head_index))
                        .is_some_and(|m| name::eq(&m.name, &method.name))
                });
            let retained_method = name_pair
                .and_then(|p| head_modules.get(&p.head_module)?.get(p.head_index).copied())
                .filter(|m| name::eq(&m.name, &method.name))
                .or_else(|| {
                    // Check name availability for an unpaired branch without rematching.
                    let methods = mapping.get(&module.key).and_then(|key| head_modules.get(key))?;
                    crate::compat::retained_export(method, methods)
                        .or_else(|| methods.iter().copied().find(|m| name::eq(&m.name, &method.name)))
                });
            let renamed = public && matched.modules_renamed.iter().any(|r| r.from == module.key);
            let moved = pair.filter(|p| {
                renamed
                    || (mapping.get(&module.key) != Some(&p.head_module)
                        && !retained_method.is_some_and(|m| m.export))
            });
            let destination = moved
                .and_then(|p| {
                    Some((
                        &p.head_module,
                        head_modules.get(&p.head_module)?.get(p.head_index)?.name.as_str(),
                    ))
                })
                .or_else(|| mapping.get(&module.key).map(|key| (key, method.name.as_str())));
            let new_method = retained_method;
            if name_pair.is_none()
                && new_method.is_some_and(|new| {
                    new.export
                        && !renamed
                        && crate::compat::classify(&ExportChangeKind::SignatureChanged, method, Some(new))
                            .1
                            .is_empty()
                })
            {
                continue;
            }
            let change = if moved.is_some() && !renamed {
                ExportChangeKind::Moved
            } else if new_method.is_none() {
                ExportChangeKind::Removed
            } else if new_method.is_some_and(|m| !m.export) {
                ExportChangeKind::ExportRemoved
            } else if renamed {
                ExportChangeKind::Moved
            } else if new_method.is_some_and(|m| m.signature_hash != method.signature_hash) {
                ExportChangeKind::SignatureChanged
            } else if new_method.is_some_and(|m| m.body_hash != method.body_hash) {
                ExportChangeKind::BodyChanged
            } else {
                continue;
            };
            // Removing the last Export affects the name regardless of how many branches disappeared.
            if (change == ExportChangeKind::ExportRemoved || (change == ExportChangeKind::Moved && !renamed))
                && result.iter().any(|c: &ExportChange| {
                    c.module == module.key && name::eq(&c.method, &method.name) && c.change == change
                })
            {
                continue;
            }
            let callers_base = callers(base, &module.key, &method.name);
            let mut callers_head = if change == ExportChangeKind::Moved
                && crate::compat::is_public(module, method, public_api)
            {
                // Retargeted references are fixed. The old name remains at risk.
                mapping
                    .get(&module.key)
                    .map_or_else(Vec::new, |key| callers(head, key, &method.name))
            } else {
                destination.map_or_else(Vec::new, |(key, name)| callers(head, key, name))
            };
            if matches!(
                change,
                ExportChangeKind::Removed | ExportChangeKind::ExportRemoved
            ) || (change == ExportChangeKind::Moved
                && crate::compat::is_public(module, method, public_api))
            {
                // Physical call sites already cover all cases where a name became unavailable.
                callers_head = removed
                    .iter()
                    .filter(|call| {
                        name::eq(&call.method, &method.name)
                            && bsla_core::label::removed_call_target(base, call).as_ref() == Some(&module.key)
                    })
                    .map(|call| SiteRef {
                        file: call.file.clone(),
                        line: call.line,
                    })
                    .collect();
                callers_head.sort();
            }
            let public = crate::compat::is_public(module, method, public_api);
            let (mut compatibility, mut details) = crate::compat::classify(&change, method, new_method);
            if change == ExportChangeKind::Moved && public {
                compatibility = Compatibility::Incompatible;
                if renamed {
                    details =
                        crate::compat::classify(&ExportChangeKind::SignatureChanged, method, new_method).1;
                }
            }
            if !callers_base.is_empty()
                || !callers_head.is_empty()
                || (public && compatibility == Compatibility::Incompatible)
            {
                result.push(ExportChange {
                    module: module.key.clone(),
                    method: method.name.clone(),
                    change: change.clone(),
                    callers_base,
                    callers_head,
                    compatibility,
                    public,
                    details,
                    base_line: Some(method.name_line),
                    head_line: pair
                        .filter(|_| change != ExportChangeKind::Removed)
                        .filter(|_| moved.is_some())
                        .and_then(|p| {
                            head_modules
                                .get(&p.head_module)?
                                .get(p.head_index)
                                .map(|m| m.name_line)
                        })
                        .or_else(|| new_method.map(|m| m.name_line)),
                });
            }
        }
    }
    result.extend(crate::compat::added_exports(matched, base, head, public_api));
    result
}

fn removed_calls(
    matched: &RevisionMatch,
    base: &Snapshot,
    head: &Snapshot,
    unbound: &[UnboundCall],
) -> Vec<RemovedCall> {
    let inverse: BTreeMap<_, _> = matched
        .modules_matched
        .iter()
        .map(|m| (&m.head, &m.base))
        .collect();
    let old = module_map(base);
    let mut result = Vec::new();
    for call in unbound.iter().filter(|call| !call.receiver.is_empty()) {
        let head_module = resolve_receiver(head, &call.from_module, &call.receiver);
        let base_caller = inverse
            .get(&call.from_module)
            .copied()
            .unwrap_or(&call.from_module);
        let base_module = resolve_receiver(base, base_caller, &call.receiver).or_else(|| {
            // For a new name, match by UUID to check the previous export.
            head_module.and_then(|module| inverse.get(&module.key).and_then(|key| old.get(*key).copied()))
        });
        let Some(base_module) = base_module else {
            continue;
        };
        let kind = if head_module.is_none() {
            RemovedKind::Module
        } else if call.missing_method
            && base_module
                .methods
                .iter()
                .any(|m| name::eq(&m.name, &call.method) && m.export)
            && head_module.is_some_and(|m| {
                !m.methods
                    .iter()
                    .any(|method| name::eq(&method.name, &call.method))
            })
        {
            RemovedKind::Method
        } else {
            continue;
        };
        result.push(RemovedCall {
            kind,
            module: call.receiver.clone(),
            target: (base
                .modules
                .iter()
                .filter(|candidate| {
                    receiver_matches(candidate, &call.receiver)
                        && (candidate.project == base_caller.project()
                            || candidate.role == ProjectRole::Production)
                        && (candidate.project == base_caller.project())
                            == (base_module.project == base_caller.project())
                })
                .take(2)
                .count()
                <= 1)
                .then(|| base_module.key.clone()),
            method: call.method.clone(),
            file: call.file.clone(),
            line: call.line,
            from_module: call.from_module.clone(),
            from_method: call.from_method.clone(),
        });
    }
    result
}
