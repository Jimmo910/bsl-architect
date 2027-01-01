//! Pair call sites that survive module renames and splits. Leave added and removed sites unmatched.
use crate::matching::{RevisionMatch, mapped, module_map, ordered_methods};
use bsla_core::*;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
enum SiteCaller {
    Method {
        head_only: bool,
        module: ModuleKey,
        index: usize,
    },
    Other(Option<ModuleKey>, Option<String>),
}

/// Canonical site key comprising caller, target and reference kind.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct SiteKey {
    caller: SiteCaller,
    target: Target,
    kind: EdgeKind,
    #[cfg(test)]
    live: live_keys::Token,
}

impl SiteKey {
    fn new(caller: SiteCaller, target: Target, kind: EdgeKind) -> Self {
        Self {
            caller,
            target,
            kind,
            #[cfg(test)]
            live: live_keys::Token::new(),
        }
    }
}

/// Module declarations in `ordered_methods` order.
type ModuleMethods<'a> = BTreeMap<ModuleKey, Vec<&'a Method>>;
/// Eligible base classes for a head site, with a flag for direct first-pass matches.
type Adjacency = Vec<Vec<(usize, bool)>>;

/// Canonical base target. Compare method and external module names case-insensitively.
fn base_target(target: &Target) -> Target {
    match target {
        Target::Internal { module, method } => Target::Internal {
            module: module.clone(),
            method: name::fold(method),
        },
        Target::External { module, method } => Target::External {
            module: name::fold(module),
            method: name::fold(method),
        },
    }
}

/// Matches used to express head sites in base terms.
struct Identities<'a> {
    old_methods: ModuleMethods<'a>,
    new_methods: ModuleMethods<'a>,
    head_pairs: BTreeMap<(ModuleKey, usize), (ModuleKey, usize)>,
    inverse: BTreeMap<ModuleKey, ModuleKey>,
    donors: BTreeMap<ModuleKey, BTreeSet<ModuleKey>>,
    targets: BTreeMap<(ModuleKey, String), BTreeSet<Target>>,
}

impl<'a> Identities<'a> {
    fn new(matched: &RevisionMatch, base: &'a Snapshot, head: &'a Snapshot) -> Self {
        let old = module_map(base);
        let new = module_map(head);
        let old_methods: ModuleMethods<'_> = old
            .iter()
            .map(|(k, &m)| (k.clone(), ordered_methods(m)))
            .collect();
        let new_methods: ModuleMethods<'_> = new
            .iter()
            .map(|(k, &m)| (k.clone(), ordered_methods(m)))
            .collect();
        let head_pairs: BTreeMap<_, _> = matched
            .methods_matched
            .iter()
            .map(|p| {
                (
                    (p.head_module.clone(), p.head_index),
                    (p.base_module.clone(), p.base_index),
                )
            })
            .collect();
        let inverse: BTreeMap<_, _> = matched
            .modules_matched
            .iter()
            .map(|p| (p.head.clone(), p.base.clone()))
            .collect();
        let mut donors = BTreeMap::<ModuleKey, BTreeSet<ModuleKey>>::new();
        for split in &matched.modules_split {
            for part in &split.into {
                donors.entry(part.clone()).or_default().insert(split.from.clone());
            }
        }
        // The target lacks a declaration address. Allow every paired namesake declaration to avoid losing matches
        // when there are several donor modules.
        let mut targets = BTreeMap::<(ModuleKey, String), BTreeSet<Target>>::new();
        for pair in &matched.methods_matched {
            if let (Some(a), Some(b)) = (
                old_methods
                    .get(&pair.base_module)
                    .and_then(|m| m.get(pair.base_index)),
                new_methods
                    .get(&pair.head_module)
                    .and_then(|m| m.get(pair.head_index)),
            ) {
                targets
                    .entry((pair.head_module.clone(), name::fold(&b.name)))
                    .or_default()
                    .insert(Target::Internal {
                        module: pair.base_module.clone(),
                        method: name::fold(&a.name),
                    });
            }
        }
        Self {
            old_methods,
            new_methods,
            head_pairs,
            inverse,
            donors,
            targets,
        }
    }

