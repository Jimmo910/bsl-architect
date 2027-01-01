//! New component dependencies and contract violations.
use super::*;

use bsla_core::component_match::{identity as component_identity, is_new_cycle, matching};

#[path = "components_text.rs"]
mod text;

fn group_identity(group: &[ComponentKey]) -> Vec<ComponentKey> {
    let mut keys: Vec<_> = group.iter().map(component_identity).collect();
    keys.sort();
    keys.dedup();
    keys
}

fn pair(edge: &Edge) -> Option<(&ModuleKey, &ModuleKey)> {
    match (&edge.kind, &edge.from_module, &edge.to) {
        (EdgeKind::Call, Some(from), Target::Internal { module, .. }) => Some((from, module)),
        _ => None,
    }
}

/// Evaluate existing calls against each contract separately.
/// Violating a different contract in base does not suppress this one.
fn became_contracts(input: &RuleInput<'_>, out: &mut Findings<'_>) {
    let Some((base, _)) = input.base else {
        return;
    };
    let violations = &input.head_metrics.components.contract_violations;
    if violations.is_empty() {
        return;
    }
    let Some(side) = out.base_side(input) else {
        return;
    };
    let old: BTreeSet<_> = side
        .contracts
        .iter()
        .map(|v| (v.contract.as_str(), &v.from, &v.to))
        .collect();
    // Match head sites by caller and target module with corresponding base sites.
    let mut paired = BTreeMap::<_, Vec<_>>::new();
    for (h, edge) in input.head.edges.iter().enumerate() {
        let (Some(b), Some((from, to))) = (side.partners.get(h).copied().flatten(), pair(edge)) else {
            continue;
        };
        paired.entry((from, to)).or_default().push((edge, b));
    }
    for violation in violations {
        let sites: Vec<_> = paired
            .get(&(&violation.from, &violation.to))
            .into_iter()
            .flatten()
            .filter(|(_, b)| {
                base.edges
                    .get(*b)
                    .and_then(pair)
                    .is_none_or(|(from, to)| !old.contains(&(violation.contract.as_str(), from, to)))
            })
            .map(|(edge, _)| SiteRef {
                file: edge.file.clone(),
                line: edge.line,
            })
            .collect();
        if sites.is_empty() {
            continue;
        }
        let (description, advice) = text::contract_text(input, violation, &out.labels);
        let tail = if sites.len() == 1 {
            text::BECAME_ONE
        } else {
            text::BECAME_MANY
        };
        out.push(Finding {
            rule: "architecture".into(),
            module: Some(violation.from.clone()),
            title: "architecture contract violated".into(),
            message: format!(
                "Contract {} violated: {description}. {tail}",
                inline_code(&violation.contract)
            ),
            advice: Some(advice),
            sites,
            ..Default::default()
        });
    }
}

/// Head sites of new calls between the module pairs in `pairs`.
fn added_call_sites(diff: &DiffResult, pairs: &BTreeSet<&(ModuleKey, ModuleKey)>) -> Vec<SiteRef> {
    let mut sites = Vec::new();
    for edge in &diff.sites_added {
        if edge.kind != EdgeKind::Call {
            continue;
        }
        let (Some(from), Target::Internal { module: to, .. }) = (&edge.from_module, &edge.to) else {
            continue;
        };
        if pairs.contains(&(from.clone(), to.clone())) {
            sites.push(SiteRef {
                file: edge.file.clone(),
                line: edge.line,
            });
        }
    }
    sites
}

