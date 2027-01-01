use super::*;

pub(super) fn evaluate(input: &RuleInput<'_>, out: &mut Findings<'_>) {
    let base_metrics: BTreeMap<_, _> = input
        .base
        .map(|(_, metrics)| metrics.modules.iter().map(|m| (&m.module, m)).collect())
        .unwrap_or_default();
    for metric in &input.head_metrics.modules {
        let Some(module) = input.head.modules.iter().find(|m| m.key == metric.module) else {
            continue;
        };
        let base_module = previous_module(input, &module.key);
        let previous = base_module.and_then(|module| base_metrics.get(&module.key).copied());
        let mut thresholds = input.settings.thresholds.clone();
        if module.role == ProjectRole::Test {
            let overrides = &input.settings.thresholds_test;
            thresholds.ce = overrides.ce.unwrap_or(thresholds.ce);
            thresholds.module_lines = overrides.module_lines.unwrap_or(thresholds.module_lines);
            thresholds.topics = overrides.topics.unwrap_or(thresholds.topics);
        }
        if ce_is_reported(input, module, metric, previous, thresholds.ce) {
            out.metric(
                "ce",
                &module.key,
                "Ce",
                metric.ce,
                previous.map(|m| m.ce),
                thresholds.ce,
            );
            if let Some(item) = out
                .items
                .last_mut()
                .filter(|f| f.rule == "ce" && f.module.as_ref() == Some(&module.key))
            {
                if input.base.is_none() {
                    item.advice = Some("check whether all dependencies are necessary.".into());
                }
                if let Some(old) = previous {
                    describe_ce_growth(input, &out.labels, item, module, metric, old);
                }
            }
        }
        out.metric(
            "module-size",
            &module.key,
            "module size in lines",
            metric.lines,
            previous.map(|m| m.lines),
            thresholds.module_lines,
        );
    }
}

/// Find targets absent from base callees after applying `modules_renamed`.
/// Exclude self-calls and require a new site in `sites_added`.
/// Use sites and `callees` because `edges_added` covers production modules only.
pub(super) fn new_dependencies(
    input: &RuleInput<'_>,
    module: &ModuleKey,
    previous: &ModuleMetrics,
    current: &ModuleMetrics,
) -> BTreeSet<ModuleKey> {
    let Some(diff) = input.diff else {
        return BTreeSet::new();
    };
    let renamed = |key: &ModuleKey| {
        diff.modules_renamed
            .iter()
            .find(|r| &r.from == key)
            .map_or_else(|| key.clone(), |r| r.to.clone())
    };
    let before: BTreeSet<_> = previous.callees.iter().map(|c| renamed(&c.module)).collect();
    current
        .callees
        .iter()
        .map(|c| &c.module)
        .filter(|target| *target != module && !before.contains(*target))
        .filter(|target| {
            diff.sites_added.iter().any(|site| {
                site.kind == EdgeKind::Call
                    && site.from_module.as_ref() == Some(module)
                    && matches!(&site.to, Target::Internal { module: to, .. } if to == *target)
            })
        })
        .cloned()
        .collect()
}

/// For existing production modules, flag Ce growth explained entirely by a split
/// or accompanied by a new dependency above half the Ce threshold.
fn ce_is_reported(
    input: &RuleInput<'_>,
    module: &Module,
    metric: &ModuleMetrics,
    previous: Option<&ModuleMetrics>,
    threshold: u32,
) -> bool {
    let Some(old) = previous else {
        return true;
    };
    module.role == ProjectRole::Production
        && (split_cause(input, old, metric).is_some()
            || (metric.ce > threshold / 2 && !new_dependencies(input, &module.key, old, metric).is_empty()))
}

