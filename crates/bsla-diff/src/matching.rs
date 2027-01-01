use bsla_core::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

const SIMILARITY_THRESHOLD: f64 = 0.5;
const MIN_LOCAL_SIMILARITY_SKETCH_LEN: usize = 16;

/// Match modules by key or a unique combination of project, UUID and kind.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ModuleMatch {
    pub base: ModuleKey,
    pub head: ModuleKey,
}

/// Indices distinguish namesake declarations in preprocessor branches. They refer to ordered_methods, sorted by
/// name, declaration position and full description.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct MethodMatch {
    pub base_module: ModuleKey,
    pub base_index: usize,
    pub head_module: ModuleKey,
    pub head_index: usize,
}

/// First comparison step, independent of metrics. All collections are ordered.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RevisionMatch {
    pub modules_matched: Vec<ModuleMatch>,
    pub modules_added: Vec<ModuleKey>,
    pub modules_removed: Vec<ModuleKey>,
    pub modules_renamed: Vec<Renamed>,
    pub methods_moved: Vec<MovedMethod>,
    pub methods_matched: Vec<MethodMatch>,
    pub methods_renamed: Vec<MethodChange>,
    pub modules_split: Vec<Split>,
    topic_hints: BTreeMap<String, String>,
}

/// Order declarations by case-insensitive name, source position and full description. Namesakes follow source
/// order.
pub fn ordered_methods(module: &Module) -> Vec<&Method> {
    #[cfg(test)]
    sort_count::record();
    let mut methods: Vec<_> = module.methods.iter().collect();
    methods.sort_by_cached_key(|method| {
        (
            name::fold(&method.name),
            method.line_start,
            method.name_col,
            *method,
        )
    });
    methods
}

/// Count module method sorts in tests at the shared sorting point, regardless of the ordering strategy.
#[cfg(test)]
pub(crate) mod sort_count {
    use std::cell::Cell;

    thread_local! {
        static SORTS: Cell<usize> = const { Cell::new(0) };
    }

    pub(super) fn record() {
        SORTS.with(|sorts| sorts.set(sorts.get() + 1));
    }

    /// Return the sort count since the last call and reset it.
    pub(crate) fn take() -> usize {
        SORTS.with(Cell::take)
    }
}

/// Cache methods in `ordered_methods` order for one revision. Sort each module once on first access.
struct OrderedMethods<'a> {
    modules: &'a BTreeMap<ModuleKey, &'a Module>,
    sorted: BTreeMap<&'a ModuleKey, Vec<&'a Method>>,
}

impl<'a> OrderedMethods<'a> {
    fn new(modules: &'a BTreeMap<ModuleKey, &'a Module>) -> Self {
        Self {
            modules,
            sorted: BTreeMap::new(),
        }
    }

    /// Index of the declaration named `method` on name line `line` in module `key`, in `ordered_methods` order.
    fn index_of(&mut self, key: &ModuleKey, method: &str, line: u32) -> Option<usize> {
        let (key, module) = self.modules.get_key_value(key)?;
        self.sorted
            .entry(key)
            .or_insert_with(|| ordered_methods(module))
            .iter()
            .position(|candidate| name::eq(&candidate.name, method) && candidate.name_line == line)
    }
}

pub(crate) fn module_map(snapshot: &Snapshot) -> BTreeMap<ModuleKey, &Module> {
    snapshot.modules.iter().map(|m| (m.key.clone(), m)).collect()
}

impl RevisionMatch {
    pub(crate) fn mapping(&self) -> BTreeMap<ModuleKey, ModuleKey> {
        self.modules_matched
            .iter()
            .map(|m| (m.base.clone(), m.head.clone()))
            .collect()
    }

