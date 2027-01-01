//! New dependencies and increases in combined module metrics.
use super::*;
use bsla_core::boundaries::{decimal, ratio_percent, short_list, short_list_separated};
use bsla_core::mask::Mask;

fn metric<'a>(graph: &'a GraphMetrics, key: &ModuleKey) -> Option<&'a ModuleMetrics> {
    graph.modules.iter().find(|m| &m.module == key)
}

// Compare the exact ratio with the decimal threshold before rounding Instability.
fn exceeds_gap(from: &ModuleMetrics, to: &ModuleMetrics, gap: f64) -> bool {
    if from.instability.is_none()
        || to.instability.is_none()
        || !gap.is_finite()
        || !(0.0..=1.0).contains(&gap)
    {
        return false;
    }
    let a = u128::from(from.ce) + u128::from(from.ca_files);
    let b = u128::from(to.ce) + u128::from(to.ca_files);
    let denominator = a * b;
    if denominator == 0 {
        return false;
    }
    let Some(mut numerator) = (u128::from(to.ce) * a).checked_sub(u128::from(from.ce) * b) else {
        return false;
    };
    if gap == 0.0 {
        return numerator > 0;
    }
    let text = gap.to_string();
    for digit in text.bytes().filter(|ch| *ch != b'.') {
        let actual = numerator / denominator;
        let expected = u128::from(digit - b'0');
        if actual != expected {
            return actual > expected;
        }
        numerator = (numerator % denominator) * 10;
    }
    numerator > 0
}

fn instability(metric: &ModuleMetrics) -> String {
    metric.instability.map_or_else(|| "—".into(), |i| decimal(i, 2))
}

fn item(rule: &str, module: &ModuleKey, title: &str, message: String, advice: &str) -> Finding {
    Finding {
        rule: rule.into(),
        module: Some(module.clone()),
        title: title.into(),
        message,
        advice: Some(advice.into()),
        ..Default::default()
    }
}

fn excluded(input: &RuleInput<'_>, module: &Module) -> bool {
    input
        .settings
        .usage
        .exclude
        .iter()
        .any(|mask| Mask::new(mask).matches(&module.name))
}

/// Try three, two and one name per group before reducing the number of parts.
/// Include the remainder and `fixed` characters of surrounding text in the budget.
/// Take the first fit or fall back to truncation if a single part still exceeds it.
fn groups_text(metric: &ModuleMetrics, out: &Findings<'_>, fixed: usize) -> String {
    let variants = [(3, 3), (2, 3), (1, 3), (1, 2), (1, 1)];
    let mut text = String::new();
    for (limit, parts) in variants {
        let groups = metric
            .caller_groups
            .iter()
            .enumerate()
            .map(|(i, group)| {
                let mut callers = group
                    .callers
                    .iter()
                    .map(|key| inline_code(&out.labels.module(key)))
                    .collect::<Vec<_>>();
                let mut methods = group
                    .methods
                    .iter()
                    .map(|method| {
                        inline_code(&bsla_core::export_text::method_name(
                            &out.labels,
                            &metric.module,
                            method,
                        ))
                    })
                    .collect::<Vec<_>>();
                callers.sort_by_key(|s| name::fold(s));
                methods.sort_by_key(|s| name::fold(s));
                format!(
                    "part {}: methods {} ({}), callers {} ({}), group share: {}/{} ({})",
                    i + 1,
                    methods.len(),
                    short_list(&methods, limit),
                    callers.len(),
                    short_list(&callers, limit),
                    methods.len(),
                    metric.exports,
                    ratio_percent(group.methods.len() as u64, u64::from(metric.exports))
                )
            })
            .collect::<Vec<_>>();
        text = short_list_separated(&groups, parts, "; ");
        if fixed + text.chars().count() <= bsla_core::boundaries::FINDING_TEXT_LIMIT {
            break;
        }
    }
    text
}

/// Fit the part list to the entire export-usage finding budget.
fn usage_message(out: &Findings<'_>, key: &ModuleKey, metric: &ModuleMetrics) -> String {
    let head = format!(
        "{} expanded its interface. Production callers use {} {}: ",
        inline_code(&out.labels.module(key)),
        metric.caller_groups.len(),
        bsla_core::boundaries::counted_word(metric.caller_groups.len(), ["part", "parts"]),
    );
    // Count the final period.
    format!("{head}{}.", groups_text(metric, out, head.chars().count() + 1))
}

