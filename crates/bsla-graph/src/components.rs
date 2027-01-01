//! Direct subsystem membership and production code coverage.

use std::collections::{BTreeMap, BTreeSet};

use bsla_core::{name, *};

fn folded(value: &str) -> String {
    name::fold(&name::nfc(value))
}

fn lookup_key(value: &str) -> String {
    value.split_once(':').map_or_else(
        || name::nfc(value),
        |(project, item)| format!("{}:{}", name::nfc(project), folded(item)),
    )
}

fn own_subsystems<'a>(snapshot: &Snapshot, subsystems: &'a [Subsystem]) -> Vec<&'a Subsystem> {
    let projects: BTreeSet<_> = snapshot
        .projects
        .iter()
        .filter(|project| project.role == ProjectRole::Production)
        .map(|project| name::nfc(&project.name))
        .collect();
    subsystems
        .iter()
        .filter(|subsystem| {
            subsystem.belonging == Belonging::Own && projects.contains(&name::nfc(&subsystem.project))
        })
        .collect()
}

fn container(subsystem: &Subsystem, own: &[&Subsystem]) -> bool {
    own.iter().any(|child| {
        name::nfc(&child.project) == name::nfc(&subsystem.project)
            && child
                .parent
                .as_deref()
                .is_some_and(|parent| folded(parent) == folded(&subsystem.path))
    })
}

fn empty_placement(object: &str) -> ObjectPlacement {
    ObjectPlacement {
        object: object.into(),
        components: vec![],
        containers: vec![],
        adopted: vec![],
        placement: Placement::None,
    }
}

/// Build the direct membership index once for repeated boundary checks. Exclude inherited membership and adopted
/// subsystems from components.
pub struct ComponentIndex {
    members: BTreeMap<String, ObjectPlacement>,
    leaves: BTreeSet<ComponentKey>,
    pub container_keys: BTreeSet<ComponentKey>,
    subsystem_members: BTreeMap<ComponentKey, BTreeSet<String>>,
    subsystems: u32,
    containers: u32,
}

impl ComponentIndex {
    /// Index all snapshot subsystems by project role.
    pub fn new(snapshot: &Snapshot) -> Self {
        Self::with_subsystems(snapshot, &snapshot.subsystems)
    }

    /// Index the supplied subsystems using project roles and known objects from the snapshot's
    /// `object_belongings`. This lets `base_side_subsystems` express base membership using head names.
    pub fn with_subsystems(snapshot: &Snapshot, subsystems: &[Subsystem]) -> Self {
        let known: BTreeSet<_> = snapshot
            .object_belongings
            .keys()
            .map(|key| lookup_key(key))
            .collect();
        let own = own_subsystems(snapshot, subsystems);
        let own_keys: BTreeSet<_> = own
            .iter()
            .map(|s| lookup_key(&ComponentKey::new(&s.project, &s.path).0))
            .collect();
        let containers: BTreeSet<_> = own
            .iter()
            .filter(|s| container(s, &own))
            .map(|s| lookup_key(&ComponentKey::new(&s.project, &s.path).0))
            .collect();
        let mut result = Self {
            members: BTreeMap::new(),
            container_keys: own
                .iter()
                .filter(|s| container(s, &own))
                .map(|s| ComponentKey::new(&s.project, &s.path))
                .collect(),
            leaves: own
                .iter()
                .filter(|s| !container(s, &own))
                .map(|s| ComponentKey::new(&s.project, &s.path))
                .collect(),
            subsystem_members: BTreeMap::new(),
            subsystems: own_keys.len() as u32,
            containers: containers.len() as u32,
        };
        for subsystem in subsystems {
            let key = ComponentKey::new(&subsystem.project, &subsystem.path);
            let folded_key = lookup_key(&key.0);
            if subsystem.belonging == Belonging::Own && !own_keys.contains(&folded_key) {
                continue;
            }
            for owner in &subsystem.content {
                let object = format!("{}:{owner}", subsystem.project);
                if !known.contains(&lookup_key(&object)) {
                    continue;
                }
                result
                    .subsystem_members
                    .entry(key.clone())
                    .or_default()
                    .insert(lookup_key(&object));
                let entry = result
                    .members
                    .entry(lookup_key(&object))
                    .or_insert_with(|| empty_placement(&object));
                if subsystem.belonging == Belonging::Adopted {
                    entry.adopted.push(subsystem.path.clone());
                } else if containers.contains(&folded_key) {
                    entry.containers.push(key.clone());
                } else {
                    entry.components.push(key.clone());
                }
            }
        }
        for entry in result.members.values_mut() {
            entry.components.sort();
            entry.components.dedup();
            entry.containers.sort();
            entry.containers.dedup();
            entry.adopted.sort();
            entry.adopted.dedup();
            entry.placement = if !entry.components.is_empty() {
                Placement::Placed
            } else if !entry.containers.is_empty() {
                Placement::ContainerOnly
            } else if !entry.adopted.is_empty() {
                Placement::AdoptedOnly
            } else {
                Placement::None
            };
        }
        result
    }