    /// Recover matches from `DiffResult`. Pair modules by shared keys and `modules_renamed`. Use `paired_methods`
    /// for positional pairs and declaration names and name lines from the diff for moves and local renames. Leave
    /// topic hints empty.
    pub fn from_diff(base: &Snapshot, head: &Snapshot, diff: &DiffResult) -> Self {
        let old = module_map(base);
        let new = module_map(head);
        let mut modules_matched: Vec<_> = old
            .keys()
            .filter(|key| new.contains_key(*key))
            .map(|key| ModuleMatch {
                base: key.clone(),
                head: key.clone(),
            })
            .collect();
        modules_matched.extend(diff.modules_renamed.iter().map(|renamed| ModuleMatch {
            base: renamed.from.clone(),
            head: renamed.to.clone(),
        }));
        modules_matched.sort();
        let mut result = Self {
            modules_matched,
            modules_added: diff.modules_added.clone(),
            modules_removed: diff.modules_removed.clone(),
            modules_renamed: diff.modules_renamed.clone(),
            methods_moved: diff.methods_moved.clone(),
            methods_matched: Vec::new(),
            methods_renamed: diff.methods_renamed.clone(),
            modules_split: diff.modules_split.clone(),
            topic_hints: BTreeMap::new(),
        };
        let mut pairs = paired_methods(&result, base, head);
        let mut old_order = OrderedMethods::new(&old);
        let mut new_order = OrderedMethods::new(&new);
        let moved = diff
            .methods_moved
            .iter()
            .map(|m| ((&m.from, &m.method, m.base_line), (&m.to, &m.to_method, m.line)));
        let renamed = diff.methods_renamed.iter().map(|m| {
            (
                (&m.base_module, &m.base_method, m.base_line),
                (&m.module, &m.method, m.line),
            )
        });
        for ((base_module, base_method, base_line), (head_module, head_method, head_line)) in
            moved.chain(renamed)
        {
            // Only hand-built unit test diffs can refer to declarations missing from the snapshot.
            let (Some(base_index), Some(head_index)) = (
                old_order.index_of(base_module, base_method, base_line),
                new_order.index_of(head_module, head_method, head_line),
            ) else {
                continue;
            };
            pairs.push(MethodMatch {
                base_module: base_module.clone(),
                base_index,
                head_module: head_module.clone(),
                head_index,
            });
        }
        pairs.sort();
        pairs.dedup();
        result.methods_matched = pairs;
        result
    }
}

/// Match modules and removed or added methods, then identify splits.
pub fn match_revisions(base: &Snapshot, head: &Snapshot, head_unbound: &[UnboundCall]) -> RevisionMatch {
    let base_snapshot = base;
    let head_snapshot = head;
    let base = module_map(base);
    let head = module_map(head);
    let mut result = RevisionMatch {
        modules_matched: Vec::new(),
        modules_added: Vec::new(),
        modules_removed: Vec::new(),
        modules_renamed: Vec::new(),
        methods_moved: Vec::new(),
        methods_matched: Vec::new(),
        methods_renamed: Vec::new(),
        modules_split: Vec::new(),
        topic_hints: BTreeMap::new(),
    };
    let mut unmatched_base: BTreeSet<_> = base.keys().cloned().collect();
    let mut unmatched_head: BTreeSet<_> = head.keys().cloned().collect();
    for key in base.keys().filter(|key| head.contains_key(*key)) {
        result.modules_matched.push(ModuleMatch {
            base: key.clone(),
            head: key.clone(),
        });
        unmatched_base.remove(key);
        unmatched_head.remove(key);
    }
    let base_ids = identities(&base, &unmatched_base);
    let head_ids = identities(&head, &unmatched_head);
    for (identity, old) in base_ids {
        if let ([old], Some(new)) = (old.as_slice(), head_ids.get(&identity)) {
            if let [new] = new.as_slice() {
                let Some(uuid) = base.get(old).and_then(|module| module.uuid.as_ref()) else {
                    continue;
                };
                result.modules_matched.push(ModuleMatch {
                    base: old.clone(),
                    head: new.clone(),
                });
                result.modules_renamed.push(Renamed {
                    from: old.clone(),
                    to: new.clone(),
                    uuid: uuid.clone(),
                });
                unmatched_base.remove(old);
                unmatched_head.remove(new);
            }
        }
    }
    result.modules_matched.sort();
    result.modules_renamed.sort();
    result.modules_added = unmatched_head.into_iter().collect();
    result.modules_removed = unmatched_base.into_iter().collect();
    let mapping = result.mapping();
    result.methods_matched = paired_methods(&result, base_snapshot, head_snapshot);
    let old = candidates(&base, &result.methods_matched, false);
    let new = candidates(&head, &result.methods_matched, true);
    let (moves, method_pairs, local_pairs, unmatched) =
        match_methods(&old, &new, &mapping, base_snapshot, head_snapshot, head_unbound);
    result.methods_moved = moves;
    result.methods_renamed = local_pairs;
    result.methods_matched.extend(method_pairs);
    result.methods_matched.sort();
    let mut destinations: BTreeMap<ModuleKey, (BTreeSet<ModuleKey>, u32)> = BTreeMap::new();
    for moved in &result.methods_moved {
        let entry = destinations.entry(moved.from.clone()).or_default();
        entry.0.insert(moved.to.clone());
        entry.1 += 1;
    }
    for (from, (into, methods)) in destinations {
        if into.len() >= 2 {
            result.modules_split.push(Split {
                from,
                into: into.into_iter().collect(),
                methods,
            });
        }
    }
    for moved in &result.methods_moved {
        if result.modules_split.iter().any(|split| split.from == moved.from) {
            if let Some(destination) = head.get(&moved.to) {
                result.topic_hints.insert(
                    format!("{}#{}", moved.from, moved.method),
                    destination.name.clone(),
                );
            }
        }
    }
    propagate_topics(base_snapshot, &mut result, &unmatched);
    result
}