    /// Possible base targets for a head site from all paired namesakes or the module match.
    fn head_targets(&self, target: &Target) -> Vec<Target> {
        match target {
            Target::Internal { module, method } => self
                .targets
                .get(&(module.clone(), name::fold(method)))
                .map_or_else(
                    || {
                        vec![Target::Internal {
                            module: mapped(module, &self.inverse),
                            method: name::fold(method),
                        }]
                    },
                    |set| set.iter().cloned().collect::<Vec<_>>(),
                ),
            Target::External { .. } => vec![base_target(target)],
        }
    }

    fn caller_identity(&self, edge: &Edge, is_head: bool, by_module: bool) -> SiteCaller {
        let canonical_module = edge.from_module.as_ref().map(|key| {
            if is_head {
                mapped(key, &self.inverse)
            } else {
                key.clone()
            }
        });
        if by_module {
            return SiteCaller::Other(canonical_module, None);
        }
        let methods = if is_head {
            &self.new_methods
        } else {
            &self.old_methods
        };
        let declaration = edge
            .from_module
            .as_ref()
            .and_then(|key| methods.get(key))
            .and_then(|methods| {
                methods.iter().enumerate().find(|(_, method)| {
                    edge.from_method
                        .as_ref()
                        .is_some_and(|n| name::eq(n, &method.name))
                        && method.line_start <= edge.line
                        && edge.line <= method.line_end
                })
            });
        if let (Some(module), Some((index, _))) = (&edge.from_module, declaration) {
            if is_head {
                if let Some((module, index)) = self.head_pairs.get(&(module.clone(), index)) {
                    return SiteCaller::Method {
                        head_only: false,
                        module: module.clone(),
                        index: *index,
                    };
                }
            }
            SiteCaller::Method {
                head_only: is_head,
                module: module.clone(),
                index,
            }
        } else {
            SiteCaller::Other(canonical_module, edge.from_method.as_deref().map(name::fold))
        }
    }

    /// Key base sites by caller declaration on the first pass and by module on the second.
    fn base_key(&self, edge: &Edge, by_module: bool) -> SiteKey {
        SiteKey::new(
            self.caller_identity(edge, false, by_module),
            base_target(&edge.to),
            edge.kind.clone(),
        )
    }

    /// Key head sites by caller declaration on the first pass and by module and split donors on the second.
    fn head_keys(&self, edge: &Edge, by_module: bool) -> Vec<SiteKey> {
        let callers = if by_module {
            let mut modules =
                BTreeSet::from([edge.from_module.as_ref().map(|key| mapped(key, &self.inverse))]);
            if let Some(key) = &edge.from_module {
                modules.extend(self.donors.get(key).into_iter().flatten().cloned().map(Some));
            }
            modules
                .into_iter()
                .map(|module| SiteCaller::Other(module, None))
                .collect::<Vec<_>>()
        } else {
            vec![self.caller_identity(edge, true, false)]
        };
        let mut keys = Vec::new();
        for caller in callers {
            for target in self.head_targets(&edge.to) {
                keys.push(SiteKey::new(caller.clone(), target, edge.kind.clone()));
            }
        }
        keys
    }
}

/// Snapshot site indices ordered by file, line and column.
fn sorted_positions(snapshot: &Snapshot) -> Vec<usize> {
    let mut indices: Vec<_> = (0..snapshot.edges.len()).collect();
    indices.sort_by(|&a, &b| {
        let (a, b) = (&snapshot.edges[a], &snapshot.edges[b]);
        (&a.file, a.line, a.col, a).cmp(&(&b.file, b.line, b.col, b))
    });
    indices
}

/// Result of searching for an alternating path from one head site.
struct Search {
    found: Option<(usize, usize, bool)>,
    parents: BTreeMap<usize, (usize, usize, bool)>,
    any_free: bool,
}