    /// All own leaf subsystems, including empty ones.
    pub fn component_keys(&self) -> &BTreeSet<ComponentKey> {
        &self.leaves
    }

    /// Check membership in the subsystem or a descendant using a case-insensitive path pattern.
    pub fn in_subsystem(&self, object: &str, pattern: &str) -> bool {
        let object = lookup_key(object);
        let mask = bsla_core::mask::Mask::new(&name::nfc(pattern));
        self.subsystem_members.iter().any(|(key, members)| {
            let Some((project, path)) = key.0.split_once(':') else {
                return false;
            };
            if !object.starts_with(&format!("{project}:")) || !members.contains(&object) {
                return false;
            }
            let mut ancestor = path;
            loop {
                if mask.matches(ancestor) {
                    return true;
                }
                let Some((parent, _)) = ancestor.rsplit_once('/') else {
                    return false;
                };
                ancestor = parent;
            }
        })
    }

    /// Full membership. Unknown objects have placement None and empty lists.
    pub fn object_placement(&self, object: &str) -> ObjectPlacement {
        let mut result = self
            .members
            .get(&lookup_key(object))
            .cloned()
            .unwrap_or_else(|| empty_placement(object));
        result.object = object.into();
        result
    }

    /// Object components by key. Unknown objects have none.
    pub fn object_components(&self, object: &str) -> &[ComponentKey] {
        self.members
            .get(&lookup_key(object))
            .map_or(&[], |entry| entry.components.as_slice())
    }

    /// Containers listing the object directly, ordered by key.
    pub fn object_containers(&self, object: &str) -> &[ComponentKey] {
        self.members
            .get(&lookup_key(object))
            .map_or(&[], |entry| entry.containers.as_slice())
    }

    /// Check for a shared component. Sharing a container alone does not qualify.
    pub fn share_component(&self, left: &str, right: &str) -> bool {
        let right = self.object_components(right);
        self.object_components(left)
            .iter()
            .any(|key| right.binary_search(key).is_ok())
    }
}

/// For a newly created subsystem, look up each owner's `identity` key "<project>:<owner>" in `object_renames` to
/// recover the base name. Keep unmatched owners unchanged.
fn base_owner(project: &str, owner: &str, object_renames: &BTreeMap<String, String>) -> String {
    let id = format!("{}:{}", name::nfc(project), name::fold(&name::nfc(owner)));
    object_renames
        .get(&id)
        .and_then(|base| base.split_once(':'))
        .map_or_else(|| owner.to_owned(), |(_, base_owner)| base_owner.to_owned())
}

/// For an unpaired base subsystem, replace the parent prefix if mapped. If a head subsystem already occupies the
/// new path, retain the deleted subsystem's base path and parent to avoid merging their members.
fn deleted_subsystem(
    subsystem: &Subsystem,
    translated: &BTreeMap<ComponentKey, String>,
    occupied: &BTreeSet<ComponentKey>,
) -> Subsystem {
    let mut result = subsystem.clone();
    let Some(parent) = &subsystem.parent else {
        return result;
    };
    let Some(path) = translated.get(&component_match::identity(&ComponentKey::new(
        &subsystem.project,
        parent,
    ))) else {
        return result;
    };
    if path != parent && subsystem.path.starts_with(parent.as_str()) {
        let moved = format!("{path}{}", &subsystem.path[parent.len()..]);
        if occupied.contains(&component_match::identity(&ComponentKey::new(
            &subsystem.project,
            &moved,
        ))) {
            return result;
        }
        result.path = moved;
        result.parent = Some(path.clone());
    }
    result
}

