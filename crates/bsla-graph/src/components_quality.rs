//! Cohesion, ratios and object placement using membership from ComponentIndex.
use crate::components::ComponentIndex;
pub use crate::quality_graph::ratio_at_least;
use crate::quality_graph::{QualityGraph, canonical, connected, object_key, saturating_u32};
use bsla_core::*;
use std::collections::{BTreeMap, BTreeSet};

#[cfg(test)]
thread_local! {
    static EXPORT_EDGE_VISITS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub(crate) fn fraction(n: u64, d: u64) -> f64 {
    if d == 0 {
        return 0.0;
    }
    let scaled = u128::from(n) * 10000;
    let d = u128::from(d);
    (scaled / d + u128::from(2 * (scaled % d) >= d)) as f64 / 10000.0
}
/// Match head subsystems to base subsystems using the shared function.
pub fn match_components(base: &Snapshot, head: &Snapshot) -> BTreeMap<ComponentKey, ComponentKey> {
    component_match::matching(base, head)
        .into_iter()
        .map(|(before, after)| (after, before))
        .collect()
}
fn data_users(graph: &QualityGraph) -> BTreeMap<&str, BTreeSet<&str>> {
    let mut users = BTreeMap::<&str, BTreeSet<&str>>::new();
    for (id, o) in &graph.objects {
        for data in &o.data {
            users.entry(data).or_default().insert(id);
        }
    }
    users
}
fn cohesion_groups(
    graph: &QualityGraph,
    users: &BTreeMap<&str, BTreeSet<&str>>,
    members: &BTreeSet<String>,
    settings: &ComponentsSettings,
) -> Vec<Vec<String>> {
    let mut links: BTreeMap<_, _> = members
        .iter()
        .filter_map(|id| {
            graph.links.get(id).map(|adjacent| {
                (
                    id.clone(),
                    adjacent.intersection(members).cloned().collect::<BTreeSet<_>>(),
                )
            })
        })
        .collect();
    let list: Vec<_> = members.iter().collect();
    for (i, a) in list.iter().enumerate() {
        for b in &list[i + 1..] {
            let x = &graph.objects[*a];
            let y = &graph.objects[*b];
            let family = x.project == y.project && !x.families.is_disjoint(&y.families);
            let data = x
                .data
                .intersection(&y.data)
                .any(|d| users[d.as_str()].len() as u64 <= u64::from(settings.shared_data_max_users));
            if family || data {
                links.entry((*a).clone()).or_default().insert((*b).clone());
                links.entry((*b).clone()).or_default().insert((*a).clone());
            }
        }
    }
    let mut groups: Vec<Vec<String>> = connected(members, &links)
        .into_iter()
        .map(|g| g.iter().map(|id| graph.objects[id].key.clone()).collect())
        .collect();
    for group in &mut groups {
        group.sort();
    }
    groups.sort_by(|a, b| b.len().cmp(&a.len()).then(a.cmp(b)));
    groups
}
/// Direct subsystem members, including those of base containers. Use ComponentIndex without adding descendants or
/// objects lacking modules.
pub fn direct_groups(
    snapshot: &Snapshot,
    keys: &BTreeSet<ComponentKey>,
    settings: &ComponentsSettings,
) -> BTreeMap<ComponentKey, Vec<Vec<String>>> {
    if keys.is_empty() {
        return BTreeMap::new();
    }
    let index = ComponentIndex::new(snapshot);
    let graph = QualityGraph::new(snapshot);
    let users = data_users(&graph);
    keys.iter()
        .map(|key| {
            let members = graph
                .objects
                .iter()
                .filter(|(_, o)| {
                    index.object_components(&o.key).contains(key)
                        || index.object_containers(&o.key).contains(key)
                })
                .map(|(id, _)| id.clone())
                .collect();
            (key.clone(), cohesion_groups(&graph, &users, &members, settings))
        })
        .collect()
}
/// Build the full quality section using the same placement index and existing component graph.
pub fn report(snapshot: &Snapshot, settings: &Settings) -> ComponentsReport {
    let mut report = crate::components::report_with_settings(snapshot, &settings.architecture);
    enrich(&mut report, snapshot, &settings.components);
    report
}
/// Map graph object IDs to direct leaf subsystems.
type Memberships = BTreeMap<String, Vec<ComponentKey>>;
/// Map each object and subsystem to call sites between that object and members of the subsystem in the same
/// project.
type Affinities = BTreeMap<String, BTreeMap<ComponentKey, u64>>;
/// Suggestion and within-group call site count by object ID.
type SuggestedObjects<'a> = BTreeMap<String, (&'a SubsystemSuggestion, u32)>;