/// Track base site classes, free sites in each class and existing matches.
struct Pairing<'a> {
    base: &'a Snapshot,
    head: &'a Snapshot,
    base_order: Vec<usize>,
    head_order: Vec<usize>,
    /// Eligible first-pass classes for each head site in ascending order.
    primary: Vec<Vec<usize>>,
    /// Eligible second-pass classes by module and donor for each head site in ascending order.
    by_module: Vec<Vec<usize>>,
    members: Vec<Vec<usize>>,
    base_class: Vec<usize>,
    ranks: Vec<usize>,
    free: Vec<BTreeSet<usize>>,
    pairs: Vec<Option<(usize, bool)>>,
    paired_head: Vec<bool>,
}

/// Distinct classes in ascending order.
fn sorted_classes(classes: impl Iterator<Item = usize>) -> Vec<usize> {
    classes.collect::<BTreeSet<_>>().into_iter().collect()
}

impl<'a> Pairing<'a> {
    /// Release each pass's key table after looking up classes for head sites to limit memory use.
    fn new(base: &'a Snapshot, head: &'a Snapshot, identities: &Identities<'_>) -> Self {
        let base_order = sorted_positions(base);
        let head_order = sorted_positions(head);
        // Group base sites with the same declaration and target. Traverse the residual network by class to avoid a
        // full Cartesian product of sites.
        let mut classes = BTreeMap::<SiteKey, usize>::new();
        let mut members = Vec::<Vec<usize>>::new();
        let mut base_class = vec![0; base.edges.len()];
        let mut ranks = vec![0; base.edges.len()];
        for (rank, &b) in base_order.iter().enumerate() {
            let next = classes.len();
            let group = *classes
                .entry(identities.base_key(&base.edges[b], false))
                .or_insert_with(|| {
                    members.push(Vec::new());
                    next
                });
            members[group].push(b);
            base_class[b] = group;
            ranks[b] = rank;
        }
        let primary: Vec<_> = head
            .edges
            .iter()
            .map(|edge| {
                let keys = identities.head_keys(edge, false);
                sorted_classes(keys.iter().filter_map(|key| classes.get(key).copied()))
            })
            .collect();
        drop(classes);
        let mut module_classes = BTreeMap::<SiteKey, BTreeSet<usize>>::new();
        for (b, edge) in base.edges.iter().enumerate() {
            module_classes
                .entry(identities.base_key(edge, true))
                .or_default()
                .insert(base_class[b]);
        }
        let by_module: Vec<_> = head
            .edges
            .iter()
            .map(|edge| {
                let keys = identities.head_keys(edge, true);
                sorted_classes(
                    keys.iter()
                        .filter_map(|key| module_classes.get(key))
                        .flatten()
                        .copied(),
                )
            })
            .collect();
        drop(module_classes);
        let free: Vec<BTreeSet<usize>> = members
            .iter()
            .map(|items| items.iter().map(|&b| ranks[b]).collect())
            .collect();
        Self {
            base,
            head,
            base_order,
            head_order,
            primary,
            by_module,
            members,
            base_class,
            ranks,
            free,
            pairs: vec![None::<(usize, bool)>; base.edges.len()],
            paired_head: vec![false; head.edges.len()],
        }
    }

    /// Eligible base classes for each head site, direct matches first.
    fn adjacency(&self, by_module: bool) -> Adjacency {
        self.primary
            .iter()
            .zip(&self.by_module)
            .map(|(primary, module)| {
                let mut groups: BTreeSet<_> = primary.iter().copied().collect();
                if by_module {
                    groups.extend(module.iter().copied());
                }
                let mut groups: Vec<_> = groups
                    .into_iter()
                    .map(|g| (g, primary.binary_search(&g).is_ok()))
                    .collect();
                groups.sort_by_key(|&(g, primary)| (!primary, g));
                groups
            })
            .collect()
    }

