//! Group new objects without subsystems by placement and hint.
use bsla_core::boundaries::short_list;
use bsla_core::label::{LabelContext, inline_code};
use bsla_core::{
    ComponentKey, ComponentsReport, Finding, HintBasis, Level, Placement, PlacementHintKind, Report,
    UnplacedObject, name,
};
use std::collections::BTreeMap;

type Hint = (String, PlacementHintKind, HintBasis);
type GroupKey = (Level, Placement, Vec<ComponentKey>, Option<Hint>);
type Member<'a> = (Finding, &'a UnplacedObject);

// Read placement and hints from the report. Ignore site counts for grouping.
pub(super) fn group_unplaced(report: &Report, labels: &LabelContext, findings: Vec<Finding>) -> Vec<Finding> {
    let quality = &report.head_metrics.components;
    let mut groups: BTreeMap<GroupKey, Vec<Member<'_>>> = BTreeMap::new();
    let mut result = Vec::new();
    // Look up objects by project and owner because labels can collide.
    let unplaced_object = |finding: &Finding| {
        (finding.rule == "no-subsystem")
            .then(|| {
                finding.module.as_ref().and_then(|key| {
                    let object = format!("{}:{}", key.project(), key.owner());
                    quality.unplaced.iter().find(|o| o.object == object)
                })
            })
            .flatten()
    };
    for finding in findings {
        let Some(object) = unplaced_object(&finding) else {
            result.push(finding);
            continue;
        };
        groups
            .entry((
                finding.level.clone(),
                object.placement.clone(),
                containers_of(quality, object),
                hint_of(object),
            ))
            .or_default()
            .push((finding, object));
    }
    for ((_, placement, containers, _), members) in groups {
        if members.len() < 2 {
            result.extend(members.into_iter().map(|(f, _)| f));
            continue;
        }
        result.push(merged_group(labels, &placement, &containers, members));
    }
    result
}

fn containers_of(quality: &ComponentsReport, object: &UnplacedObject) -> Vec<ComponentKey> {
    quality
        .placements
        .iter()
        .find(|p| p.object == object.object)
        .map(|p| p.containers.clone())
        .unwrap_or_default()
}

fn project_of(object: &UnplacedObject) -> &str {
    object.object.split_once(':').map_or("", |(p, _)| p)
}

fn hint_of(object: &UnplacedObject) -> Option<Hint> {
    object.hint.as_ref().map(|h| {
        let target = if h.kind == PlacementHintKind::Suggested {
            ComponentKey::new(project_of(object), &h.target).0
        } else {
            h.target.clone()
        };
        (target, h.kind.clone(), h.basis)
    })
}

fn merged_group(
    labels: &LabelContext,
    placement: &Placement,
    containers: &[ComponentKey],
    mut members: Vec<Member<'_>>,
) -> Finding {
    members.sort_by_key(|(_, o)| (name::fold(&labels.object(&o.object)), o.object.clone()));
    let labels_list = members
        .iter()
        .map(|(_, o)| inline_code(&labels.object(&o.object)))
        .collect::<Vec<_>>();
    // Keep at least one available object name.
    let names = |limit: usize| short_list(&labels_list, limit.max(1));
    let placement_text = |limit| {
        if *placement == Placement::ContainerOnly {
            bsla_core::container_only_text_limited(containers, labels, members.len(), limit)
        } else {
            "are outside all subsystems".into()
        }
    };
    let object = members[0].1;
    let hint = object.hint.as_ref().map_or_else(
        || "No clear candidate. Choose a subsystem based on the purpose of the object".into(),
        |h| format!("Hint: {}", h.text(project_of(object), labels)),
    );
    let mut item = members[0].0.clone();
    for names_limit in (1..=3).rev() {
        for containers_limit in (1..=3).rev() {
            item.message = format!(
                "New objects ({}): {} {}. {hint}.",
                members.len(),
                names(names_limit),
                placement_text(containers_limit)
            );
            if item.message.chars().count() <= bsla_core::boundaries::FINDING_TEXT_LIMIT {
                break;
            }
        }
        if item.message.chars().count() <= bsla_core::boundaries::FINDING_TEXT_LIMIT {
            break;
        }
    }
    item.sites = members
        .iter()
        .flat_map(|(f, _)| f.sites.iter().cloned())
        .collect();
    item.sites.sort();
    item
}