// Use only declaration locations from the shared matching pass.
fn new_exports<'a>(input: &RuleInput<'a>) -> Vec<(&'a Module, &'a Method)> {
    let (Some(diff), Some((base, _))) = (input.diff, input.base) else {
        return vec![];
    };
    let mut addresses: BTreeSet<_> = diff
        .methods_added
        .iter()
        .map(|m| (m.module.clone(), m.line, name::fold(&m.method)))
        .collect();
    for changed in &diff.methods_changed {
        let old = base
            .modules
            .iter()
            .find(|m| m.key == changed.base_module)
            .and_then(|m| {
                m.methods.iter().find(|method| {
                    method.name_line == changed.base_line && name::eq(&method.name, &changed.base_method)
                })
            });
        if old.is_some_and(|method| !method.export) {
            addresses.insert((changed.module.clone(), changed.line, name::fold(&changed.method)));
        }
    }
    addresses
        .into_iter()
        .filter_map(|(key, line, method_name)| {
            let module = input.head.modules.iter().find(|m| m.key == key)?;
            let method = module
                .methods
                .iter()
                .find(|m| m.name_line == line && name::fold(&m.name) == method_name && m.export)?;
            Some((module, method))
        })
        .collect()
}

fn head_key(diff: &DiffResult, key: &ModuleKey) -> ModuleKey {
    diff.modules_renamed
        .iter()
        .find(|r| &r.from == key)
        .map_or_else(|| key.clone(), |r| r.to.clone())
}

fn new_local_export(diff: &DiffResult, module: &ModuleKey, method: &Method) -> bool {
    let address = |key: &ModuleKey, line: u32, name: &str| {
        key == module && line == method.name_line && name::eq(name, &method.name)
    };
    diff.methods_added
        .iter()
        .any(|m| address(&m.module, m.line, &m.method))
        || diff
            .methods_changed
            .iter()
            .any(|m| address(&m.module, m.line, &m.method) && head_key(diff, &m.base_module) == *module)
}

/// Overload growth requires at least a tenth of `god_lines` in new lines, any export
/// growth or new outgoing dependencies. Cohesion alone does not qualify.
fn god_grew(input: &RuleInput<'_>, previous: &ModuleMetrics, current: &ModuleMetrics) -> bool {
    let line_step = (input.settings.thresholds.god_lines / 10).max(1);
    current.lines >= previous.lines.saturating_add(line_step)
        || current.exports > previous.exports
        || (current.ce > previous.ce
            && !super::coupling::new_dependencies(input, &current.module, previous, current).is_empty())
}

