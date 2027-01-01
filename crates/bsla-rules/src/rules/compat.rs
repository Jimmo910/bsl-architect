use super::*;
use bsla_core::boundaries::{comment_text_budget, counted_word, short_list};

const API_ADVICE: &str =
    "preserve the old interface with a wrapper or coordinate the change with all callers.";

/// Refer to one method as "it" and multiple methods as "them".
/// When old qualified names become unavailable, refer to those names as "them".
/// Include a leading space.
pub(super) fn clients_note(methods: usize, old_names_unavailable: bool) -> String {
    let pronoun = if methods == 1 && !old_names_unavailable {
        "it"
    } else {
        "them"
    };
    format!(" Customer extensions in other repositories may call {pronoun}.")
}

/// Inputs for one module's `api-break` message.
struct ApiText<'a> {
    input: &'a RuleInput<'a>,
    module: &'a ModuleKey,
    changes: &'a [&'a ExportChange],
    renamed: Option<&'a Renamed>,
    labels: &'a bsla_core::label::LabelContext,
}

impl ApiText<'_> {
    /// Describe one kind of change with method count, names and sites. Return `None`
    /// for an empty group and add omitted signatures to `hidden_signatures`.
    fn group(
        &self,
        kind: &ExportChangeKind,
        limit: usize,
        show_signatures: bool,
        hidden_signatures: &mut usize,
    ) -> Option<String> {
        let &Self {
            input,
            module,
            changes,
            renamed,
            labels,
        } = self;
        let members: Vec<_> = changes
            .iter()
            .copied()
            .filter(|c| {
                c.change == *kind
                    && (renamed.is_none() || *kind != ExportChangeKind::Moved || !c.details.is_empty())
            })
            .collect();
        if members.is_empty() {
            return None;
        }
        let count = members.len();
        let verb = match kind {
            ExportChangeKind::Removed => "removed",
            ExportChangeKind::ExportRemoved => "stopped exporting",
            ExportChangeKind::Moved if renamed.is_none() => "moved",
            ExportChangeKind::Moved => "signature changed for",
            _ => "incompatible signature for",
        };
        let noun = counted_word(count, ["method", "methods"]);
        let names = members
            .iter()
            .map(|c| inline_code(&bsla_core::export_text::method_name(labels, module, &c.method)))
            .collect::<Vec<_>>();
        let moved = if *kind == ExportChangeKind::Moved && renamed.is_none() {
            ", old qualified names are no longer available"
        } else {
            ""
        };
        let base_sites = group_sites(&members, false);
        let head_sites = group_sites(&members, true);
        let base = base_sites.len();
        let tests = bsla_core::export_text::test_sites(input.base.map(|(s, _)| s), &base_sites);
        let head = head_sites.len();
        let head_tests = bsla_core::export_text::test_sites(Some(input.head), &head_sites);
        let signatures = members
            .iter()
            .map(|c| {
                bsla_core::export_text::signature_description(
                    input.head,
                    input.base.map(|(s, _)| s),
                    input.diff,
                    c,
                )
            })
            .collect::<Vec<_>>();
        *hidden_signatures += signatures
            .iter()
            .enumerate()
            .filter(|(i, s)| s.is_some() && (!show_signatures || *i >= limit))
            .count();
        let entries = names
            .iter()
            .zip(&signatures)
            .map(|(name, signature)| {
                if show_signatures && members.len() > 1 {
                    signature
                        .as_ref()
                        .map_or_else(|| name.clone(), |s| format!("{name} ({s})"))
                } else {
                    name.clone()
                }
            })
            .collect::<Vec<_>>();
        let signature = if show_signatures && members.len() == 1 {
            signatures[0]
                .as_ref()
                .map_or_else(String::new, |s| format!("; {s}"))
        } else {
            String::new()
        };
        let mut calls = format!("call sites in base: {base}");
        if tests > 0 {
            calls = format!("{calls}, in tests: {tests}");
        }
        if head > 0 {
            calls = format!("{calls}, in head: {head}, in tests: {head_tests}");
        }
        Some(format!(
            "{verb} {count} {noun}{moved}: {}; {calls}{signature}",
            short_list(&entries, limit)
        ))
    }
}

fn api_message(
    input: &RuleInput<'_>,
    module: &ModuleKey,
    changes: &[&ExportChange],
    renamed: Option<&Renamed>,
    labels: &bsla_core::label::LabelContext,
) -> String {
    let api = ApiText {
        input,
        module,
        changes,
        renamed,
        labels,
    };
    let public_methods = input
        .diff
        .into_iter()
        .flat_map(|d| &d.exports_changed)
        .filter(|c| &c.module == module && c.public)
        .map(|c| name::fold(&c.method))
        .collect::<BTreeSet<_>>()
        .len();
    let intro = renamed.map_or_else(
        || format!("Breaking public interface change in {}: ", inline_code(&labels.module(module))),
        |r| format!("Breaking public interface change: module renamed from {} to {}. Public methods: {public_methods}. Old qualified names are no longer available. ",
            inline_code(&labels.module(&r.from)), inline_code(&labels.module(&r.to))),
    );
    // Renames and method moves mention old qualified names.
    // Match the pronoun to those names.
    let old_names = renamed.is_some() || changes.iter().any(|c| c.change == ExportChangeKind::Moved);
    let clients = if renamed.is_some() || changes.iter().any(|c| c.public && c.callers_head.is_empty()) {
        clients_note(changes.len(), old_names)
    } else {
        String::new()
    };
    let budget = comment_text_budget(
        input.settings.rules.get("api-break") == Some(&RuleLevel::Block),
        Some(API_ADVICE),
    );
    // Drop signature pairs before reducing each group to a single name.
    for (limit, show_signatures) in [(3, true), (3, false), (2, false), (1, false)] {
        let mut hidden_signatures = 0;
        let groups: Vec<_> = [
            ExportChangeKind::Removed,
            ExportChangeKind::ExportRemoved,
            ExportChangeKind::Moved,
            ExportChangeKind::SignatureChanged,
        ]
        .iter()
        .filter_map(|kind| api.group(kind, limit, show_signatures, &mut hidden_signatures))
        .collect();
        let mut text = if groups.is_empty() {
            format!("{}{clients}", intro.trim_end())
        } else if renamed.is_some() {
            format!(
                "{}; {}.{clients}",
                intro.trim_end().trim_end_matches('.'),
                groups.join("; ")
            )
        } else {
            format!("{intro}{}.{clients}", groups.join("; "))
        };
        if hidden_signatures > 0 {
            text = format!(
                "{text} See the architecture map for signatures of {hidden_signatures} {}{}.",
                if show_signatures { "more " } else { "" },
                counted_word(hidden_signatures, ["declaration", "declarations"])
            );
        }
        if text.chars().count() <= budget || limit == 1 {
            return text;
        }
    }
    String::new()
}