/// Share data from one `enrich` pass across subsystem metrics, containers and suggestions.
struct Context<'a> {
    graph: &'a QualityGraph,
    memberships: Memberships,
    own_modules: u64,
    settings: &'a ComponentsSettings,
}

pub fn enrich(report: &mut ComponentsReport, snapshot: &Snapshot, settings: &ComponentsSettings) {
    let index = ComponentIndex::new(snapshot);
    let graph = QualityGraph::new(snapshot);
    let context = Context {
        graph: &graph,
        memberships: graph
            .objects
            .iter()
            .map(|(id, o)| (id.clone(), index.object_components(&o.key).to_vec()))
            .collect(),
        own_modules: u64::from(report.coverage.modules),
        settings,
    };
    let users = data_users(&graph);
    let export_users = export_users(snapshot, &index);
    for c in &mut report.components {
        context.fill_component(c, &users, &export_users);
    }
    report.containers = context.containers(&report.placements, &index);
    let built = crate::suggestions::build(snapshot, &graph, &index, settings);
    report.suggestions = built.items;
    let suggested = suggested_objects(&report.suggestions, &graph);
    let hints = Hints {
        context: &context,
        snapshot,
        affinities: affinities(&graph, &context.memberships),
        site_totals: project_sites(&graph),
        suggested,
        existing: built.existing,
    };
    report.unplaced = report
        .placements
        .iter()
        .filter(|p| p.placement != Placement::Placed && !exempt(&p.object, settings))
        .map(|p| UnplacedObject {
            object: p.object.clone(),
            placement: p.placement.clone(),
            hint: hints.hint(&canonical(&p.object)),
        })
        .collect();
}

impl Context<'_> {
    /// Groups, share and flags for a mixed or catch-all subsystem.
    fn fill_component(
        &self,
        c: &mut ComponentMetrics,
        users: &BTreeMap<&str, BTreeSet<&str>>,
        export_users: &BTreeMap<String, BTreeMap<ComponentKey, u32>>,
    ) {
        let (graph, settings, own_modules) = (self.graph, self.settings, self.own_modules);
        let members: BTreeSet<_> = graph
            .objects
            .iter()
            .filter(|(id, _)| self.memberships[*id].contains(&c.key))
            .map(|(id, _)| id.clone())
            .collect();
        c.groups = cohesion_groups(graph, users, &members, settings);
        c.group_users = group_users(export_users, &c.key, &c.groups);
        let modules = members
            .iter()
            .map(|id| u64::from(graph.objects[id].modules))
            .sum();
        c.share = fraction(modules, own_modules);
        let eligible = eligible(&c.key, members.len(), settings);
        c.mixed = eligible
            && c.groups
                .iter()
                .filter(|g| g.len() as u64 >= u64::from(settings.min_group))
                .count()
                >= 2;
        c.dump = eligible && ratio_at_least(modules, own_modules, settings.dump_share);
    }

    /// Include objects found only in parent containers and empty base containers.
    fn containers(&self, placements: &[ObjectPlacement], index: &ComponentIndex) -> Vec<ContainerInfo> {
        let (graph, settings, own_modules) = (self.graph, self.settings, self.own_modules);
        let mut containers = BTreeMap::<ComponentKey, Vec<String>>::new();
        for p in placements {
            if p.placement == Placement::ContainerOnly {
                for key in index.object_containers(&p.object) {
                    containers.entry(key.clone()).or_default().push(p.object.clone());
                }
            }
        }
        // Keep empty containers in the report by retrieving their keys from the same index.
        for key in &index.container_keys {
            containers.entry(key.clone()).or_default();
        }
        containers
            .into_iter()
            .map(|(key, mut direct_objects)| {
                direct_objects.sort();
                direct_objects.dedup();
                let modules = direct_objects
                    .iter()
                    .filter_map(|o| graph.objects.get(&canonical(o)))
                    .map(|o| u64::from(o.modules))
                    .sum();
                ContainerInfo {
                    key,
                    direct_objects,
                    share: fraction(modules, own_modules),
                    dump: ratio_at_least(modules, own_modules, settings.dump_share),
                }
            })
            .collect()
    }
}