/// Base subsystems expressed using head names.
///
/// For matched pairs, use the head path, parent, name and UUID with base membership. For new head subsystems, keep
/// head membership but map renamed objects to base names via `object_renames` using `subsystems` identity keys.
/// For deleted subsystems, keep base membership and map the parent only if the resulting path is free. Sort by
/// `ComponentKey`.
pub fn base_side_subsystems(
    base: &Snapshot,
    head: &Snapshot,
    object_renames: &BTreeMap<String, String>,
) -> Vec<Subsystem> {
    let pairs = component_match::matching(base, head);
    let heads: BTreeMap<_, _> = head
        .subsystems
        .iter()
        .map(|s| (ComponentKey::new(&s.project, &s.path), s))
        .collect();
    let paired: BTreeSet<_> = pairs.values().collect();
    let occupied: BTreeSet<_> = head
        .subsystems
        .iter()
        .map(|s| component_match::identity(&ComponentKey::new(&s.project, &s.path)))
        .collect();
    let mut result: Vec<_> = head
        .subsystems
        .iter()
        .filter(|s| !paired.contains(&ComponentKey::new(&s.project, &s.path)))
        .map(|s| Subsystem {
            content: s
                .content
                .iter()
                .map(|owner| base_owner(&s.project, owner, object_renames))
                .collect(),
            ..s.clone()
        })
        .collect();
    // Process parents before children by increasing path depth.
    let mut ordered: Vec<_> = base.subsystems.iter().collect();
    ordered.sort_by_key(|s| s.path.split('/').count());
    let mut translated = BTreeMap::new();
    for subsystem in ordered {
        let key = ComponentKey::new(&subsystem.project, &subsystem.path);
        let item = pairs
            .get(&key)
            .and_then(|head_key| heads.get(head_key))
            .map_or_else(
                || deleted_subsystem(subsystem, &translated, &occupied),
                |head_subsystem| Subsystem {
                    content: subsystem.content.clone(),
                    belonging: subsystem.belonging.clone(),
                    in_command_interface: subsystem.in_command_interface,
                    ..(*head_subsystem).clone()
                },
            );
        translated.insert(component_match::identity(&key), item.path.clone());
        result.push(item);
    }
    result.sort_by_key(|s| ComponentKey::new(&s.project, &s.path));
    result
}

/// Return direct memberships for "<project>:<owner>". Parent containers do not inherit child members.
pub fn object_placement(snapshot: &Snapshot, object: &str) -> ObjectPlacement {
    ComponentIndex::new(snapshot).object_placement(object)
}

/// Own leaf subsystems containing the object, ordered by key.
pub fn object_components(snapshot: &Snapshot, object: &str) -> Vec<ComponentKey> {
    object_placement(snapshot, object).components
}

/// Own containers listing the object directly, ordered by key.
pub fn object_containers(snapshot: &Snapshot, object: &str) -> Vec<ComponentKey> {
    object_placement(snapshot, object).containers
}

/// Shared own components of two objects, excluding shared containers.
pub fn common_components(snapshot: &Snapshot, left: &str, right: &str) -> Vec<ComponentKey> {
    let index = ComponentIndex::new(snapshot);
    let right = index.object_components(right);
    index
        .object_components(left)
        .iter()
        .filter(|key| right.binary_search(key).is_ok())
        .cloned()
        .collect()
}

/// Check for a shared own leaf subsystem when evaluating interface boundaries.
pub fn share_component(snapshot: &Snapshot, left: &str, right: &str) -> bool {
    ComponentIndex::new(snapshot).share_component(left, right)
}