    /// Match exact coordinates after canonicalizing the declaration and target.
    fn pair_exact(&mut self, adjacency: &Adjacency) {
        let (base, head) = (self.base, self.head);
        // Canonicalize declarations and targets before comparing coordinates so a caller or module rename does not
        // make an old line look new.
        let mut exact = BTreeMap::<((Option<&str>, u32, u32), usize), VecDeque<usize>>::new();
        for &b in &self.base_order {
            if self.pairs[b].is_none() {
                let edge = &base.edges[b];
                // A canonical BSL declaration class determines the file. Moving to another file preserves an exact
                // position match.
                let file = edge.from_module.is_none().then_some(edge.file.as_str());
                exact
                    .entry(((file, edge.line, edge.col), self.base_class[b]))
                    .or_default()
                    .push_back(b);
            }
        }
        for &h in &self.head_order {
            if self.paired_head[h] {
                continue;
            }
            let edge = &head.edges[h];
            let file = edge.from_module.is_none().then_some(edge.file.as_str());
            for &(group, primary) in &adjacency[h] {
                if let Some(b) = exact
                    .get_mut(&((file, edge.line, edge.col), group))
                    .and_then(VecDeque::pop_front)
                {
                    self.free[group].remove(&self.ranks[b]);
                    self.pairs[b] = Some((h, primary));
                    self.paired_head[h] = true;
                    break;
                }
            }
        }
    }

    /// Search from an unmatched head site to a free base site.
    fn search(&self, root: usize, adjacency: &Adjacency, by_module: bool) -> Search {
        let (free, members, pairs) = (&self.free, &self.members, &self.pairs);
        let mut queue = VecDeque::from([root]);
        let mut distances = BTreeMap::from([(root, 0_i32)]);
        let mut group_distances = BTreeMap::new();
        let mut parents = BTreeMap::<usize, (usize, usize, bool)>::new();
        let mut found = None;
        let mut any_free = false;
        // First-pass edges cost -1 forward and +1 backward. Second-pass edges cost zero. Allow only zero-cost
        // paths in the second pass to reconsider equivalent targets while preserving the first-pass maximum.
        'search: while let Some(h) = queue.pop_front() {
            for &(group, primary) in &adjacency[h] {
                let distance = distances[&h] - i32::from(primary);
                if group_distances.get(&group).is_some_and(|&old| old <= distance) {
                    continue;
                }
                group_distances.insert(group, distance);
                if let Some(&rank) = free[group].first() {
                    any_free = true;
                    if distance == if by_module { 0 } else { -1 } {
                        found = Some((h, self.base_order[rank], primary));
                        break 'search;
                    }
                }
                for &b in &members[group] {
                    if let Some((old_head, old_primary)) = pairs[b] {
                        let next_distance = distance + i32::from(old_primary);
                        if distances.get(&old_head).is_none_or(|&old| next_distance < old) {
                            distances.insert(old_head, next_distance);
                            parents.insert(old_head, (h, b, primary));
                            queue.push_back(old_head);
                        }
                    }
                }
            }
        }
        Search {
            found,
            parents,
            any_free,
        }
    }

    /// Use augmenting paths to maximize matches among remaining sites.
    fn pair_by_paths(&mut self, adjacency: &Adjacency, by_module: bool) {
        let mut saturated = BTreeSet::<Vec<(usize, bool)>>::new();
        for root in self.head_order.clone() {
            if self.paired_head[root] || saturated.contains(&adjacency[root]) {
                continue;
            }
            let Search {
                found,
                parents,
                any_free,
            } = self.search(root, adjacency, by_module);
            let Some((mut h, mut b, mut primary)) = found else {
                if !any_free {
                    saturated.insert(adjacency[root].clone());
                }
                continue;
            };
            self.free[self.base_class[b]].remove(&self.ranks[b]);
            loop {
                self.pairs[b] = Some((h, primary));
                self.paired_head[h] = true;
                let Some(&(previous_head, previous_base, previous_primary)) = parents.get(&h) else {
                    break;
                };
                h = previous_head;
                b = previous_base;
                primary = previous_primary;
            }
        }
    }

    /// Matched base site index for each head site.
    fn partners(&self) -> Vec<Option<usize>> {
        let mut partners = vec![None; self.head.edges.len()];
        for (b, pair) in self.pairs.iter().enumerate() {
            if let Some((h, _)) = pair {
                partners[*h] = Some(b);
            }
        }
        partners
    }
}