/// Group call sites within a project by object and counterpart subsystem.
fn affinities(graph: &QualityGraph, memberships: &Memberships) -> Affinities {
    let mut affinities = Affinities::new();
    for ((a, b), sites) in &graph.calls {
        for c in &memberships[b] {
            if a.split_once(':').map(|(p, _)| p) != c.0.split_once(':').map(|(p, _)| p) {
                continue;
            }
            *affinities
                .entry(a.clone())
                .or_default()
                .entry(c.clone())
                .or_default() += u64::from(*sites);
        }
        for c in &memberships[a] {
            if b.split_once(':').map(|(p, _)| p) != c.0.split_once(':').map(|(p, _)| p) {
                continue;
            }
            *affinities
                .entry(b.clone())
                .or_default()
                .entry(c.clone())
                .or_default() += u64::from(*sites);
        }
    }
    affinities
}

/// Map object IDs to suggestions and call sites within the suggested group.
fn suggested_objects<'a>(
    suggestions: &'a [SubsystemSuggestion],
    graph: &QualityGraph,
) -> SuggestedObjects<'a> {
    let mut by_object = SuggestedObjects::new();
    for suggestion in suggestions {
        let members: BTreeSet<_> = suggestion.objects.iter().map(|o| canonical(o)).collect();
        let mut sites = BTreeMap::<&str, u64>::new();
        for ((a, b), count) in &graph.calls {
            if members.contains(a) && members.contains(b) {
                *sites.entry(a).or_default() += u64::from(*count);
                *sites.entry(b).or_default() += u64::from(*count);
            }
        }
        for object in members {
            let count = sites.get(object.as_str()).copied().unwrap_or(0);
            by_object.insert(object, (suggestion, saturating_u32(count)));
        }
    }
    by_object
}

/// Inputs for placing an object outside all subsystems.
struct Hints<'a> {
    context: &'a Context<'a>,
    snapshot: &'a Snapshot,
    affinities: Affinities,
    site_totals: BTreeMap<&'a str, u64>,
    suggested: SuggestedObjects<'a>,
    existing: BTreeMap<String, ComponentKey>,
}