/// Report one finding per new mutual dependency or subsystem cycle.
fn new_subsystem_cycles(
    input: &RuleInput<'_>,
    out: &mut Findings<'_>,
    (base_snapshot, base): (&Snapshot, &GraphMetrics),
    diff: &DiffResult,
) {
    let head = &input.head_metrics.components;
    let old = &base.components;
    let mapping = matching(base_snapshot, input.head);
    let mapped = |key: &ComponentKey| mapping.get(key).map(component_identity);
    let old_identity = |group: &[ComponentKey]| group.iter().map(&mapped).collect::<BTreeSet<_>>();

    let old_pairs: BTreeSet<_> = old
        .mutual
        .iter()
        .map(|(a, b)| old_identity(&[a.clone(), b.clone()]))
        .collect();
    let old_cycles: BTreeSet<_> = old.cycles.iter().map(|c| old_identity(c)).collect();
    let mut groups: BTreeSet<Vec<ComponentKey>> = head
        .mutual
        .iter()
        .filter(|(a, b)| {
            !old_pairs.contains(
                &group_identity(&[a.clone(), b.clone()])
                    .into_iter()
                    .map(Some)
                    .collect::<BTreeSet<_>>(),
            )
        })
        .map(|(a, b)| vec![a.clone(), b.clone()])
        .collect();
    // A two-node strongly connected component is itself a mutual pair. Count it once.
    groups.extend(
        head.cycles
            .iter()
            .filter(|cycle| {
                let identity = group_identity(cycle).into_iter().map(Some).collect();
                is_new_cycle(&identity, &old_cycles)
                    && !(identity.len() == 2 && old_pairs.contains(&identity))
            })
            .cloned(),
    );
    for group in groups {
        let pairs: BTreeSet<_> = head
            .edges
            .iter()
            .filter(|e| {
                group.contains(&e.from)
                    && group.contains(&e.to)
                    && !old.edges.iter().any(|before| {
                        mapped(&before.from) == Some(component_identity(&e.from))
                            && mapped(&before.to) == Some(component_identity(&e.to))
                    })
            })
            .flat_map(|e| e.module_pairs.iter())
            .collect();
        let sites = added_call_sites(diff, &pairs);
        let names = group
            .iter()
            .map(|key| inline_code(&out.labels.component(key)))
            .collect::<Vec<_>>();
        let names = bsla_core::boundaries::short_list(&names, 3);
        let detail = if sites.is_empty() {
            "No new call sites. Subsystem membership or dependencies changed."
        } else {
            "New calls created a reverse dependency:"
        };
        out.push(Finding {
            rule: "subsystem-cycle".into(),
            title: if group.len() > 2 {
                "new subsystem dependency cycle"
            } else {
                "new mutual subsystem dependency"
            }
            .into(),
            message: format!(
                "New {} dependency between subsystems {names}. {detail}",
                if group.len() > 2 { "cyclic" } else { "mutual" }
            ),
            advice: Some("reverse the calls or move shared logic into a separate component.".into()),
            sites,
            ..Default::default()
        });
    }
}

/// Report violations from new calls and from existing calls that became violations.
fn new_architecture_violations(input: &RuleInput<'_>, out: &mut Findings<'_>, diff: &DiffResult) {
    let head = &input.head_metrics.components;
    let mut added = BTreeMap::<_, Vec<_>>::new();
    for edge in &diff.sites_added {
        if edge.kind == EdgeKind::Call {
            if let (Some(from), Target::Internal { module: to, .. }) = (&edge.from_module, &edge.to) {
                added.entry((from, to)).or_default().push(SiteRef {
                    file: edge.file.clone(),
                    line: edge.line,
                });
            }
        }
    }
    for violation in &head.contract_violations {
        let allowed: BTreeSet<_> = violation.sites.iter().collect();
        let sites: Vec<_> = added
            .get(&(&violation.from, &violation.to))
            .iter()
            .flat_map(|sites| sites.iter())
            .filter(|site| allowed.contains(site))
            .cloned()
            .collect();
        if sites.is_empty() {
            continue;
        }
        let (description, advice) = text::contract_text(input, violation, &out.labels);
        out.push(Finding {
            rule: "architecture".into(),
            module: Some(violation.from.clone()),
            title: "architecture contract violated".into(),
            message: format!(
                "Contract {} violated: {description}.",
                inline_code(&violation.contract)
            ),
            advice: Some(advice),
            sites,
            ..Default::default()
        });
    }
    became_contracts(input, out);
}

pub(super) fn evaluate(input: &RuleInput<'_>, out: &mut Findings<'_>) {
    let (Some((base_snapshot, base)), Some(diff)) = (input.base, input.diff) else {
        return;
    };
    let head = &input.head_metrics.components;
    if out.enabled("subsystem-cycle") {
        new_subsystem_cycles(input, out, (base_snapshot, base), diff);
    }
    if out.enabled("architecture") {
        new_architecture_violations(input, out, diff);
    }
    out.check(
        input,
        "subsystem-cycle",
        "No new mutual subsystem dependencies.",
        &["subsystem-cycle"],
        head.components.len() >= 2,
    );
    out.check(
        input,
        "architecture",
        "No new architecture contract violations.",
        &["architecture"],
        input.settings.architecture.has_contracts(),
    );
}

#[cfg(test)]
#[path = "components_tests.rs"]
mod tests;
