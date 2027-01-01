use super::*;
use bsla_core::boundaries::{short_list, short_list_separated, short_list_with_budget};
use std::cmp::Reverse;

/// Explain cycles without new call sites.
const NO_NEW_CALLS: &str = "No new call sites in the cycle. Calls moved in this MR closed the loop.";
/// Reserve half the finding budget for new calls and the rest for cycle members.
const CALLS_LIMIT: usize = bsla_core::boundaries::FINDING_TEXT_LIMIT / 2;

pub(super) fn evaluate(input: &RuleInput<'_>, out: &mut Findings<'_>) {
    if out.enabled("new-cycle") {
        let cycles = if input.base.is_some() {
            input.diff.map(|d| d.cycles_added.as_slice()).unwrap_or(&[])
        } else {
            &input.head_metrics.cycles
        };
        for cycle in cycles {
            let modules: BTreeSet<_> = cycle.modules.iter().cloned().collect();
            let budget = bsla_core::boundaries::comment_text_budget(
                input.settings.rules.get("new-cycle") == Some(&RuleLevel::Block),
                Some("break the cycle by extracting shared logic or reversing calls."),
            )
            .min(591);
            // In diff mode include new members and calls inside the cycle.
            let calls = input
                .base
                .is_some()
                .then(|| new_calls_sentence(input, out, &modules));
            let suffix = calls.as_ref().map_or_else(String::new, |text| format!(" {text}"));
            let message = grown_cycle_sentence(input, out, &modules).unwrap_or_else(|| {
                new_cycle_sentence(
                    input,
                    out,
                    &modules,
                    budget.saturating_sub(suffix.chars().count()),
                )
            });
            let message = format!("{message}{suffix}");
            let mut item = finding("new-cycle", None, message);
            item.value = i64::try_from(modules.len()).ok();
            if input.base.is_none() {
                item.title = "dependency cycle".into();
            }
            for edge in &input.head.edges {
                if edge.kind != EdgeKind::Call {
                    continue;
                }
                if let (Some(from), Target::Internal { module: to, .. }) = (&edge.from_module, &edge.to) {
                    if from != to && modules.contains(from) && modules.contains(to) {
                        item.sites.push(SiteRef {
                            file: edge.file.clone(),
                            line: edge.line,
                        });
                    }
                }
            }
            out.push(item);
        }
    }
    out.check(
        input,
        "new-cycle",
        "No new dependency cycles.",
        &["new-cycle"],
        true,
    );
}

/// Fit up to three members and the remaining count within `budget` characters.
fn new_cycle_sentence(
    input: &RuleInput<'_>,
    out: &Findings<'_>,
    modules: &BTreeSet<ModuleKey>,
    budget: usize,
) -> String {
    let subject = if input.base.is_some() {
        "New dependency cycle"
    } else {
        "Dependency cycle"
    };
    let intro = format!(
        "{subject} involving {} {}: ",
        modules.len(),
        bsla_core::boundaries::counted_word(modules.len(), ["module", "modules"])
    );
    let mut names = modules
        .iter()
        .map(|key| out.labels.module(key))
        .collect::<Vec<_>>();
    names.sort_by_key(|s| name::fold(s));
    let names = names.iter().map(|s| inline_code(s)).collect::<Vec<_>>();
    format!(
        "{intro}{}.",
        short_list_with_budget(&names, 3, budget.saturating_sub(intro.chars().count() + 1))
    )
}

/// Sort by folded module label as in other lists.
fn sort_key(out: &Findings<'_>, key: &ModuleKey) -> String {
    name::fold(&out.labels.module(key))
}

/// When a cycle contains a whole base cycle, describe growth from the largest one.
/// Break ties by the earliest first member in label order.
fn grown_cycle_sentence(
    input: &RuleInput<'_>,
    out: &Findings<'_>,
    head_cycle: &BTreeSet<ModuleKey>,
) -> Option<String> {
    let (diff, (_, base_metrics)) = (input.diff?, input.base?);
    let renamed = |key: &ModuleKey| {
        diff.modules_renamed
            .iter()
            .find(|r| &r.from == key)
            .map_or_else(|| key.clone(), |r| r.to.clone())
    };
    let inside = base_metrics
        .cycles
        .iter()
        .map(|cycle| cycle.modules.iter().map(renamed).collect::<BTreeSet<_>>())
        .filter(|members| {
            members.len() >= 2 && members.len() < head_cycle.len() && members.is_subset(head_cycle)
        })
        .min_by_key(|members| {
            (
                Reverse(members.len()),
                members.iter().map(|key| sort_key(out, key)).min(),
            )
        })?;
    let mut entered = head_cycle
        .difference(&inside)
        .map(|key| out.labels.module(key))
        .collect::<Vec<_>>();
    entered.sort_by_key(|s| name::fold(s));
    let entered = entered.iter().map(|s| inline_code(s)).collect::<Vec<_>>();
    // Match the verb to the number of incoming modules.
    let verb = if entered.len() == 1 {
        "has joined"
    } else {
        "have joined"
    };
    Some(format!(
        "A cycle of {} {} grew to {}. {} {verb}.",
        inside.len(),
        counted_word(inside.len(), ["module", "modules"]),
        head_cycle.len(),
        short_list(&entered, 3)
    ))
}

/// Show one new site per pair in the cycle, choosing the earliest line and column.
fn new_calls_sentence(input: &RuleInput<'_>, out: &Findings<'_>, cycle: &BTreeSet<ModuleKey>) -> String {
    let mut places: BTreeMap<(&ModuleKey, &ModuleKey), (u32, u32)> = BTreeMap::new();
    for site in input.diff.into_iter().flat_map(|d| &d.sites_added) {
        let (EdgeKind::Call, Some(from), Target::Internal { module: to, .. }) =
            (&site.kind, &site.from_module, &site.to)
        else {
            continue;
        };
        if from != to && cycle.contains(from) && cycle.contains(to) {
            let place = (site.line, site.col);
            places
                .entry((from, to))
                .and_modify(|known| *known = (*known).min(place))
                .or_insert(place);
        }
    }
    let mut entries: Vec<_> = places
        .into_iter()
        .map(|((from, to), (line, _))| {
            let text = format!(
                "{} → {}, line {line}",
                inline_code(&out.labels.module(from)),
                inline_code(&out.labels.module(to))
            );
            (sort_key(out, from), sort_key(out, to), text)
        })
        .collect();
    if entries.is_empty() {
        return NO_NEW_CALLS.into();
    }
    entries.sort();
    let texts: Vec<_> = entries.into_iter().map(|(_, _, text)| text).collect();
    let sentences: Vec<_> = (1..=texts.len().min(3))
        .rev()
        .map(|shown| {
            format!(
                "New calls in the cycle: {}.",
                short_list_separated(&texts, shown, "; ")
            )
        })
        .collect();
    sentences
        .iter()
        .find(|sentence| sentence.chars().count() <= CALLS_LIMIT)
        .or_else(|| sentences.last())
        .cloned()
        .unwrap_or_default()
}
