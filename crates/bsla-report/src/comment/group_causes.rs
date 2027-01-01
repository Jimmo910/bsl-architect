//! Group increases in Outgoing coupling caused by the same donor module split.
use bsla_core::boundaries::{comment_text_budget, counted_word, short_list};
use bsla_core::label::{LabelContext, inline_code};
use bsla_core::{Finding, FindingCause, Level, ModuleKey, Report, name};
use std::collections::BTreeMap;

pub(super) fn group_causes(report: &Report, labels: &LabelContext, findings: Vec<Finding>) -> Vec<Finding> {
    let mut groups: BTreeMap<_, Vec<Finding>> = BTreeMap::new();
    let mut result = Vec::new();
    for finding in findings {
        if let Some(cause) = &finding.cause {
            groups
                .entry((finding.rule.clone(), finding.level.clone(), cause.clone()))
                .or_default()
                .push(finding);
        } else {
            result.push(finding);
        }
    }
    for ((_, _, cause), members) in groups {
        if members.len() < 2 {
            result.extend(members);
            continue;
        }
        result.push(merged_group(report, labels, &cause, members));
    }
    result
}

fn merged_group(
    report: &Report,
    labels: &LabelContext,
    cause: &FindingCause,
    mut members: Vec<Finding>,
) -> Finding {
    members.sort_by(|a, b| {
        let growth = |f: &Finding| i128::from(f.value.unwrap_or(0)) - i128::from(f.base_value.unwrap_or(0));
        growth(b)
            .cmp(&growth(a))
            .then_with(|| {
                a.module
                    .as_ref()
                    .map(|k| name::fold(&labels.module(k)))
                    .cmp(&b.module.as_ref().map(|k| name::fold(&labels.module(k))))
            })
            .then(a.cmp(b))
    });
    let FindingCause::ModuleSplit { donor, parts } = cause;
    let mut item = members[0].clone();
    let modules = members
        .iter()
        .map(|f| {
            let label = f
                .module
                .as_ref()
                .map_or_else(String::new, |key| labels.module(key));
            format!(
                "{} {} → {}",
                inline_code(&label),
                f.base_value.unwrap_or(0),
                f.value.unwrap_or(0)
            )
        })
        .collect::<Vec<_>>();
    let retained = retaining_donor_callers(report, &members, donor);
    item.advice = Some("if the caller needs all these parts, the increase is expected. Otherwise, check which parts it needs.".into());
    let budget = comment_text_budget(item.level == Level::Block, item.advice.as_deref());
    for limit in (0..=5).rev() {
        item.message = format!(
            "Module {} {}: {}.",
            inline_code(&labels.module(donor)),
            split_growth_intro(*parts, members.len(), retained),
            short_list(&modules, limit)
        );
        if item.message.chars().count() <= budget {
            break;
        }
    }
    item.sites = members.iter().flat_map(|f| f.sites.iter().cloned()).collect();
    item.sites.sort();
    item
}

// Callers still using the donor module, including under a new name.
fn retaining_donor_callers(report: &Report, members: &[Finding], donor: &ModuleKey) -> usize {
    members
        .iter()
        .filter(|f| {
            report.head_metrics.modules.iter().any(|m| {
                Some(&m.module) == f.module.as_ref()
                    && m.callees.iter().any(|c| {
                        c.module == *donor
                            || report.diff.as_ref().is_some_and(|d| {
                                d.modules_renamed
                                    .iter()
                                    .any(|r| r.from == *donor && r.to == c.module)
                            })
                    })
            })
        })
        .count()
}

fn split_growth_intro(parts: u32, callers: usize, retained: usize) -> String {
    let part = counted_word(parts as usize, ["part", "parts"]);
    let module = counted_word(callers, ["module", "modules"]);
    let possessive = counted_word(callers, ["its", "their"]);
    let effect = if retained == 0 {
        let verb = counted_word(callers, ["calls", "call"]);
        format!("now {verb} several parts instead of one module")
    } else {
        let verb = counted_word(callers, ["has added", "have added"]);
        format!("{verb} dependencies on its parts (callers still using the donor module: {retained})")
    };
    format!(
        "split into {parts} {part}. As a result, {callers} {module} {effect} and {possessive} Outgoing coupling increased"
    )
}

#[cfg(test)]
mod split_text_tests {
    use super::split_growth_intro;

    #[test]
    fn split_growth_agrees_with_counts_and_verbs() {
        for (count, parts, modules, verb, possessive, added) in [
            (1, "1 part", "1 module", "calls", "its", "has added"),
            (2, "2 parts", "2 modules", "call", "their", "have added"),
            (5, "5 parts", "5 modules", "call", "their", "have added"),
            (11, "11 parts", "11 modules", "call", "their", "have added"),
            (21, "21 parts", "21 modules", "call", "their", "have added"),
        ] {
            assert_eq!(
                split_growth_intro(count, count as usize, 0),
                format!(
                    "split into {parts}. As a result, {modules} now {verb} several parts instead of one module and {possessive} Outgoing coupling increased"
                )
            );
            assert_eq!(
                split_growth_intro(count, count as usize, 1),
                format!(
                    "split into {parts}. As a result, {modules} {added} dependencies on its parts (callers still using the donor module: 1) and {possessive} Outgoing coupling increased"
                )
            );
        }
    }
}