/// Calculate object placement and coverage of own production modules.
pub fn report(snapshot: &Snapshot) -> ComponentsReport {
    let index = ComponentIndex::new(snapshot);
    let mut result = ComponentsReport::default();
    result.coverage.subsystems = index.subsystems;
    result.coverage.containers = index.containers;
    result.coverage.components = result.coverage.subsystems - result.coverage.containers;
    let belongings: BTreeMap<_, _> = snapshot
        .object_belongings
        .iter()
        .map(|(key, belonging)| (lookup_key(key), belonging))
        .collect();
    let mut objects = BTreeMap::<String, (String, BTreeSet<&ModuleKey>)>::new();
    for module in &snapshot.modules {
        if module.role != ProjectRole::Production {
            continue;
        }
        let object = format!("{}:{}", module.key.project(), module.key.owner());
        let entry = objects
            .entry(lookup_key(&object))
            .or_insert_with(|| (object.clone(), BTreeSet::new()));
        if object < entry.0 {
            entry.0 = object;
        }
        if module.belonging == Belonging::Own {
            entry.1.insert(&module.key);
        }
    }
    for (_, (object, modules)) in objects {
        let placement = index.object_placement(&object);
        let c = &mut result.coverage;
        let modules = modules.len() as u32;
        c.modules += modules;
        if !placement.components.is_empty() || !placement.containers.is_empty() {
            c.modules_in_own += modules;
        }
        if placement.components.len() > 1 {
            c.modules_multi += modules;
        }
        if placement.placement == Placement::Placed {
            c.modules_placed += modules;
        }
        if belongings.get(&lookup_key(&object)) != Some(&&Belonging::Own) {
            continue;
        }
        c.objects += 1;
        if !placement.components.is_empty() || !placement.containers.is_empty() {
            c.objects_in_own += 1;
        }
        if placement.components.len() > 1 {
            c.objects_multi += 1;
        }
        match placement.placement {
            Placement::Placed => {
                c.objects_placed += 1;
            }
            Placement::ContainerOnly => c.objects_container_only += 1,
            Placement::AdoptedOnly => c.objects_adopted_only += 1,
            Placement::None => c.objects_none += 1,
        }
        result.placements.push(placement);
    }
    result
        .placements
        .sort_by(|left, right| left.object.cmp(&right.object));
    fill_graph(snapshot, &index, &mut result);
    result
}

/// Coverage of own objects and modules in production projects.
pub fn coverage(snapshot: &Snapshot) -> SubsystemCoverage {
    report(snapshot).coverage
}

/// Placement by object key for each own object with a module in a production project.
pub fn placements(snapshot: &Snapshot) -> Vec<ObjectPlacement> {
    report(snapshot).placements
}

#[cfg(test)]
#[path = "components_tests.rs"]
mod tests;

fn object_key(module: &ModuleKey) -> String {
    format!("{}:{}", module.project(), module.owner())
}

fn working_calls(snapshot: &Snapshot) -> impl Iterator<Item = (&Edge, &ModuleKey, &ModuleKey)> {
    let working: BTreeSet<_> = snapshot
        .modules
        .iter()
        .filter(|m| m.role == ProjectRole::Production)
        .map(|m| &m.key)
        .collect();
    snapshot.edges.iter().filter_map(move |edge| {
        let (Some(from), Target::Internal { module: to, .. }) = (&edge.from_module, &edge.to) else {
            return None;
        };
        (edge.kind == EdgeKind::Call && from != to && working.contains(from) && working.contains(to))
            .then_some((edge, from, to))
    })
}

/// Mutual dependencies excluding ancestor and descendant pairs within a project.
pub fn mutual_pairs(edges: &[ComponentEdge]) -> Vec<(ComponentKey, ComponentKey)> {
    let pairs: BTreeSet<_> = edges.iter().map(|e| (&e.from, &e.to)).collect();
    pairs
        .iter()
        .filter_map(|&(a, b)| {
            let (Some((ap, a_path)), Some((bp, b_path))) = (a.0.split_once(':'), b.0.split_once(':')) else {
                return None;
            };
            let related = ap == bp
                && (folded(a_path).starts_with(&format!("{}/", folded(b_path)))
                    || folded(b_path).starts_with(&format!("{}/", folded(a_path))));
            (a < b && !related && pairs.contains(&(b, a))).then(|| (a.clone(), b.clone()))
        })
        .collect()
}