type Identity = (String, String, ModuleKind);
fn identities(
    modules: &BTreeMap<ModuleKey, &Module>,
    keys: &BTreeSet<ModuleKey>,
) -> BTreeMap<Identity, Vec<ModuleKey>> {
    let mut result: BTreeMap<_, Vec<_>> = BTreeMap::new();
    for key in keys {
        if let Some(module) = modules.get(key) {
            if let Some(uuid) = module.uuid.as_ref().filter(|uuid| !uuid.is_empty()) {
                result
                    .entry((
                        module.project.clone(),
                        uuid.to_ascii_lowercase(),
                        module.kind.clone(),
                    ))
                    .or_default()
                    .push(key.clone());
            }
        }
    }
    result
}

struct Candidate<'a> {
    module: &'a Module,
    method: &'a Method,
    folded_name: String,
    index: usize,
}

fn candidates<'a>(
    modules: &BTreeMap<ModuleKey, &'a Module>,
    paired: &[MethodMatch],
    head: bool,
) -> Vec<Candidate<'a>> {
    let retained: BTreeSet<_> = paired
        .iter()
        .map(|p| {
            if head {
                (&p.head_module, p.head_index)
            } else {
                (&p.base_module, p.base_index)
            }
        })
        .collect();
    let mut result = Vec::new();
    for (key, module) in modules {
        for (index, method) in ordered_methods(module).into_iter().enumerate() {
            let folded_name = name::fold(&method.name);
            if !retained.contains(&(key, index)) {
                result.push(Candidate {
                    module,
                    method,
                    folded_name,
                    index,
                });
            }
        }
    }
    result.sort_by(|a, b| {
        (&a.folded_name, &a.module.key, a.method).cmp(&(&b.folded_name, &b.module.key, b.method))
    });
    result
}

type MethodMatching = (
    Vec<MovedMethod>,
    Vec<MethodMatch>,
    Vec<MethodChange>,
    BTreeSet<(ModuleKey, String)>,
);