impl Hints<'_> {
    /// Prefer a proposed subsystem, then an existing namesake, then an existing subsystem by call site count.
    fn hint(&self, id: &str) -> Option<PlacementHint> {
        if let Some((s, sites)) = self.suggested.get(id) {
            Some(PlacementHint {
                target: s.name.clone(),
                kind: PlacementHintKind::Suggested,
                sites: *sites,
                basis: HintBasis::Group,
            })
        } else if let Some(component) = self.existing.get(id) {
            Some(PlacementHint {
                target: component.0.clone(),
                kind: PlacementHintKind::Existing,
                basis: HintBasis::Name,
                sites: saturating_u32(
                    self.affinities
                        .get(id)
                        .and_then(|scores| scores.get(component))
                        .copied()
                        .unwrap_or(0),
                ),
            })
        } else {
            self.by_affinity(id)
        }
    }

    /// Choose the existing subsystem with a clear lead in call sites and either a name match or mutual calls.
    fn by_affinity(&self, id: &str) -> Option<PlacementHint> {
        let settings = self.context.settings;
        let scores = self.affinities.get(id).cloned().unwrap_or_default();
        let mut scores: Vec<_> = scores.into_iter().collect();
        scores.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        scores
            .first()
            .filter(|(_, score)| {
                *score >= u64::from(settings.hint_min_sites)
                    && *score > 0
                    && scores
                        .get(1)
                        .is_none_or(|(_, next)| *score >= 2 * *next && score != next)
            })
            .and_then(|(c, score)| {
                let named = self.named_after(id, c);
                let mutual = self.mutual_with(id, c, *score);
                (named || mutual).then(|| PlacementHint {
                    target: c.0.clone(),
                    kind: PlacementHintKind::Existing,
                    basis: if named { HintBasis::Name } else { HintBasis::Mutual },
                    sites: saturating_u32(*score),
                })
            })
    }

    /// The subsystem name includes a distinctive word from the object name.
    fn named_after(&self, id: &str, component: &ComponentKey) -> bool {
        let settings = self.context.settings;
        crate::suggestions::component_words(self.snapshot, component)
            .iter()
            .any(|word| {
                !crate::suggestions::generic(word, settings)
                    && self.context.graph.objects[id]
                        .words
                        .iter()
                        .any(|w| name::eq(w, word))
            })
    }

    /// Calls in each direction meet the threshold and the subsystem accounts for at least half the sites.
    fn mutual_with(&self, id: &str, component: &ComponentKey, score: u64) -> bool {
        let (graph, memberships, settings) = (
            self.context.graph,
            &self.context.memberships,
            self.context.settings,
        );
        let outgoing: u64 = graph
            .directed
            .iter()
            .filter(|((a, b), _)| a == id && memberships[b].contains(component))
            .map(|(_, n)| n)
            .sum();
        let incoming: u64 = graph
            .directed
            .iter()
            .filter(|((a, b), _)| b == id && memberships[a].contains(component))
            .map(|(_, n)| n)
            .sum();
        outgoing >= u64::from(settings.hint_min_sites.max(1))
            && incoming >= u64::from(settings.hint_min_sites.max(1))
            && 2 * score >= self.site_totals.get(id).copied().unwrap_or(0)
    }
}
/// For the `Mutual` share denominator, count sites in both directions with other own or adopted objects in the
/// same project.
fn project_sites(graph: &QualityGraph) -> BTreeMap<&str, u64> {
    let mut sites = BTreeMap::<&str, u64>::new();
    for ((a, b), &count) in &graph.calls {
        if graph.objects[a].project == graph.objects[b].project {
            *sites.entry(a).or_default() += u64::from(count);
            *sites.entry(b).or_default() += u64::from(count);
        }
    }
    sites
}
// Map target objects to caller components and site counts in one edge pass.
fn export_users(
    snapshot: &Snapshot,
    index: &ComponentIndex,
) -> BTreeMap<String, BTreeMap<ComponentKey, u32>> {
    let working: BTreeMap<_, _> = snapshot
        .modules
        .iter()
        .filter(|m| m.role == ProjectRole::Production)
        .map(|m| (&m.key, m))
        .collect();
    let exports: BTreeSet<_> = working
        .values()
        .flat_map(|m| {
            m.methods
                .iter()
                .filter(|method| method.export)
                .map(|method| (&m.key, name::fold(&method.name)))
        })
        .collect();
    let mut users = BTreeMap::<String, BTreeMap<ComponentKey, u32>>::new();
    for edge in &snapshot.edges {
        #[cfg(test)]
        EXPORT_EDGE_VISITS.with(|visits| visits.set(visits.get() + 1));
        let (Some(from), Target::Internal { module: to, method }) = (&edge.from_module, &edge.to) else {
            continue;
        };
        if edge.kind != EdgeKind::Call
            || !working.contains_key(from)
            || !exports.contains(&(to, name::fold(method)))
        {
            continue;
        }
        for user in index.object_components(&object_key(from)) {
            *users
                .entry(canonical(&object_key(to)))
                .or_default()
                .entry(user.clone())
                .or_default() += 1;
        }
    }
    users
}
fn group_users(
    export_users: &BTreeMap<String, BTreeMap<ComponentKey, u32>>,
    component: &ComponentKey,
    groups: &[Vec<String>],
) -> Vec<Vec<GroupUser>> {
    groups
        .iter()
        .map(|group| {
            let mut counts = BTreeMap::<ComponentKey, u32>::new();
            for object in group {
                for (user, sites) in export_users.get(&canonical(object)).into_iter().flatten() {
                    if user != component {
                        *counts.entry(user.clone()).or_default() += sites;
                    }
                }
            }
            let mut users: Vec<_> = counts
                .into_iter()
                .map(|(component, sites)| GroupUser { component, sites })
                .collect();
            users.sort_by(|a, b| b.sites.cmp(&a.sites).then(a.component.cmp(&b.component)));
            users
        })
        .collect()
}
pub fn eligible(key: &ComponentKey, objects: usize, settings: &ComponentsSettings) -> bool {
    objects as u64 >= u64::from(settings.min_objects)
        && !settings.interface_only.iter().any(|p| {
            mask::Mask::new(&name::nfc(p)).matches(&name::nfc(
                key.0.split_once(':').map_or(key.0.as_str(), |(_, p)| p),
            ))
        })
}
pub fn exempt(object: &str, settings: &ComponentsSettings) -> bool {
    let owner = object.split_once(':').map_or(object, |(_, o)| o);
    let short = owner.split_once('.').map_or(owner, |(_, n)| n);
    settings.exempt.iter().any(|p| {
        let mask = mask::Mask::new(&name::nfc(p));
        mask.matches(&name::nfc(object)) || mask.matches(&name::nfc(owner)) || mask.matches(&name::nfc(short))
    })
}
#[cfg(test)]
mod tests;