fn component_cycles(keys: &[ComponentKey], edges: &[ComponentEdge]) -> Vec<Vec<ComponentKey>> {
    let indices: BTreeMap<_, _> = keys.iter().enumerate().map(|(i, k)| (k, i)).collect();
    let mut graph = vec![Vec::new(); keys.len()];
    let mut reverse = graph.clone();
    for edge in edges {
        let a = indices[&edge.from];
        let b = indices[&edge.to];
        graph[a].push(b);
        reverse[b].push(a);
    }
    let mut seen = BTreeSet::new();
    let mut order = Vec::new();
    for root in 0..keys.len() {
        let mut stack = vec![(root, false)];
        while let Some((node, finish)) = stack.pop() {
            if finish {
                order.push(node);
            } else if seen.insert(node) {
                stack.push((node, true));
                stack.extend(graph[node].iter().rev().map(|&n| (n, false)));
            }
        }
    }
    seen.clear();
    let mut cycles = Vec::new();
    for &root in order.iter().rev() {
        if seen.contains(&root) {
            continue;
        }
        let mut group = Vec::new();
        let mut stack = vec![root];
        while let Some(node) = stack.pop() {
            if seen.insert(node) {
                group.push(keys[node].clone());
                stack.extend(&reverse[node]);
            }
        }
        if group.len() > 1 {
            group.sort();
            cycles.push(group);
        }
    }
    cycles.sort();
    cycles
}

fn fill_graph(snapshot: &Snapshot, index: &ComponentIndex, report: &mut ComponentsReport) {
    type Methods = BTreeSet<(ModuleKey, String)>;
    let mut interfaces = BTreeMap::<ComponentKey, Methods>::new();
    for m in snapshot
        .modules
        .iter()
        .filter(|m| m.role == ProjectRole::Production)
    {
        for key in index.object_components(&object_key(&m.key)) {
            for method in m
                .methods
                .iter()
                .filter(|m| m.export && m.visibility == Visibility::Public)
            {
                interfaces
                    .entry(key.clone())
                    .or_default()
                    .insert((m.key.clone(), name::fold(&method.name)));
            }
        }
    }
    let modules: BTreeMap<_, _> = snapshot.modules.iter().map(|m| (&m.key, m)).collect();
    let mut edges = BTreeMap::<(ComponentKey, ComponentKey), (u32, BTreeSet<(ModuleKey, ModuleKey)>)>::new();
    let mut used = BTreeMap::<(ComponentKey, ComponentKey), Methods>::new();
    for (edge, from, to) in working_calls(snapshot) {
        let a = object_key(from);
        let b = object_key(to);
        let callers = index.object_components(&a);
        let targets = index.object_components(&b);
        let Target::Internal { method, .. } = &edge.to else {
            continue;
        };
        let exported = modules[to]
            .methods
            .iter()
            .any(|m| m.export && name::eq(&m.name, method));
        if exported {
            for key in targets.iter().filter(|key| !callers.contains(key)) {
                interfaces
                    .entry(key.clone())
                    .or_default()
                    .insert((to.clone(), name::fold(method)));
            }
            // Count interface use even for objects with shared membership. The dependency graph filter does not
            // limit the numerator.
            for from_key in callers {
                for to_key in targets.iter().filter(|key| *key != from_key) {
                    used.entry((from_key.clone(), to_key.clone()))
                        .or_default()
                        .insert((to.clone(), name::fold(method)));
                }
            }
        }
        if index.share_component(&a, &b) {
            continue;
        }
        for from_key in callers {
            for to_key in targets {
                let entry = edges.entry((from_key.clone(), to_key.clone())).or_default();
                entry.0 += 1;
                entry.1.insert((from.clone(), to.clone()));
            }
        }
    }
    for ((from, to), (sites, pairs)) in edges {
        let mut used = used.remove(&(from.clone(), to.clone())).unwrap_or_default();
        let interface = interfaces.get(&to).cloned().unwrap_or_default();
        used.retain(|method| interface.contains(method));
        report.edges.push(ComponentEdge {
            from,
            to,
            sites,
            module_pairs: pairs.into_iter().collect(),
            interface_methods: interface.len() as u32,
            used_methods: used.len() as u32,
            interface_modules: interface.iter().map(|(m, _)| m).collect::<BTreeSet<_>>().len() as u32,
            used_modules: used.iter().map(|(m, _)| m).collect::<BTreeSet<_>>().len() as u32,
        });
    }
    for key in index.component_keys() {
        let members: Vec<_> = snapshot
            .modules
            .iter()
            .filter(|m| {
                m.role == ProjectRole::Production
                    && index.object_components(&object_key(&m.key)).contains(key)
            })
            .collect();
        let ce = report.edges.iter().filter(|e| &e.from == key).count() as u32;
        let ca = report.edges.iter().filter(|e| &e.to == key).count() as u32;
        report.components.push(ComponentMetrics {
            key: key.clone(),
            objects: members
                .iter()
                .map(|m| lookup_key(&object_key(&m.key)))
                .collect::<BTreeSet<_>>()
                .len() as u32,
            modules: members.len() as u32,
            lines: members.iter().map(|m| m.lines).sum(),
            ce,
            ca,
            instability: (ca + ce != 0)
                .then(|| (f64::from(ce) / f64::from(ca + ce) * 10000.0).round() / 10000.0),
            ..Default::default()
        });
    }
    report.mutual = mutual_pairs(&report.edges);
    report.cycles = component_cycles(
        &index.component_keys().iter().cloned().collect::<Vec<_>>(),
        &report.edges,
    );
}