pub(super) fn evaluate(input: &RuleInput<'_>, out: &mut Findings<'_>) {
    let (Some(diff), Some((base, base_metrics))) = (input.diff, input.base) else {
        return;
    };
    for edge in &diff.edges_added {
        let (Some(from), Some(to)) = (
            metric(input.head_metrics, &edge.from),
            metric(input.head_metrics, &edge.to),
        ) else {
            continue;
        };
        if !input
            .head
            .modules
            .iter()
            .any(|m| m.key == edge.from && m.role == ProjectRole::Production)
            || !input
                .head
                .modules
                .iter()
                .any(|m| m.key == edge.to && m.role == ProjectRole::Production)
        {
            continue;
        }
        if exceeds_gap(from, to, input.settings.thresholds.sdp_gap)
            && diff.sites_added.iter().any(|site| {
                site.kind == EdgeKind::Call
                    && site.from_module.as_ref() == Some(&edge.from)
                    && matches!(&site.to, Target::Internal { module, .. } if module == &edge.to)
            })
        {
            let mut finding = item(
                "sdp",
                &edge.from,
                "stable module now depends on a less stable one",
                format!(
                    "{} now depends on {}. Instability: {} and {}. Changes to the less stable module may affect the stable one.",
                    inline_code(&out.labels.module(&edge.from)),
                    inline_code(&out.labels.module(&edge.to)),
                    instability(from),
                    instability(to)
                ),
                "check the dependency direction or extract a shared interface.",
            );
            finding.sites = diff
                .sites_added
                .iter()
                .filter(|site| {
                    site.kind == EdgeKind::Call
                        && site.from_module.as_ref() == Some(&edge.from)
                        && matches!(&site.to, Target::Internal { module, .. } if module == &edge.to)
                })
                .map(|site| SiteRef {
                    file: site.file.clone(),
                    line: site.line,
                })
                .collect();
            out.push(finding);
        }
    }
    let new_exports = new_exports(input);
    for current in &input.head_metrics.modules {
        let Some(module) = input.head.modules.iter().find(|m| m.key == current.module) else {
            continue;
        };
        let previous = previous_module(input, &module.key).and_then(|m| metric(base_metrics, &m.key));
        let inherited = previous.is_none()
            && diff.modules_split.iter().any(|split| {
                split.into.contains(&module.key) && metric(base_metrics, &split.from).is_some_and(|m| m.god)
            });
        if module.role == ProjectRole::Production
            && !inherited
            && current.god
            && previous.is_none_or(|old| !old.god || god_grew(input, old, current))
        {
            let (title, message) = if let Some(old) = previous {
                (
                    "overloaded module grew",
                    format!(
                        "{} is overloaded: lines {} → {}, exports {} → {}, Cohesion {} → {}, Outgoing coupling {} → {}. All four metrics reached their thresholds.",
                        inline_code(&out.labels.module(&module.key)),
                        old.lines,
                        current.lines,
                        old.exports,
                        current.exports,
                        old.lcom4,
                        current.lcom4,
                        old.ce,
                        current.ce
                    ),
                )
            } else {
                (
                    "new module is already overloaded",
                    format!(
                        "New module {} is overloaded: lines {}, exports {}, Cohesion {}, Outgoing coupling {}. All four metrics reached their thresholds.",
                        inline_code(&out.labels.module(&module.key)),
                        current.lines,
                        current.exports,
                        current.lcom4,
                        current.ce
                    ),
                )
            };
            out.push(item(
                "god-module",
                &module.key,
                title,
                message,
                "move independent responsibilities into separate modules.",
            ));
        }
        if module.role == ProjectRole::Production
            && !excluded(input, module)
            && current.exports >= input.settings.usage.min_exports
            && current.ca_files >= input.settings.usage.min_callers
            && current.caller_groups.len() >= 2
            && new_exports
                .iter()
                .any(|(m, method)| m.key == module.key && new_local_export(diff, &m.key, method))
        {
            out.push(item(
                "export-usage",
                &module.key,
                "exported interface grew for distinct caller groups",
                usage_message(out, &module.key, current),
                "consider a separate interface for each caller group.",
            ));
        }
    }
    for split in &diff.modules_split {
        let retained_key = head_key(diff, &split.from);
        let Some(module) = base
            .modules
            .iter()
            .find(|m| m.key == split.from && m.role == ProjectRole::Production)
        else {
            continue;
        };
        let Some(old) = metric(base_metrics, &split.from).filter(|m| m.caller_groups.len() >= 2) else {
            continue;
        };
        if excluded(input, module) {
            continue;
        }
        let mapping = old
            .caller_groups
            .iter()
            .enumerate()
            .map(|(i, group)| {
                let mut destinations = BTreeSet::new();
                for method in &group.methods {
                    for moved in diff
                        .methods_moved
                        .iter()
                        .filter(|m| m.from == split.from && name::eq(&m.method, method))
                    {
                        destinations.insert(moved.to.clone());
                    }
                    if !diff
                        .methods_moved
                        .iter()
                        .any(|m| m.from == split.from && name::eq(&m.method, method))
                        && input.head.modules.iter().any(|m| {
                            m.key == retained_key && m.methods.iter().any(|decl| name::eq(&decl.name, method))
                        })
                    {
                        destinations.insert(retained_key.clone());
                    }
                }
                let mut parts = destinations
                    .iter()
                    .map(|key| out.labels.module(key))
                    .collect::<Vec<_>>();
                parts.sort_by_key(|s| name::fold(s));
                let parts = parts.iter().map(|s| inline_code(s)).collect::<Vec<_>>();
                format!(
                    "part {} → {}",
                    i + 1,
                    if parts.is_empty() {
                        "no confirmed move".into()
                    } else {
                        short_list(&parts, 3)
                    }
                )
            })
            .collect::<Vec<_>>();
        let mapping = short_list_separated(&mapping, 3, "; ");
        let head = format!(
            "{} split into {} {}. Base groups: ",
            inline_code(&out.labels.module(&split.from)),
            split.into.len(),
            bsla_core::boundaries::counted_word(split.into.len(), ["module", "modules"]),
        );
        let tail = format!(". Split mapping: {mapping}.");
        out.push(item(
            "export-usage",
            &split.from,
            "compare the module split with caller groups",
            format!(
                "{head}{}{tail}",
                groups_text(old, out, head.chars().count() + tail.chars().count())
            ),
            "compare the split boundaries with the exports production callers use.",
        ));
    }
    for module in input.head.modules.iter().filter(|m| {
        m.role == ProjectRole::Production
            && m.kind == ModuleKind::CommonModule
            && m.common.as_ref().is_some_and(|c| c.server_call)
    }) {
        let privileged = if module.common.as_ref().is_some_and(|c| c.privileged) {
            " This module is privileged."
        } else {
            ""
        };
        let enabled = previous_module(input, &module.key)
            .is_some_and(|old| !old.common.as_ref().is_some_and(|c| c.server_call));
        let exports = module
            .methods
            .iter()
            .filter(|m| m.export)
            .map(|m| name::fold(&m.name))
            .collect::<BTreeSet<_>>()
            .len();
        if enabled && exports > 0 {
            out.push(item("server-api", &module.key, "server call enabled", format!(
                "Module {} now has the \"Server call\" flag. Exported methods available to clients: {}.{privileged} Check permissions and parameters on the server.",
                inline_code(&out.labels.module(&module.key)), exports),
                "check permissions and validate parameters before running server operations."));
            continue;
        }
        let mut addresses: BTreeSet<_> = new_exports
            .iter()
            .filter(|(m, _)| m.key == module.key)
            .map(|(_, m)| (m.name_line, name::fold(&m.name)))
            .collect();
        addresses.extend(
            diff.methods_renamed
                .iter()
                .filter(|p| p.module == module.key)
                .filter(|p| {
                    module
                        .methods
                        .iter()
                        .any(|m| m.export && m.name_line == p.line && name::eq(&m.name, &p.method))
                })
                .map(|p| (p.line, name::fold(&p.method))),
        );
        let mut existing: BTreeSet<_> = previous_module(input, &module.key)
            .filter(|old| old.common.as_ref().is_some_and(|c| c.server_call))
            .into_iter()
            .flat_map(|old| &old.methods)
            .filter(|m| m.export)
            .map(|m| name::fold(&m.name))
            .collect();
        for moved in diff.methods_moved.iter().filter(|m| m.to == module.key) {
            let old_server = base
                .modules
                .iter()
                .find(|m| m.key == moved.from)
                .is_some_and(|m| {
                    m.common.as_ref().is_some_and(|c| c.server_call)
                        && m.methods.iter().any(|decl| {
                            decl.name_line == moved.base_line
                                && decl.export
                                && name::eq(&decl.name, &moved.method)
                        })
                });
            if old_server {
                existing.insert(name::fold(&moved.to_method));
            }
            if !old_server {
                addresses.extend(
                    module
                        .methods
                        .iter()
                        .filter(|m| {
                            m.export && m.name_line == moved.line && name::eq(&m.name, &moved.to_method)
                        })
                        .map(|m| (m.name_line, name::fold(&m.name))),
                );
            }
        }
        // Local renames preserve server entry points through declaration matching.
        for pair in diff
            .methods_renamed
            .iter()
            .chain(&diff.methods_changed)
            .filter(|p| p.module == module.key)
        {
            if module
                .methods
                .iter()
                .any(|m| m.export && m.name_line == pair.line && name::eq(&m.name, &pair.method))
                && base.modules.iter().any(|old| {
                    old.key == pair.base_module
                        && old.common.as_ref().is_some_and(|c| c.server_call)
                        && old.methods.iter().any(|m| {
                            m.export && m.name_line == pair.base_line && name::eq(&m.name, &pair.base_method)
                        })
                })
            {
                existing.insert(name::fold(&pair.method));
            }
        }
        let mut names: BTreeSet<_> = addresses
            .into_iter()
            .map(|(_, name)| name)
            .filter(|name| !existing.contains(name))
            .collect();
        // Count one entry per name and use the first exported declaration site.
        for method in module
            .methods
            .iter()
            .filter(|m| m.export && names.remove(&name::fold(&m.name)))
        {
            let mut finding = item(
                "server-api",
                &module.key,
                "server entry point added",
                format!(
                    "New exported method {} is available to clients via a server call.{privileged} Check permissions and parameters on the server.",
                    inline_code(&out.labels.method(&module.key, &method.name))
                ),
                "check permissions and validate parameters before running server operations.",
            );
            finding.sites.push(SiteRef {
                file: module.path.clone(),
                line: method.name_line,
            });
            out.push(finding);
        }
    }
    out.check(
        input,
        "god-module",
        "No new overloaded modules.",
        &["god-module"],
        true,
    );
    out.check(
        input,
        "sdp",
        "No new dependencies from stable modules to less stable ones.",
        &["sdp"],
        true,
    );
}

#[cfg(test)]
mod tests;
