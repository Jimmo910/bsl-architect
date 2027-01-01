//! New unrelated parts, suggestions and missing placements.
use super::objects::{identity, object_key, renamed_objects};
use super::*;
use bsla_graph::{
    components::ComponentIndex,
    components_quality::{direct_groups, eligible, exempt, match_components, ratio_at_least},
};

use bsla_core::boundaries::{short_list, short_list_separated};

/// Sort object labels using `name::fold`.
fn object_labels<'a>(objects: impl IntoIterator<Item = &'a String>, out: &Findings<'_>) -> Vec<String> {
    let mut labels: Vec<_> = objects.into_iter().map(|o| out.labels.object(o)).collect();
    labels.sort_by(|a, b| name::fold(a).cmp(&name::fold(b)).then_with(|| a.cmp(b)));
    labels.iter().map(|label| inline_code(label)).collect()
}

fn previous_object(object: &str, renames: &BTreeMap<String, String>) -> String {
    let id = identity(object);
    renames.get(&id).cloned().unwrap_or(id)
}
fn added_objects(input: &RuleInput<'_>, renames: &BTreeMap<String, String>) -> BTreeSet<String> {
    let Some((base, _)) = input.base else {
        return BTreeSet::new();
    };
    let before: BTreeSet<_> = base
        .object_belongings
        .keys()
        .map(|object| identity(object))
        .collect();
    // Adding a second module to an existing object does not create an object.
    input
        .head_metrics
        .components
        .placements
        .iter()
        .filter(|p| !before.contains(&previous_object(&p.object, renames)))
        .map(|p| identity(&p.object))
        .collect()
}
/// Limits on object names per part, parts and users per part.
#[derive(Clone, Copy)]
struct PartLimits {
    names: usize,
    parts: usize,
    users: usize,
}
/// Format subsystem parts together. With component graph `edges`,
/// include user shares of the interface and name the unit once.
/// Without edges, show only user names.
fn part_text(
    component: &ComponentMetrics,
    min_group: u32,
    head: &Snapshot,
    out: &Findings<'_>,
    limits: PartLimits,
    edges: Option<&[ComponentEdge]>,
) -> String {
    let PartLimits {
        names: names_limit,
        parts: parts_limit,
        users: users_limit,
    } = limits;
    let mut shares = edges.map(UserShares::new);
    let parts = component
        .groups
        .iter()
        .enumerate()
        .map(|(i, g)| {
            // Always keep at least one available part name.
            let names = short_list(&object_labels(g, out), names_limit.max(1));
            let words = g
                .iter()
                .map(|o| {
                    let prefix = o
                        .split_once(':')
                        .and_then(|(project, _)| head.projects.iter().find(|p| p.name == project))
                        .and_then(|p| p.name_prefix.as_deref())
                        .unwrap_or("");
                    bsla_graph::suggestions::words(
                        o.split_once(':')
                            .map_or(o.as_str(), |(_, o)| o)
                            .split_once('.')
                            .map_or(o.as_str(), |(_, n)| n),
                        prefix,
                    )
                })
                .collect::<Vec<_>>();
            let stem = bsla_graph::suggestions::common_name(&words);
            let stem = if names_limit == 0 || g.len() < 2 || stem.is_empty() {
                String::new()
            } else {
                format!(", common stem {}", inline_code(&stem))
            };
            format!(
                "{} {} ({names}{stem}){}",
                g.len(),
                counted_word(g.len(), ["object", "objects"]),
                component.users_text(i, min_group, &out.labels, users_limit, shares.as_mut())
            )
        })
        .collect::<Vec<_>>();
    // Separate parts with semicolons and always name at least one.
    short_list_separated(&parts, parts_limit.max(1), "; ")
}
/// All inputs to a finding about unrelated parts except list limits.
struct CohesionText<'a> {
    component: &'a ComponentMetrics,
    min_group: u32,
    head: &'a Snapshot,
    reason: &'a str,
    /// Added objects in display order.
    added_order: Vec<&'a str>,
    separation: &'a str,
    advice: &'a str,
}
/// Keep the finding within 600 characters.
///
/// Keep parts and users while shortening the names listed within them.
/// Retain an added object name even when shortening other lists.
/// Drop each share with its user name. Restart without shares only
/// when all minimum list limits still exceed the budget.
fn cohesion_message(text: &CohesionText<'_>, edges: &[ComponentEdge], out: &Findings<'_>) -> String {
    let CohesionText {
        component,
        min_group,
        head,
        reason,
        added_order,
        separation,
        advice,
    } = text;
    let mut message = String::new();
    'budget: for edges in [Some(edges), None] {
        for added_limit in (1..=3).rev() {
            let added_names = if added_order.is_empty() {
                String::new()
            } else {
                let names = added_order
                    .iter()
                    .map(|o| inline_code(&out.labels.object(o)))
                    .collect::<Vec<_>>();
                format!(" Added: {}.", short_list(&names, added_limit))
            };
            for parts_limit in (1..=component.groups.len().clamp(1, 5)).rev() {
                for users_limit in (0..=3).rev() {
                    for names_limit in (0..=3).rev() {
                        let limits = PartLimits {
                            names: names_limit,
                            parts: parts_limit,
                            users: users_limit,
                        };
                        let parts = part_text(component, *min_group, head, out, limits, edges);
                        message = format!(
                            "Subsystem {}: {reason}.{added_names} Parts: {parts}.{separation} Action: {advice}",
                            inline_code(&out.labels.component(&component.key))
                        );
                        if message.chars().count() <= bsla_core::boundaries::FINDING_TEXT_LIMIT {
                            break 'budget;
                        }
                    }
                }
            }
        }
    }
    message
}
pub(super) fn evaluate(input: &RuleInput<'_>, out: &mut Findings<'_>) {
    let (Some((base, bm)), Some(diff)) = (input.base, input.diff) else {
        return;
    };
    let current = &input.head_metrics.components;
    let old = &bm.components;
    let settings = &input.settings.components;
    let head_index = ComponentIndex::new(input.head);
    let base_index = ComponentIndex::new(base);
    let matching = match_components(base, input.head);
    let renames = renamed_objects(base, input.head, diff);
    let added = added_objects(input, &renames);
    if out.enabled("subsystem-cohesion") {
        let previous_containers = matching
            .values()
            .filter(|key| base_index.container_keys.contains(*key))
            .cloned()
            .collect();
        let container_groups = direct_groups(base, &previous_containers, settings);
        for component in &current.components {
            if !eligible(&component.key, component.objects as usize, settings) {
                continue;
            }
            let previous_key = matching.get(&component.key);
            let before = previous_key.and_then(|key| {
                old.components
                    .iter()
                    .find(|c| &c.key == key)
                    .map(|c| &c.groups)
                    .or_else(|| container_groups.get(key))
            });
            let objects: Vec<_> = component.groups.iter().flatten().collect();
            let new_members: Vec<_> = objects
                .iter()
                .filter(|object| {
                    previous_key.is_none_or(|key| {
                        let previous = previous_object(object, &renames);
                        !base_index.object_components(&previous).contains(key)
                            && !base_index.object_containers(&previous).contains(key)
                    })
                })
                .collect();
            let large = |groups: &[Vec<String>]| {
                groups
                    .iter()
                    .filter(|g| g.len() as u64 >= u64::from(settings.min_group))
                    .count()
            };
            let detached_objects: Vec<_> = new_members
                .iter()
                .filter(|p| {
                    component
                        .groups
                        .iter()
                        .any(|g| g.len() == 1 && identity(&g[0]) == identity(p))
                        && component.objects.saturating_sub(1) >= settings.min_objects.saturating_sub(1)
                        && ratio_at_least(
                            component.groups.first().map_or(0, Vec::len) as u64,
                            u64::from(component.objects.saturating_sub(1)),
                            settings.cohesive_share,
                        )
                })
                .map(|p| p.as_str())
                .collect();
            let detached = !detached_objects.is_empty();
            let worsened = before.is_some_and(|groups| {
                large(&component.groups) > large(groups) && component.groups.len() > groups.len()
            });
            let new_mixed = previous_key.is_none() && component.mixed;
            let dump = component.dump && !new_members.is_empty();
            if detached || worsened || new_mixed || dump {
                let reason = if dump {
                    "objects added to a subsystem with a high module share"
                } else {
                    "subsystem gained unrelated parts"
                };
                let affected: BTreeSet<_> = if dump {
                    new_members.iter().map(|o| identity(o)).collect()
                } else if detached {
                    detached_objects.iter().map(|o| identity(o)).collect()
                } else {
                    component
                        .groups
                        .iter()
                        .filter(|group| {
                            before.is_none_or(|groups| {
                                groups.iter().any(|old_group| {
                                    let old_members: BTreeSet<_> =
                                        old_group.iter().map(|o| identity(o)).collect();
                                    let intersects = |g: &Vec<String>| {
                                        g.iter()
                                            .any(|o| old_members.contains(&previous_object(o, &renames)))
                                    };
                                    intersects(group)
                                        && component.groups.iter().filter(|g| intersects(g)).count() > 1
                                })
                            })
                        })
                        .flatten()
                        .map(|o| identity(o))
                        .chain(new_members.iter().map(|o| identity(o)))
                        .collect()
                };
                let suggestion = current
                    .suggestions
                    .iter()
                    .filter_map(|s| {
                        let overlap = s
                            .objects
                            .iter()
                            .filter(|o| affected.contains(&identity(o)))
                            .count();
                        (overlap > 0).then_some((s, overlap))
                    })
                    .max_by(|(a, x), (b, y)| x.cmp(y).then_with(|| b.component_key().cmp(&a.component_key())))
                    .map(|(s, _)| s);
                let advice = if dump {
                    "assign objects to child subsystems.".into()
                } else if let Some(s) = suggestion {
                    format!(
                        "move the related part into suggested subsystem {} and check for unrelated objects.",
                        inline_code(&out.labels.component(&s.component_key()))
                    )
                } else {
                    "move the related part to a separate subsystem or remove the unrelated object.".into()
                };
                let separation = if component.separate_users(settings.min_group) {
                    " Different subsystems use different parts. Consider separating them."
                } else {
                    ""
                };
                let mut added_order: Vec<_> = new_members.iter().map(|o| o.as_str()).collect();
                added_order.sort_by_key(|o| {
                    let label = out.labels.object(o);
                    (!affected.contains(&identity(o)), name::fold(&label), label)
                });
                let message = cohesion_message(
                    &CohesionText {
                        component,
                        min_group: settings.min_group,
                        head: input.head,
                        reason,
                        added_order,
                        separation,
                        advice: &advice,
                    },
                    &current.edges,
                    out,
                );
                out.push(Finding {
                    rule: "subsystem-cohesion".into(),
                    title: reason.into(),
                    message,
                    // The message includes the action. Separate advice would duplicate it.
                    advice: None,
                    value: Some(component.groups.len() as i64),
                    base_value: before.map(|groups| groups.len() as i64),
                    ..Default::default()
                });
            }
        }
    }
    if out.enabled("subsystem-suggestion") {
        for suggestion in &current.suggestions {
            let existed = old
                .suggestions
                .iter()
                .any(|s| identity(&s.component_key().0) == identity(&suggestion.component_key().0));
            if !existed || suggestion.objects.iter().any(|o| added.contains(&identity(o))) {
                let names = object_labels(&suggestion.objects, out);
                let message = format!(
                    "Suggested subsystem {}: {} {} ({}), shared callers {}, internal call sites {}.",
                    inline_code(&out.labels.component(&suggestion.component_key())),
                    suggestion.objects.len(),
                    counted_word(suggestion.objects.len(), ["object", "objects"]),
                    short_list(&names, 3),
                    suggestion.shared_callers,
                    suggestion.internal_sites,
                );
                out.push(Finding {
                    rule: "subsystem-suggestion".into(),
                    title: "new subsystem suggested".into(),
                    message,
                    advice: Some("check the suggested group and create a functional subsystem.".into()),
                    ..Default::default()
                });
            }
        }
    }
    if out.enabled("no-subsystem") {
        for object in &current.unplaced {
            if !added.contains(&identity(&object.object)) {
                continue;
            }
            let project = object.object.split_once(':').map_or("", |(p, _)| p);
            let has_subsystems = head_index
                .component_keys()
                .iter()
                .chain(&head_index.container_keys)
                .any(|key| key.0.split_once(':').is_some_and(|(p, _)| p == project));
            let violation = has_subsystems
                && (matches!(object.placement, Placement::None | Placement::AdoptedOnly)
                    || object.placement == Placement::ContainerOnly && !settings.container_is_placement);
            if !violation {
                continue;
            }
            let placement = if object.placement == Placement::ContainerOnly {
                container_only_text(head_index.object_containers(&object.object), &out.labels, 1)
            } else {
                "is outside all subsystems".into()
            };
            out.push(Finding {
                rule: "no-subsystem".into(),
                module: input
                    .head
                    .modules
                    .iter()
                    .filter(|m| identity(&object_key(&m.key)) == identity(&object.object))
                    .min_by_key(|m| &m.key)
                    .map(|m| m.key.clone()),
                title: "new object without a functional subsystem".into(),
                message: format!(
                    "New object {} {placement}.{}",
                    inline_code(&out.labels.object(&object.object)),
                    object.hint.as_ref().map_or_else(
                        || " No clear candidate. Choose a subsystem based on the purpose of the object."
                            .into(),
                        |h| format!(" Hint: {}.", h.text(project, &out.labels))
                    )
                ),
                advice: Some("add the object to a suitable functional subsystem.".into()),
                ..Default::default()
            });
        }
    }
    out.check(
        input,
        "subsystem-cohesion",
        "No new unrelated parts in subsystems.",
        &["subsystem-cohesion"],
        !current.components.is_empty(),
    );
    let has_new = added.iter().any(|o| {
        !exempt(o, settings)
            && head_index
                .component_keys()
                .iter()
                .chain(&head_index.container_keys)
                .any(|key| {
                    key.0
                        .split_once(':')
                        .is_some_and(|(p, _)| o.starts_with(&format!("{p}:")))
                })
    });
    out.check(
        input,
        "no-subsystem",
        "New objects belong to subsystems.",
        &["no-subsystem"],
        has_new,
    );
}