/// Build the graph and check current architecture rules using one placement index.
pub fn report_with_settings(snapshot: &Snapshot, settings: &ArchitectureSettings) -> ComponentsReport {
    let mut report = report(snapshot);
    report.contract_violations = contract_violations(snapshot, settings, &BTreeMap::new());
    report
}

fn module_name(key: &ModuleKey) -> String {
    if let Some(name) = key.owner().strip_prefix("CommonModule.") {
        return name.into();
    }
    key.part()
        .map_or_else(|| key.owner().into(), |part| format!("{}/{part}", key.owner()))
}

fn matches_module(pattern: &str, module: &str) -> bool {
    bsla_core::mask::Mask::new(&name::nfc(pattern)).matches(&name::nfc(module))
}

type Groups = BTreeMap<String, BTreeSet<ModuleKey>>;
fn resolve_groups(
    snapshot: &Snapshot,
    index: &ComponentIndex,
    settings: &ArchitectureSettings,
    renames: &BTreeMap<ModuleKey, ModuleKey>,
) -> Groups {
    settings
        .groups
        .iter()
        .map(|group| {
            let members = snapshot
                .modules
                .iter()
                .filter(|m| m.role == ProjectRole::Production)
                .filter(|m| {
                    let name = renames.get(&m.key).map_or_else(|| m.name.clone(), module_name);
                    group.modules.iter().any(|p| matches_module(p, &name))
                        || group
                            .subsystems
                            .iter()
                            .any(|p| index.in_subsystem(&object_key(&m.key), p))
                })
                .map(|m| m.key.clone())
                .collect();
            (name::fold(&group.name), members)
        })
        .collect()
}

/// Check each pattern separately so a valid adjacent pattern cannot hide an error.
pub fn validate_architecture(snapshot: &Snapshot, settings: &ArchitectureSettings) -> Result<(), String> {
    let index = ComponentIndex::new(snapshot);
    let groups = resolve_groups(snapshot, &index, settings, &BTreeMap::new());
    for group in &settings.groups {
        let error = |detail: &str| format!("architecture.groups \"{}\": {detail}", group.name);
        if groups[&name::fold(&group.name)].is_empty() {
            return Err(error("group has no modules"));
        }
        for pattern in &group.modules {
            if !snapshot
                .modules
                .iter()
                .any(|m| m.role == ProjectRole::Production && matches_module(pattern, &m.name))
            {
                return Err(error(&format!("pattern \"{pattern}\" matches no modules")));
            }
        }
        for pattern in &group.subsystems {
            if !snapshot.modules.iter().any(|m| {
                m.role == ProjectRole::Production && index.in_subsystem(&object_key(&m.key), pattern)
            }) {
                return Err(error(&format!("subsystem \"{pattern}\" contains no modules")));
            }
        }
    }
    for contract in &settings.only_through {
        for pattern in &contract.modules {
            if !snapshot.modules.iter().any(|m| {
                groups
                    .get(&name::fold(&contract.group))
                    .is_some_and(|g| g.contains(&m.key))
                    && matches_module(pattern, &m.name)
            }) {
                return Err(format!(
                    "architecture.only_through \"{}\": pattern \"{pattern}\" matches no module in the group",
                    contract.name
                ));
            }
        }
    }
    Ok(())
}

