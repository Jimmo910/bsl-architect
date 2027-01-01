//! Suggest subsystems from shared name stems and close call relationships.
use crate::components::ComponentIndex;
use crate::quality_graph::{QualityGraph, connected, ratio_at_least};
pub use crate::quality_graph::{without_prefix, words};
use bsla_core::*;
use std::collections::{BTreeMap, BTreeSet};

/// Longest contiguous sequence of shared words. Use the first in a tie.
pub fn common_name(names: &[Vec<String>]) -> String {
    common_words(names).concat()
}
fn common_words(names: &[Vec<String>]) -> &[String] {
    let Some(first) = names.first() else {
        return &[];
    };
    for len in (1..=first.len()).rev() {
        for candidate in first.windows(len) {
            if names.iter().all(|words| {
                words
                    .windows(len)
                    .any(|part| part.iter().zip(candidate).all(|(a, b)| name::eq(a, b)))
            }) {
                return candidate;
            }
        }
    }
    &[]
}
fn common_callers(
    graph: &QualityGraph,
    members: &BTreeSet<String>,
    candidate: &BTreeSet<String>,
) -> BTreeSet<String> {
    let mut callers = BTreeMap::<&str, u32>::new();
    for id in members {
        for caller in graph
            .callers
            .get(id)
            .into_iter()
            .flatten()
            .filter(|c| !candidate.contains(*c))
        {
            *callers.entry(caller).or_default() += 1;
        }
    }
    callers
        .into_iter()
        .filter(|(_, n)| *n >= 2)
        .map(|(id, _)| id.to_owned())
        .collect()
}
/// Confirm a group if its largest connected part covers at least half the group or it has enough shared external
/// callers.
fn group_confirmed(
    graph: &QualityGraph,
    ids: &[String],
    candidate: &BTreeSet<String>,
    settings: &ComponentsSettings,
) -> bool {
    let members: BTreeSet<_> = ids.iter().cloned().collect();
    let size = connected(&members, &graph.links).first().map_or(0, Vec::len);
    size * 2 >= ids.len()
        || common_callers(graph, &members, candidate).len() >= settings.suggest_min_shared_callers as usize
}
/// Join words up to this length to the next word when splitting broad groups.
const JOINED_WORD_LETTERS: usize = 2;
/// Take the next folded word after skipping `at` words. Combine a one- or two-letter word with its successor if
/// present. Return `None` if no words remain.
pub(crate) fn next_word(words: &[String], at: usize) -> Option<String> {
    let word = words.get(at)?;
    match words.get(at + 1) {
        Some(following) if word.chars().count() <= JOINED_WORD_LETTERS => {
            Some(name::fold(&format!("{word}{following}")))
        }
        _ => Some(name::fold(word)),
    }
}
/// Longest common word prefix of the core and part names.
fn common_prefix(names: &[&Vec<String>]) -> Vec<String> {
    let Some(first) = names.first() else {
        return Vec::new();
    };
    let length = (0..first.len())
        .take_while(|&i| {
            names
                .iter()
                .all(|words| words.get(i).is_some_and(|w| name::eq(w, &first[i])))
        })
        .count();
    first[..length].to_vec()
}
/// Group and words in its name.
type Part = (Vec<String>, Vec<String>);
/// Split a broad `NameStem` group by the next word in each name. Recurse if there are at least two independent
/// parts. Otherwise keep the group intact.
fn split_wide(
    graph: &QualityGraph,
    group: Vec<String>,
    name: Vec<String>,
    candidate: &BTreeSet<String>,
    settings: &ComponentsSettings,
) -> Vec<Part> {
    let mut parts = BTreeMap::<String, Vec<String>>::new();
    for id in &group {
        if let Some(next) = next_word(&graph.objects[id].words, name.len()) {
            parts.entry(next).or_default().push(id.clone());
        }
    }
    let independent: Vec<_> = parts
        .into_values()
        .filter(|part| {
            part.len() >= settings.suggest_min_objects as usize
                && group_confirmed(graph, part, candidate, settings)
        })
        .collect();
    if independent.len() < 2 {
        return vec![(group, name)];
    }
    independent
        .into_iter()
        .flat_map(|part| {
            let words = common_prefix(&part.iter().map(|id| &graph.objects[id].words).collect::<Vec<_>>());
            split_wide(graph, part, words, candidate, settings)
        })
        .collect()
}
fn accepted(
    graph: &QualityGraph,
    index: &ComponentIndex,
    group: &[String],
    name: &str,
    settings: &ComponentsSettings,
) -> bool {
    if name.is_empty()
        || settings
            .ignore_suggestions
            .iter()
            .any(|n| name::eq(&name::nfc(n), &name::nfc(name)))
    {
        return false;
    }
    let mut covered = BTreeMap::<&ComponentKey, u64>::new();
    for id in group {
        for c in index.object_components(&graph.objects[id].key) {
            *covered.entry(c).or_default() += 1;
        }
    }
    !covered
        .values()
        .any(|&n| ratio_at_least(n, group.len() as u64, settings.suggest_covered_share))
}
fn suggestion(
    graph: &QualityGraph,
    index: &ComponentIndex,
    group: Vec<String>,
    name: String,
    basis: SuggestionBasis,
    caller_exclusions: Option<&BTreeSet<String>>,
) -> SubsystemSuggestion {
    let members: BTreeSet<_> = group.iter().cloned().collect();
    let mut objects: Vec<_> = group.iter().map(|id| graph.objects[id].key.clone()).collect();
    objects.sort();
    SubsystemSuggestion {
        name,
        objects,
        basis,
        shared_callers: u32::try_from(
            common_callers(graph, &members, caller_exclusions.unwrap_or(&members)).len(),
        )
        .unwrap_or(u32::MAX),
        internal_sites: graph
            .calls
            .iter()
            .filter(|((a, b), _)| members.contains(a) && members.contains(b))
            .map(|(_, n)| *n)
            .sum(),
        current: group
            .iter()
            .flat_map(|id| index.object_components(&graph.objects[id].key).iter().cloned())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect(),
    }
}
pub(crate) struct Suggestions {
    pub items: Vec<SubsystemSuggestion>,
    pub existing: BTreeMap<String, ComponentKey>,
}
pub(crate) fn generic(word: &str, settings: &ComponentsSettings) -> bool {
    settings.generic_stems.iter().any(|w| name::eq(word, w))
}
pub(crate) fn component_words(snapshot: &Snapshot, key: &ComponentKey) -> Vec<String> {
    let (project, path) = key.0.split_once(':').unwrap_or(("", &key.0));
    let prefix = snapshot
        .projects
        .iter()
        .find(|p| p.name == project)
        .and_then(|p| p.name_prefix.as_deref())
        .unwrap_or("");
    words(path.rsplit('/').next().unwrap_or(path), prefix)
}
/// Context for building suggestions.
struct Env<'a> {
    snapshot: &'a Snapshot,
    graph: &'a QualityGraph,
    index: &'a ComponentIndex,
    settings: &'a ComponentsSettings,
}
/// Results of `NameStem` grouping, including assigned objects, suggestions and hints for existing subsystems.
#[derive(Default)]
struct Named {
    assigned: BTreeSet<String>,
    result: Vec<SubsystemSuggestion>,
    existing: BTreeMap<String, ComponentKey>,
}
/// Check shared words, matching subsystem names and group eligibility after splitting a `NameStem` group.
fn place_part(env: &Env, (group, name_words): Part, candidate: &BTreeSet<String>, placed: &mut Named) {
    let Env {
        snapshot,
        graph,
        index,
        settings,
    } = *env;
    let name = name_words.concat();
    if name_words.len() == 1 && generic(&name, settings) {
        return;
    }
    let project = &graph.objects[&group[0]].project;
    let prefix = snapshot
        .projects
        .iter()
        .find(|p| &p.name == project)
        .and_then(|p| p.name_prefix.as_deref())
        .unwrap_or("");
    let same = index
        .component_keys()
        .iter()
        .filter(|c| c.0.split_once(':').is_some_and(|(p, _)| p == project))
        .find(|c| {
            c.0.rsplit('/')
                .next()
                .and_then(|n| n.rsplit(':').next())
                .is_some_and(|n| name::eq(&without_prefix(n, prefix), &name))
        });
    if let Some(component) = same {
        for id in &group {
            if index.object_components(&graph.objects[id].key).is_empty() {
                placed.existing.insert(id.clone(), component.clone());
            }
        }
    } else if accepted(graph, index, &group, &name, settings) {
        placed.assigned.extend(group.iter().cloned());
        placed.result.push(suggestion(
            graph,
            index,
            group,
            name,
            SuggestionBasis::NameStem,
            Some(candidate),
        ));
    }
}
/// Group own project objects by first word for `NameStem`. Require at least `suggest_min_objects` and consider
/// larger groups first.
fn stem_candidates(graph: &QualityGraph, settings: &ComponentsSettings) -> Vec<Vec<String>> {
    let mut stems = BTreeMap::<(String, String), Vec<String>>::new();
    for (id, o) in &graph.objects {
        if !o.own {
            continue;
        }
        if let Some(first) = o.words.first() {
            stems
                .entry((o.project.clone(), name::fold(first)))
                .or_default()
                .push(id.clone());
        }
    }
    let mut candidates: Vec<_> = stems
        .into_values()
        .filter(|g| g.len() as u64 >= u64::from(settings.suggest_min_objects))
        .collect();
    candidates.sort_by(|a, b| b.len().cmp(&a.len()).then(a.cmp(b)));
    candidates
}
/// Confirmed `NameStem` group and shared name prefix of its core. Return `None` if the core is missing, the group
/// is too small or confirmation fails.
fn stem_group(
    graph: &QualityGraph,
    candidate: &[String],
    members: &BTreeSet<String>,
    settings: &ComponentsSettings,
) -> Option<(Vec<String>, Vec<String>)> {
    let parts = connected(members, &graph.links);
    let size = parts.first().map_or(0, Vec::len);
    let callers = common_callers(graph, members, members);
    let core: BTreeSet<_> = parts
        .into_iter()
        .filter(|g| size >= 2 && g.len() == size)
        .flatten()
        .chain(
            members
                .iter()
                .filter(|id| {
                    graph
                        .callers
                        .get(*id)
                        .is_some_and(|users| !users.is_disjoint(&callers))
                })
                .cloned(),
        )
        .collect();
    if core.len() < 2 {
        return None;
    }
    let names: Vec<_> = core.iter().map(|id| &graph.objects[id].words).collect();
    let common = common_prefix(&names);
    let group: Vec<_> = candidate
        .iter()
        .filter(|id| {
            let words = &graph.objects[*id].words;
            core.contains(*id)
                || words.len() >= common.len() && words.iter().zip(&common).all(|(a, b)| name::eq(a, b))
        })
        .cloned()
        .collect();
    if group.len() < settings.suggest_min_objects as usize
        || !group_confirmed(graph, &group, members, settings)
    {
        return None;
    }
    Some((group, common))
}
/// Link remaining objects in one project by minimum site count and share of the smaller total.
fn call_links(
    graph: &QualityGraph,
    remaining: &BTreeSet<String>,
    settings: &ComponentsSettings,
) -> BTreeMap<String, BTreeSet<String>> {
    let mut links = BTreeMap::<String, BTreeSet<String>>::new();
    for ((a, b), &sites) in &graph.calls {
        if !remaining.contains(a)
            || !remaining.contains(b)
            || graph.objects[a].project != graph.objects[b].project
        {
            continue;
        }
        let denominator = graph
            .totals
            .get(a)
            .copied()
            .unwrap_or(0)
            .min(graph.totals.get(b).copied().unwrap_or(0));
        if sites >= settings.suggest_min_sites
            && ratio_at_least(u64::from(sites), denominator, settings.suggest_min_share)
        {
            links.entry(a.clone()).or_default().insert(b.clone());
            links.entry(b.clone()).or_default().insert(a.clone());
        }
    }
    links
}
/// Name a call group after its shared first word or the object with the most callers.
fn call_group_name(graph: &QualityGraph, group: &[String]) -> String {
    let firsts: Vec<_> = group
        .iter()
        .map(|id| graph.objects[id].words.first().cloned().into_iter().collect())
        .collect();
    let common = common_name(&firsts);
    if common.is_empty() {
        let mut ranked = group.to_vec();
        ranked.sort_by(|a, b| {
            graph
                .callers
                .get(b)
                .map_or(0, BTreeSet::len)
                .cmp(&graph.callers.get(a).map_or(0, BTreeSet::len))
                .then(a.cmp(b))
        });
        graph.objects[&ranked[0]].name.clone()
    } else {
        common
    }
}
/// Generate `Calls` suggestions for objects outside subsystems and unclaimed by `NameStem`.
fn call_suggestions(
    graph: &QualityGraph,
    index: &ComponentIndex,
    settings: &ComponentsSettings,
    assigned: &BTreeSet<String>,
) -> Vec<SubsystemSuggestion> {
    let remaining: BTreeSet<_> = graph
        .objects
        .iter()
        .filter(|(id, o)| o.own && !assigned.contains(*id) && index.object_components(&o.key).is_empty())
        .map(|(id, _)| id.clone())
        .collect();
    let links = call_links(graph, &remaining, settings);
    let mut result = Vec::new();
    for group in connected(&remaining, &links)
        .into_iter()
        .filter(|g| g.len() as u64 >= u64::from(settings.suggest_min_objects))
    {
        let name = call_group_name(graph, &group);
        if accepted(graph, index, &group, &name, settings) {
            result.push(suggestion(
                graph,
                index,
                group,
                name,
                SuggestionBasis::Calls,
                None,
            ));
        }
    }
    result
}
pub(crate) fn build(
    snapshot: &Snapshot,
    graph: &QualityGraph,
    index: &ComponentIndex,
    settings: &ComponentsSettings,
) -> Suggestions {
    let env = Env {
        snapshot,
        graph,
        index,
        settings,
    };
    let mut placed = Named::default();
    for candidate in stem_candidates(graph, settings) {
        let members: BTreeSet<_> = candidate.iter().cloned().collect();
        let Some((group, common)) = stem_group(graph, &candidate, &members, settings) else {
            continue;
        };
        for part in split_wide(graph, group, common, &members, settings) {
            place_part(&env, part, &members, &mut placed);
        }
    }
    let Named {
        assigned,
        mut result,
        existing,
    } = placed;
    result.extend(call_suggestions(graph, index, settings, &assigned));
    result.sort_by(|a, b| {
        b.objects
            .len()
            .cmp(&a.objects.len())
            .then(a.name.cmp(&b.name))
            .then(a.objects.cmp(&b.objects))
    });
    Suggestions {
        items: result,
        existing,
    }
}