#[cfg(test)]
pub(crate) fn seed_subsystem_test_input(rule: &str, head: &mut Snapshot, graph: &mut GraphMetrics) {
    let object = object_key(&head.modules[0].key);
    match rule {
        "subsystem-cohesion" => graph.components.components.push(ComponentMetrics {
            key: ComponentKey::new("Рабочий", "А"),
            objects: 4,
            mixed: true,
            groups: vec![
                vec![object.clone(), "Рабочий:CommonModule.Второй".into()],
                vec![
                    "Рабочий:CommonModule.Третий".into(),
                    "Рабочий:CommonModule.Четвёртый".into(),
                ],
            ],
            ..Default::default()
        }),
        "subsystem-suggestion" => graph.components.suggestions.push(SubsystemSuggestion {
            name: "Новая".into(),
            objects: vec![object],
            ..Default::default()
        }),
        "no-subsystem" => {
            head.projects.push(Project {
                name: "Рабочий".into(),
                ..Default::default()
            });
            head.subsystems.push(Subsystem {
                project: "Рабочий".into(),
                path: "А".into(),
                ..Default::default()
            });
            graph.components.placements.push(ObjectPlacement {
                object: object.clone(),
                ..Default::default()
            });
            graph.components.unplaced.push(UnplacedObject {
                object,
                placement: Placement::None,
                ..Default::default()
            });
        }
        _ => {}
    }
}

#[cfg(test)]
mod share_tests;
#[cfg(test)]
mod tests;