/// Check against head settings. Apply existing module renames when checking the base.
pub fn contract_violations(
    snapshot: &Snapshot,
    settings: &ArchitectureSettings,
    renames: &BTreeMap<ModuleKey, ModuleKey>,
) -> Vec<ContractViolation> {
    contract_violations_with_index(snapshot, &ComponentIndex::new(snapshot), settings, renames)
}

/// Check violations using the prepared membership index with head names on the base side.
pub fn contract_violations_with_index(
    snapshot: &Snapshot,
    index: &ComponentIndex,
    settings: &ArchitectureSettings,
    renames: &BTreeMap<ModuleKey, ModuleKey>,
) -> Vec<ContractViolation> {
    if !settings.has_contracts() {
        return Vec::new();
    }
    let groups = resolve_groups(snapshot, index, settings, renames);
    let member =
        |group: &str, module: &ModuleKey| groups.get(&name::fold(group)).is_some_and(|g| g.contains(module));
    type ViolationKey = (String, ModuleKey, ModuleKey, Option<String>, Option<String>);
    let mut violations = BTreeMap::<ViolationKey, Vec<SiteRef>>::new();
    for (edge, from, to) in working_calls(snapshot) {
        let mut names = BTreeMap::new();
        for c in &settings.layers {
            if let Some((a, b)) = c.order.iter().enumerate().find_map(|(i, a)| {
                member(a, from)
                    .then(|| c.order.iter().take(i).find(|b| member(b, to)).map(|b| (a, b)))
                    .flatten()
            }) {
                names.insert(&c.name, (Some(a.clone()), Some(b.clone())));
            }
        }
        for c in &settings.forbidden {
            if member(&c.from, from) && member(&c.to, to) {
                names.insert(&c.name, (Some(c.from.clone()), Some(c.to.clone())));
            }
        }
        for c in &settings.independent {
            if let Some((a, b)) = c.groups.iter().enumerate().find_map(|(i, a)| {
                member(a, from)
                    .then(|| {
                        c.groups
                            .iter()
                            .enumerate()
                            .find(|(j, b)| i != *j && member(b, to))
                            .map(|(_, b)| (a, b))
                    })
                    .flatten()
            }) {
                names.insert(&c.name, (Some(a.clone()), Some(b.clone())));
            }
        }
        for c in &settings.only_through {
            let target_name = renames.get(to).map_or_else(|| module_name(to), module_name);
            if !member(&c.group, from)
                && member(&c.group, to)
                && !c.modules.iter().any(|p| matches_module(p, &target_name))
            {
                names.insert(&c.name, (None, Some(c.group.clone())));
            }
        }
        for (name, (from_group, to_group)) in names {
            violations
                .entry((name.clone(), from.clone(), to.clone(), from_group, to_group))
                .or_default()
                .push(SiteRef {
                    file: edge.file.clone(),
                    line: edge.line,
                });
        }
    }
    violations
        .into_iter()
        .map(|((contract, from, to, from_group, to_group), mut sites)| {
            sites.sort();
            ContractViolation {
                entry_modules: settings
                    .only_through
                    .iter()
                    .find(|c| c.name == contract)
                    .into_iter()
                    .flat_map(|c| {
                        groups
                            .get(&name::fold(&c.group))
                            .into_iter()
                            .flatten()
                            .filter(|key| {
                                c.modules.iter().any(|p| {
                                    matches_module(
                                        p,
                                        &renames.get(*key).map_or_else(|| module_name(key), module_name),
                                    )
                                })
                            })
                    })
                    .cloned()
                    .collect(),
                from_group,
                to_group,
                contract,
                from,
                to,
                sites,
            }
        })
        .collect()
}

#[cfg(test)]
#[path = "components_graph_tests.rs"]
mod graph_tests;