fn match_methods(
    old: &[Candidate<'_>],
    new: &[Candidate<'_>],
    mapping: &BTreeMap<ModuleKey, ModuleKey>,
    base: &Snapshot,
    head: &Snapshot,
    head_unbound: &[UnboundCall],
) -> MethodMatching {
    let base_calls = CallIndex::new(base, &[]);
    let head_calls = CallIndex::new(head, head_unbound);
    let mut method_pairs = Vec::new();
    let mut local_pairs = Vec::new();
    let mut used_old = BTreeSet::new();
    let mut used_new = BTreeSet::new();
    let mut result = Vec::new();
    for basis in [
        MoveBasis::NameAndBody,
        MoveBasis::Name,
        MoveBasis::NearName,
        MoveBasis::Similarity,
        MoveBasis::Callers,
    ] {
        let old_names = name_counts(old, &used_old);
        let new_names = name_counts(new, &used_new);
        let mut pairs = Vec::new();
        for (i, a) in old.iter().enumerate().filter(|(i, _)| !used_old.contains(i)) {
            for (j, b) in new.iter().enumerate().filter(|(j, _)| !used_new.contains(j)) {
                if a.module.role != b.module.role {
                    continue;
                }
                let a_name = &a.folded_name;
                let b_name = &b.folded_name;
                let score = match basis {
                    MoveBasis::NameAndBody
                        if a_name == b_name && a.method.body_hash == b.method.body_hash =>
                    {
                        1.0
                    }
                    MoveBasis::Name
                        if a_name == b_name
                            && old_names.get(&(a.module.role.clone(), a_name.clone())) == Some(&1)
                            && new_names.get(&(b.module.role.clone(), b_name.clone())) == Some(&1) =>
                    {
                        1.0
                    }
                    MoveBasis::Similarity => sketch::similarity(&a.method.body_sketch, &b.method.body_sketch),
                    MoveBasis::NearName if near_name(a_name, b_name) => 1.0,
                    MoveBasis::Callers if callers_match(a, b, &base_calls, &head_calls, mapping, &result) => {
                        1.0
                    }
                    _ => 0.0,
                };
                if score >= SIMILARITY_THRESHOLD {
                    pairs.push((score, i, j));
                }
            }
        }
        if matches!(basis, MoveBasis::NearName | MoveBasis::Callers) {
            let mut old_counts = BTreeMap::<usize, usize>::new();
            let mut new_counts = BTreeMap::<usize, usize>::new();
            for &(_, i, j) in &pairs {
                *old_counts.entry(i).or_default() += 1;
                *new_counts.entry(j).or_default() += 1;
            }
            pairs.retain(|(_, i, j)| old_counts[i] == 1 && new_counts[j] == 1);
        }
        // Indices already follow name, module key and full method description order.
        pairs.sort_by(|a, b| b.0.total_cmp(&a.0).then((a.1, a.2).cmp(&(b.1, b.2))));
        for (_, i, j) in pairs {
            if used_old.contains(&i) || used_new.contains(&j) {
                continue;
            }
            used_old.insert(i);
            used_new.insert(j);
            // A short local pair consumes both candidates but cannot establish a rename or enter the shared
            // declaration table.
            if basis == MoveBasis::Similarity
                && mapping.get(&old[i].module.key) == Some(&new[j].module.key)
                && (old[i].method.body_sketch.len() < MIN_LOCAL_SIMILARITY_SKETCH_LEN
                    || new[j].method.body_sketch.len() < MIN_LOCAL_SIMILARITY_SKETCH_LEN)
            {
                continue;
            }
            method_pairs.push(MethodMatch {
                base_module: old[i].module.key.clone(),
                base_index: old[i].index,
                head_module: new[j].module.key.clone(),
                head_index: new[j].index,
            });
            if mapping.get(&old[i].module.key) == Some(&new[j].module.key) {
                local_pairs.push(MethodChange {
                    base_module: old[i].module.key.clone(),
                    base_method: old[i].method.name.clone(),
                    base_line: old[i].method.name_line,
                    module: new[j].module.key.clone(),
                    method: new[j].method.name.clone(),
                    line: new[j].method.name_line,
                });
                continue;
            }
            result.push(MovedMethod {
                method: old[i].method.name.clone(),
                from: old[i].module.key.clone(),
                to: new[j].module.key.clone(),
                to_method: new[j].method.name.clone(),
                basis: basis.clone(),
                base_line: old[i].method.name_line,
                line: new[j].method.name_line,
            });
        }
    }
    result.sort();
    let unmatched = old
        .iter()
        .enumerate()
        .filter(|(i, _)| !used_old.contains(i))
        .map(|(_, c)| (c.module.key.clone(), c.folded_name.clone()))
        .collect();
    local_pairs.sort();
    (result, method_pairs, local_pairs, unmatched)
}

fn near_name(a: &str, b: &str) -> bool {
    let a: Vec<_> = a.chars().collect();
    let b: Vec<_> = b.chars().collect();
    if a.len().min(b.len()) < 8 || a.len().abs_diff(b.len()) > 2 {
        return false;
    }
    let mut previous: Vec<_> = (0..=b.len()).collect();
    for (i, left) in a.iter().enumerate() {
        let mut row = vec![i + 1; b.len() + 1];
        for (j, right) in b.iter().enumerate() {
            row[j + 1] = (row[j] + 1)
                .min(previous[j + 1] + 1)
                .min(previous[j] + usize::from(left != right));
        }
        if row.iter().copied().min().unwrap_or(3) > 2 {
            return false;
        }
        previous = row;
    }
    previous[b.len()] <= 2
}

type Caller = (ModuleKey, String);

#[derive(Default)]
struct CallIndex {
    internal: BTreeMap<(ModuleKey, String), BTreeSet<Caller>>,
    external: BTreeMap<(String, String), BTreeSet<Caller>>,
    unbound: BTreeMap<(ModuleKey, String), BTreeSet<Caller>>,
}

impl CallIndex {
    fn new(snapshot: &Snapshot, unbound: &[UnboundCall]) -> Self {
        let production: BTreeSet<_> = snapshot
            .modules
            .iter()
            .filter(|m| m.role == ProjectRole::Production)
            .map(|m| &m.key)
            .collect();
        let mut result = Self::default();
        for edge in snapshot.edges.iter().filter(|e| e.kind == EdgeKind::Call) {
            let (Some(from), Some(method)) = (&edge.from_module, &edge.from_method) else {
                continue;
            };
            if !production.contains(from) {
                continue;
            }
            let caller = (from.clone(), name::fold(method));
            match &edge.to {
                Target::Internal { module, method } => {
                    result
                        .internal
                        .entry((module.clone(), name::fold(method)))
                        .or_default()
                        .insert(caller);
                }
                Target::External { module, method } => {
                    result
                        .external
                        .entry((name::fold(module), name::fold(method)))
                        .or_default()
                        .insert(caller);
                }
            }
        }
        for call in unbound {
            let Some(method) = &call.from_method else {
                continue;
            };
            if !production.contains(&call.from_module) {
                continue;
            }
            let caller = (call.from_module.clone(), name::fold(method));
            result
                .external
                .entry((name::fold(&call.receiver), name::fold(&call.method)))
                .or_default()
                .insert(caller.clone());
            // Match a renamed receiver to the original module by UUID.
            if let Some(module) = resolve_receiver(snapshot, &call.from_module, &call.receiver) {
                result
                    .unbound
                    .entry((module.key.clone(), name::fold(&call.method)))
                    .or_default()
                    .insert(caller);
            }
        }
        result
    }
}

fn callers_match(
    old: &Candidate<'_>,
    new: &Candidate<'_>,
    base: &CallIndex,
    head: &CallIndex,
    mapping: &BTreeMap<ModuleKey, ModuleKey>,
    moved: &[MovedMethod],
) -> bool {
    if !old.method.export || old.module.role != ProjectRole::Production {
        return false;
    }
    let old_target = (old.module.key.clone(), old.folded_name.clone());
    let new_target = (new.module.key.clone(), new.folded_name.clone());
    let Some(old_callers) = base.internal.get(&old_target).filter(|c| !c.is_empty()) else {
        return false;
    };
    let Some(new_callers) = head.internal.get(&new_target) else {
        return false;
    };
    let retained_target = (
        mapping.get(&old.module.key).unwrap_or(&old.module.key).clone(),
        old.folded_name.clone(),
    );
    old_callers.iter().all(|(module, method)| {
        let destination = moved
            .iter()
            .find(|m| &m.from == module && name::eq(&m.method, method))
            .map(|m| (m.to.clone(), name::fold(&m.to_method)))
            .or_else(|| mapping.get(module).map(|key| (key.clone(), method.clone())));
        let Some(destination) = destination else {
            return false;
        };
        new_callers.contains(&destination)
            && !base
                .internal
                .get(&new_target)
                .is_some_and(|c| c.contains(&(module.clone(), method.clone())))
            && !head
                .internal
                .get(&old_target)
                .is_some_and(|c| c.contains(&destination))
            && !head
                .internal
                .get(&retained_target)
                .is_some_and(|c| c.contains(&destination))
            && !head
                .unbound
                .get(&retained_target)
                .is_some_and(|c| c.contains(&destination))
            && !head.external.iter().any(|((receiver, method), callers)| {
                name::eq(method, &old.folded_name)
                    && receiver_matches(old.module, receiver)
                    && callers.contains(&destination)
            })
    })
}

fn propagate_topics(base: &Snapshot, matched: &mut RevisionMatch, unmatched: &BTreeSet<(ModuleKey, String)>) {
    let split: BTreeSet<_> = matched.modules_split.iter().map(|s| &s.from).collect();
    loop {
        let mut additions = BTreeMap::new();
        for module in base.modules.iter().filter(|m| split.contains(&m.key)) {
            for method in module
                .methods
                .iter()
                .filter(|m| !m.export && unmatched.contains(&(module.key.clone(), name::fold(&m.name))))
            {
                let key = format!("{}#{}", module.key, method.name);
                if matched.topic_hints.contains_key(&key) {
                    continue;
                }
                let callers: BTreeSet<_> = base
                    .edges
                    .iter()
                    .filter_map(|edge| {
                        if edge.kind != EdgeKind::Call || edge.from_module.as_ref() != Some(&module.key) {
                            return None;
                        }
                        match &edge.to {
                            Target::Internal {
                                module: target,
                                method: name,
                            } if target == &module.key && name::eq(name, &method.name) => module
                                .methods
                                .iter()
                                .find(|m| {
                                    edge.from_method
                                        .as_ref()
                                        .is_some_and(|from| name::eq(from, &m.name))
                                })
                                .map(|m| &m.name),
                            _ => None,
                        }
                    })
                    .collect();
                if callers.is_empty() {
                    continue;
                }
                let topics: Option<BTreeSet<_>> = callers
                    .iter()
                    .map(|caller| matched.topic_hints.get(&format!("{}#{caller}", module.key)))
                    .collect();
                if let Some(topics) = topics {
                    if let [topic] = topics.into_iter().collect::<Vec<_>>().as_slice() {
                        additions.insert(key, (*topic).clone());
                    }
                }
            }
        }
        if additions.is_empty() {
            break;
        }
        matched.topic_hints.extend(additions);
    }
}

fn name_counts(
    candidates: &[Candidate<'_>],
    used: &BTreeSet<usize>,
) -> BTreeMap<(ProjectRole, String), usize> {
    let mut result = BTreeMap::new();
    for (i, candidate) in candidates.iter().enumerate() {
        if !used.contains(&i) {
            *result
                .entry((candidate.module.role.clone(), candidate.folded_name.clone()))
                .or_default() += 1;
        }
    }
    result
}

/// Base method topics for `bsla_graph::metrics`. Each topic takes the destination module name.
pub fn split_topic_hints(matched: &RevisionMatch) -> BTreeMap<String, String> {
    matched.topic_hints.clone()
}

/// Assign all head methods in each split part to a topic of their own.
pub fn split_topic_hints_head(matched: &RevisionMatch, head: &Snapshot) -> BTreeMap<String, String> {
    let parts: BTreeSet<_> = matched.modules_split.iter().flat_map(|s| &s.into).collect();
    head.modules
        .iter()
        .filter(|m| parts.contains(&m.key))
        .flat_map(|m| {
            m.methods
                .iter()
                .map(|method| (format!("{}#{}", m.key, method.name), m.name.clone()))
        })
        .collect()
}

/// Match base and head declarations, including moves. Pair namesakes by position regardless of hash. Sort by all
/// MethodMatch fields.
fn paired_methods(matched: &RevisionMatch, base: &Snapshot, head: &Snapshot) -> Vec<MethodMatch> {
    let old = module_map(base);
    let new = module_map(head);
    let mut pairs = Vec::new();
    for pair in &matched.modules_matched {
        let (Some(a), Some(b)) = (old.get(&pair.base), new.get(&pair.head)) else {
            continue;
        };
        let a_methods = ordered_methods(a);
        let b_methods = ordered_methods(b);
        let mut old_indices: Vec<_> = (0..a_methods.len()).collect();
        let mut new_indices: Vec<_> = (0..b_methods.len()).collect();
        old_indices.sort_by_key(|&i| (a_methods[i].line_start, i));
        new_indices.sort_by_key(|&i| (b_methods[i].line_start, i));
        for &i in &old_indices {
            if let Some(at) = new_indices
                .iter()
                .position(|&j| name::eq(&a_methods[i].name, &b_methods[j].name))
            {
                let j = new_indices.remove(at);
                pairs.push(MethodMatch {
                    base_module: pair.base.clone(),
                    base_index: i,
                    head_module: pair.head.clone(),
                    head_index: j,
                });
            }
        }
    }
    pairs.sort();
    pairs
}

pub(crate) fn mapped(key: &ModuleKey, mapping: &BTreeMap<ModuleKey, ModuleKey>) -> ModuleKey {
    mapping.get(key).unwrap_or(key).clone()
}

pub(crate) fn resolve_receiver<'a>(
    snapshot: &'a Snapshot,
    caller: &ModuleKey,
    receiver: &str,
) -> Option<&'a Module> {
    // An empty receiver denotes an unqualified call.
    if receiver.is_empty() {
        return None;
    }
    let mut candidates: Vec<_> = snapshot
        .modules
        .iter()
        .filter(|module| {
            (module.project == caller.project() || module.role == ProjectRole::Production)
                && receiver_matches(module, receiver)
        })
        .collect();
    candidates.sort_by(|a, b| {
        (a.project != caller.project(), &a.key).cmp(&(b.project != caller.project(), &b.key))
    });
    candidates.first().copied()
}

/// Object manager collections by object kind, Russian name and English name.
const COLLECTIONS: &[(&str, &str, &str)] = &[
    ("Catalog", "Справочники", "Catalogs"),
    ("Document", "Документы", "Documents"),
    ("DataProcessor", "Обработки", "DataProcessors"),
    ("Report", "Отчеты", "Reports"),
    ("InformationRegister", "РегистрыСведений", "InformationRegisters"),
    (
        "AccumulationRegister",
        "РегистрыНакопления",
        "AccumulationRegisters",
    ),
    ("AccountingRegister", "РегистрыБухгалтерии", "AccountingRegisters"),
    ("CalculationRegister", "РегистрыРасчета", "CalculationRegisters"),
    (
        "ChartOfCharacteristicTypes",
        "ПланыВидовХарактеристик",
        "ChartsOfCharacteristicTypes",
    ),
    ("ChartOfAccounts", "ПланыСчетов", "ChartsOfAccounts"),
    (
        "ChartOfCalculationTypes",
        "ПланыВидовРасчета",
        "ChartsOfCalculationTypes",
    ),
    ("ExchangePlan", "ПланыОбмена", "ExchangePlans"),
    ("BusinessProcess", "БизнесПроцессы", "BusinessProcesses"),
    ("Task", "Задачи", "Tasks"),
    ("Enum", "Перечисления", "Enums"),
    ("DocumentJournal", "ЖурналыДокументов", "DocumentJournals"),
    ("Constant", "Константы", "Constants"),
    ("Sequence", "Последовательности", "Sequences"),
    ("SettingsStorage", "ХранилищаНастроек", "SettingsStorages"),
];

pub(crate) fn receiver_matches(module: &Module, receiver: &str) -> bool {
    if module.kind == ModuleKind::CommonModule {
        return name::eq(&module.name, receiver);
    }
    if module.kind != ModuleKind::ManagerModule {
        return false;
    }
    let (Some((collection, object)), Some((kind, module_object))) =
        (receiver.split_once('.'), module.owner.split_once('.'))
    else {
        return false;
    };
    if !name::eq(object, module_object) {
        return false;
    }
    COLLECTIONS.iter().any(|(owner, ru, en)| {
        name::eq(kind, owner) && (name::eq(collection, ru) || name::eq(collection, en))
    })
}