/// Pair both site lists in two passes, preserving multiplicity. First match caller declarations and targets via
/// methods_matched. Then match by module or split part and target. Existing parts retain links to themselves and
/// all donor modules. Each pass keeps exact sites first, then maximizes remaining matches. Augmenting paths
/// prevent a flexible part from taking the only available donor's site from another part. Read method matches
/// without changing them. Coordinates select which site survives without determining novelty. The second pass can
/// exchange equivalent first-pass matches while preserving their count. Return the paired base index for each head
/// site.
pub(crate) fn site_pairs(matched: &RevisionMatch, base: &Snapshot, head: &Snapshot) -> Vec<Option<usize>> {
    let identities = Identities::new(matched, base, head);
    let mut pairing = Pairing::new(base, head, &identities);
    drop(identities);
    for by_module in [false, true] {
        let adjacency = pairing.adjacency(by_module);
        pairing.pair_exact(&adjacency);
        pairing.pair_by_paths(&adjacency, by_module);
    }
    pairing.partners()
}

/// Unpaired head sites are new. Unpaired base sites have disappeared.
pub(crate) fn changed_sites(
    matched: &RevisionMatch,
    base: &Snapshot,
    head: &Snapshot,
) -> (Vec<Edge>, Vec<Edge>) {
    let partners = site_pairs(matched, base, head);
    let mut used_base = vec![false; base.edges.len()];
    for &b in partners.iter().flatten() {
        used_base[b] = true;
    }
    let added = head
        .edges
        .iter()
        .zip(&partners)
        .filter(|(_, partner)| partner.is_none())
        .map(|(edge, _)| edge.clone())
        .collect();
    let removed = base
        .edges
        .iter()
        .zip(&used_base)
        .filter(|(_, used)| !**used)
        .map(|(edge, _)| edge.clone())
        .collect();
    (added, removed)
}

/// Track live site keys in tests. Each key carries a token so the peak reveals any matching strategy that
/// accumulates keys.
#[cfg(test)]
pub(crate) mod live_keys {
    use std::cell::Cell;
    use std::cmp::Ordering;

    thread_local! {
        static LIVE: Cell<usize> = const { Cell::new(0) };
        static PEAK: Cell<usize> = const { Cell::new(0) };
    }

    /// Exclude the tracking token from key comparisons.
    pub(super) struct Token;

    impl Token {
        pub(super) fn new() -> Self {
            let live = LIVE.with(|live| {
                live.set(live.get() + 1);
                live.get()
            });
            PEAK.with(|peak| peak.set(peak.get().max(live)));
            Self
        }
    }

    impl Clone for Token {
        fn clone(&self) -> Self {
            Self::new()
        }
    }

    impl Drop for Token {
        fn drop(&mut self) {
            LIVE.with(|live| live.set(live.get() - 1));
        }
    }

    impl PartialEq for Token {
        fn eq(&self, _: &Self) -> bool {
            true
        }
    }

    impl Eq for Token {}

    impl PartialOrd for Token {
        fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
            Some(self.cmp(other))
        }
    }

    impl Ord for Token {
        fn cmp(&self, _: &Self) -> Ordering {
            Ordering::Equal
        }
    }

    /// Return peak live keys since the last call and reset the peak to the current count.
    pub(crate) fn take_peak() -> usize {
        let live = LIVE.with(Cell::get);
        PEAK.with(|peak| peak.replace(live))
    }
}
