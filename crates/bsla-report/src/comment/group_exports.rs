//! Group export changes in the same module into one item.
use super::build_count::record_build;
use bsla_core::boundaries::{comment_text_budget, counted_word, short_list};
use bsla_core::label::{LabelContext, inline_code};
use bsla_core::{
    Compatibility, ExportChange, ExportChangeKind, Finding, Level, ModuleKey, Report, SiteRef, name,
};
use std::collections::BTreeMap;

type ChangeIndex<'a> = BTreeMap<(Option<ModuleKey>, String), Vec<&'a ExportChange>>;
type GroupKey = (Option<ModuleKey>, Level, ExportChangeKind, Compatibility);
type Member<'a> = (Finding, &'a ExportChange);
type SiteCounts = BTreeMap<(String, SiteRef), usize>;

// Use the same rendering, verdict and counts for additional groups.
pub(super) fn group_exports(report: &Report, labels: &LabelContext, findings: Vec<Finding>) -> Vec<Finding> {
    let mut groups: BTreeMap<GroupKey, Vec<Member<'_>>> = BTreeMap::new();
    let mut result = Vec::new();
    let mut changes = export_index(report, labels, &findings);
    let god_levels = god_module_levels(&findings);
    for mut finding in findings {
        if finding.rule == "module-size" && god_levels.contains_key(&finding.module) {
            continue;
        }
        if finding.rule == "god-module"
            && let Some(level) = god_levels.get(&finding.module)
        {
            finding.level = level.clone();
        }
        if finding.rule != "export-changed" {
            result.push(finding);
            continue;
        }
        let change = changes
            .get_mut(&(finding.module.clone(), finding.message.clone()))
            .and_then(Vec::pop);
        if let Some(change) = change {
            groups
                .entry((
                    finding.module.clone(),
                    finding.level.clone(),
                    change.change.clone(),
                    change.compatibility.clone(),
                ))
                .or_default()
                .push((finding, change));
        } else {
            result.push(finding);
        }
    }
    for ((module, _, kind, class), members) in groups {
        if members.len() < 2 {
            result.extend(members.into_iter().map(|(finding, _)| finding));
            continue;
        }
        result.push(merged_group(
            report,
            labels,
            module.as_ref(),
            &kind,
            &class,
            members,
        ));
    }
    result
}

// Finding lacks declaration locations. Rebuild the key from ExportChange
// with the rule renderer so BSL contents need no interpretation.
fn export_index<'a>(report: &'a Report, labels: &LabelContext, findings: &[Finding]) -> ChangeIndex<'a> {
    let mut changes: ChangeIndex<'a> = BTreeMap::new();
    if findings.iter().any(|f| f.rule == "export-changed") {
        record_build("export-index");
        for change in report.diff.iter().flat_map(|d| &d.exports_changed) {
            let message = bsla_core::export_text::message(
                &report.head,
                report.base.as_ref(),
                report.diff.as_ref(),
                change,
                labels,
            );
            changes
                .entry((
                    Some(change.module.clone()),
                    bsla_core::boundaries::bounded_prose(&message, bsla_core::boundaries::FINDING_TEXT_LIMIT),
                ))
                .or_default()
                .push(change);
        }
    }
    changes
}

// A god-module finding absorbs the size finding and keeps the higher severity.
fn god_module_levels(findings: &[Finding]) -> BTreeMap<Option<ModuleKey>, Level> {
    let mut god_levels: BTreeMap<_, Level> = BTreeMap::new();
    for finding in findings {
        if finding.rule == "god-module" {
            god_levels.insert(finding.module.clone(), finding.level.clone());
        }
    }
    for finding in findings {
        if finding.rule == "module-size"
            && let Some(level) = god_levels.get_mut(&finding.module)
        {
            *level = level.clone().max(finding.level.clone());
        }
    }
    god_levels
}