/// Describe growth in Outgoing coupling with dependencies, cause and first sites.
fn describe_ce_growth(
    input: &RuleInput<'_>,
    labels: &bsla_core::label::LabelContext,
    item: &mut Finding,
    module: &Module,
    metric: &ModuleMetrics,
    old: &ModuleMetrics,
) {
    let renamed = |key: &ModuleKey| {
        input
            .diff
            .and_then(|d| d.modules_renamed.iter().find(|r| &r.from == key))
            .map_or_else(|| key.clone(), |r| r.to.clone())
    };
    let added = new_dependencies(input, &module.key, old, metric);
    let mut dependencies = Vec::new();
    for key in &added {
        let first = input
            .diff
            .into_iter()
            .flat_map(|d| &d.sites_added)
            .filter(|e| {
                e.kind == EdgeKind::Call
                    && e.from_module.as_ref() == Some(&module.key)
                    && matches!(&e.to, Target::Internal { module, .. } if module == key)
            })
            .min_by_key(|e| (&e.file, e.line, e.col, e.method_col));
        let name = inline_code(&labels.module(key));
        if let Some(e) = first {
            dependencies.push(format!("{name}, line {}", e.line));
        }
        if let Some(e) = first {
            item.sites.push(SiteRef {
                file: e.file.clone(),
                line: e.line,
            });
        }
    }
    dependencies.sort_by_key(|s| name::fold(s));
    let count = metric.ce.saturating_sub(old.ce) as usize;
    let description = if count == 0 {
        "more modules".into()
    } else if count == 1 {
        "one more module".into()
    } else {
        format!(
            "{count} more {}",
            bsla_core::boundaries::counted_word(count, ["module", "modules"])
        )
    };
    // Without new dependencies only split-related growth qualifies. Omit parentheses.
    let details = if dependencies.is_empty() {
        String::new()
    } else {
        let mut details = bsla_core::boundaries::short_list_separated(&dependencies, 3, "; ");
        if count > added.len() {
            details = format!("{details}, {} more without new call sites", count - added.len());
        }
        format!(" ({details})")
    };
    item.message = if dependencies.len() > count {
        let arrived = dependencies.len();
        let removed = arrived - count;
        format!(
            "{} now depends on {arrived} new {}{details}, {removed} {} {}. Outgoing coupling {} → {}.",
            inline_code(&labels.module(&module.key)),
            counted_word(arrived, ["module", "modules"]),
            counted_word(removed, ["old dependency", "old dependencies"]),
            counted_word(removed, ["was removed", "were removed"]),
            old.ce,
            metric.ce
        )
    } else {
        format!(
            "{} now depends on {description}{details}. Outgoing coupling {} → {}.",
            inline_code(&labels.module(&module.key)),
            old.ce,
            metric.ce
        )
    };
    let explanation = ce_split_explanation(input, old, metric, labels);
    if let Some(explanation) = &explanation {
        item.message = format!("{} Reason for the increase: {explanation}.", item.message);
    }
    item.cause = split_cause(input, old, metric);
    if let Some(FindingCause::ModuleSplit { donor, .. }) = &item.cause {
        if explanation.is_none() {
            let split = input
                .diff
                .into_iter()
                .flat_map(|d| &d.modules_split)
                .find(|s| &s.from == donor);
            let used = metric
                .callees
                .iter()
                .filter(|c| split.is_some_and(|s| s.into.contains(&c.module)))
                .count();
            let retained = metric.callees.iter().any(|c| c.module == renamed(donor));
            let verb = if used == 1 { "is used" } else { "are used" };
            let retention = if retained {
                ", calls to the donor module remain"
            } else {
                ""
            };
            item.message = format!(
                "{} Module {} split and {used} {} {verb}{retention}.",
                item.message,
                inline_code(&labels.module(donor)),
                counted_word(used, ["part", "parts"])
            );
        }

        item.advice = Some("if the caller needs all these parts, the increase is expected. Otherwise, check which parts it needs.".into());
    }
    item.sites.sort();
}

pub(super) fn split_cause(
    input: &RuleInput<'_>,
    previous: &ModuleMetrics,
    current: &ModuleMetrics,
) -> Option<FindingCause> {
    let diff = input.diff?;
    let renamed = |key: &ModuleKey| {
        diff.modules_renamed
            .iter()
            .find(|r| &r.from == key)
            .map_or(key, |r| &r.to)
            .clone()
    };
    let before: BTreeSet<_> = previous.callees.iter().map(|c| renamed(&c.module)).collect();
    let after: BTreeSet<_> = current.callees.iter().map(|c| c.module.clone()).collect();
    let added: BTreeSet<_> = after.difference(&before).collect();
    if added.is_empty() {
        return None;
    }
    let mut candidates = diff.modules_split.iter().filter(|split| {
        before.contains(&renamed(&split.from)) && added.iter().any(|key| split.into.contains(key))
    });
    let split = candidates.next()?;
    if candidates.next().is_some() || !added.iter().all(|key| split.into.contains(key)) {
        return None;
    }
    Some(FindingCause::ModuleSplit {
        donor: split.from.clone(),
        parts: u32::try_from(split.into.len()).ok()?,
    })
}