pub(super) fn api_break(change: &ExportChange) -> bool {
    match change.change {
        ExportChangeKind::Removed | ExportChangeKind::ExportRemoved => {
            change.public && change.callers_head.is_empty()
        }
        ExportChangeKind::Moved => change.public,
        ExportChangeKind::SignatureChanged => {
            change.compatibility == Compatibility::Incompatible
                && (change.public || !change.callers_head.is_empty())
        }
        _ => false,
    }
}

pub(super) fn evaluate(input: &RuleInput<'_>, out: &mut Findings<'_>) {
    let (Some(diff), Some(_)) = (input.diff, input.base) else {
        return;
    };
    let mut modules: BTreeMap<&ModuleKey, Vec<&ExportChange>> = BTreeMap::new();
    for change in &diff.exports_changed {
        if api_break(change) {
            modules.entry(&change.module).or_default().push(change);
        }
    }
    for (module, mut changes) in modules {
        changes.sort_by(|a, b| name::fold(&a.method).cmp(&name::fold(&b.method)).then(a.cmp(b)));
        let renamed = diff.modules_renamed.iter().find(|r| &r.from == module);
        let mut item = finding(
            "api-break",
            Some(module.clone()),
            api_message(input, module, &changes, renamed, &out.labels),
        );
        item.title = "breaking public interface change".into();
        item.advice = Some(API_ADVICE.into());
        item.sites = group_sites(&changes, true);
        out.push(item);
    }
    for change in &diff.hooks_changed {
        let replaces = change.head.kind == HookKind::Around
            && !change.head.proceeds
            && change.base.as_ref().is_none_or(|base| {
                base.kind != HookKind::Around || base.proceeds || !base.same_target(&change.head)
            });
        let modifies = matches!(change.head.kind, HookKind::Around | HookKind::ChangeAndValidate)
            && change
                .base
                .as_ref()
                .is_none_or(|base| base.kind != change.head.kind || !base.same_target(&change.head));
        let replaces = replaces && out.enabled("hook-replace");
        let rule = if replaces {
            "hook-replace"
        } else if modifies {
            "hook-modifying"
        } else {
            continue;
        };
        let target = change.head.target.as_deref().unwrap_or("unspecified");
        let name = inline_code(&out.labels.method(&change.module, &change.method));
        let target = inline_code(&out.labels.method(&change.module, target));
        let annotation = inline_code(if change.head.kind == HookKind::Around {
            "&Around"
        } else {
            "&ChangeAndValidate"
        });
        let mut item = finding(
            rule,
            Some(change.module.clone()),
            if replaces {
                format!(
                    "Interceptor {name} (line {}) fully replaces standard method {target}: {} without ProceedWithCall.",
                    change.line,
                    inline_code("&Around")
                )
            } else {
                format!(
                    "New modifying interceptor {name} (line {}): {annotation} for standard method {target}.",
                    change.line
                )
            },
        );
        item.title = if replaces {
            "standard behavior fully replaced"
        } else {
            "modifying interceptor added"
        }
        .into();
        item.advice = Some(if replaces {"check whether a full replacement is necessary and compatible with standard configuration updates."} else {"check this interceptor when updating the standard configuration."}.into());
        if let Some(module) = input.head.modules.iter().find(|m| m.key == change.module) {
            item.sites.push(SiteRef {
                file: module.path.clone(),
                line: change.line,
            });
        }
        out.push(item);
    }
    out.check(
        input,
        "api-break",
        "No breaking public interface changes.",
        &["api-break"],
        true,
    );
    out.check(
        input,
        "hook-replace",
        "No new interceptors fully replace a standard method.",
        &["hook-replace"],
        true,
    );
}

// Count shared branch calls once while preserving physical multiplicity.
fn group_sites(changes: &[&ExportChange], head: bool) -> Vec<SiteRef> {
    let mut places: BTreeMap<(String, SiteRef), usize> = BTreeMap::new();
    for change in changes {
        let mut counts: BTreeMap<SiteRef, usize> = BTreeMap::new();
        for site in if head {
            &change.callers_head
        } else {
            &change.callers_base
        } {
            *counts.entry(site.clone()).or_default() += 1;
        }
        for (site, count) in counts {
            let current = places.entry((name::fold(&change.method), site)).or_default();
            *current = (*current).max(count);
        }
    }
    places
        .into_iter()
        .flat_map(|((_, site), count)| std::iter::repeat_n(site, count))
        .collect()
}