fn merged_group(
    report: &Report,
    labels: &LabelContext,
    module: Option<&ModuleKey>,
    kind: &ExportChangeKind,
    class: &Compatibility,
    mut members: Vec<Member<'_>>,
) -> Finding {
    members.sort_by(|a, b| {
        name::fold(&a.1.method)
            .cmp(&name::fold(&b.1.method))
            .then(a.1.cmp(b.1))
    });
    let mut item = members[0].0.clone();
    let module = module.map_or_else(String::new, |k| labels.module(k));
    let (methods, sites) = methods_and_places(labels, &members);
    item.sites = sites;
    let base_sites = count_sites(&members, false);
    let head_sites = count_sites(&members, true);
    let base_tests = bsla_core::export_text::test_sites(report.base.as_ref(), &base_sites);
    let head_tests = bsla_core::export_text::test_sites(Some(&report.head), &head_sites);
    let text = GroupText {
        module: &module,
        description: description(kind, class),
        methods: &methods,
        base: (base_sites.len(), base_tests),
        head: (head_sites.len(), head_tests),
    };
    for limit in (1..=3).rev() {
        item.message = text.message(limit);
        if item.message.chars().count()
            <= comment_text_budget(item.level == Level::Block, item.advice.as_deref())
        {
            break;
        }
    }
    item
}

fn description(kind: &ExportChangeKind, class: &Compatibility) -> &'static str {
    match kind {
        ExportChangeKind::BodyChanged => "only the body changed",
        ExportChangeKind::Added => "added",
        ExportChangeKind::SignatureChanged if *class == Compatibility::Compatible => {
            "compatible signature change"
        }
        ExportChangeKind::SignatureChanged => "incompatible signature change",
        ExportChangeKind::Removed => "removed",
        ExportChangeKind::Moved => "moved",
        ExportChangeKind::ExportRemoved => "no longer exported",
    }
}

/// Grouped item data. The caller controls the method list limit.
struct GroupText<'a> {
    module: &'a str,
    description: &'a str,
    methods: &'a [String],
    /// Total and test call sites in base and head.
    base: (usize, usize),
    head: (usize, usize),
}

impl GroupText<'_> {
    fn message(&self, limit: usize) -> String {
        let count = self.methods.len();
        format!(
            "In {}, {count} exported {} ({}): {}. Call sites in base: {} (tests: {}), in head: {} (tests: {}).",
            inline_code(self.module),
            counted_word(count, ["method", "methods"]),
            self.description,
            short_list(self.methods, limit),
            self.base.0,
            self.base.1,
            self.head.0,
            self.head.1
        )
    }
}

/// Order labels by folded method name and deduplicate sites across same-name branches.
fn methods_and_places(labels: &LabelContext, members: &[Member<'_>]) -> (Vec<String>, Vec<SiteRef>) {
    let mut methods = BTreeMap::new();
    let mut places: SiteCounts = BTreeMap::new();
    for (finding, change) in members {
        let method = name::fold(&change.method);
        methods.entry(method.clone()).or_insert_with(|| {
            inline_code(&bsla_core::export_text::method_name(
                labels,
                &change.module,
                &change.method,
            ))
        });
        // Preserve actual call site multiplicity across branches sharing calls.
        merge_maximum(&mut places, &method, site_multiplicity(&finding.sites));
    }
    let mut sites = expand(places);
    sites.sort();
    (methods.into_values().collect(), sites)
}

fn count_sites(members: &[Member<'_>], head: bool) -> Vec<SiteRef> {
    let mut counts: SiteCounts = BTreeMap::new();
    for (_, change) in members {
        let callers = if head {
            &change.callers_head
        } else {
            &change.callers_base
        };
        merge_maximum(
            &mut counts,
            &name::fold(&change.method),
            site_multiplicity(callers),
        );
    }
    expand(counts)
}

fn site_multiplicity(sites: &[SiteRef]) -> BTreeMap<SiteRef, usize> {
    let mut counts = BTreeMap::new();
    for site in sites {
        *counts.entry(site.clone()).or_insert(0_usize) += 1;
    }
    counts
}

fn merge_maximum(counts: &mut SiteCounts, method: &str, local: BTreeMap<SiteRef, usize>) {
    for (site, count) in local {
        let current = counts.entry((method.to_string(), site)).or_default();
        *current = (*current).max(count);
    }
}

fn expand(counts: SiteCounts) -> Vec<SiteRef> {
    counts
        .into_iter()
        .flat_map(|((_, site), count)| std::iter::repeat_n(site, count))
        .collect()
}
