use super::*;

pub(super) fn evaluate(input: &RuleInput<'_>, out: &mut Findings<'_>) {
    if let (Some(diff), Some((base, _))) = (input.diff, input.base) {
        if out.enabled("removed-call") {
            let mut groups: BTreeMap<_, Vec<&RemovedCall>> = BTreeMap::new();
            for call in &diff.removed_calls {
                let method = if call.kind == RemovedKind::Module {
                    String::new()
                } else {
                    name::fold(&call.method)
                };
                groups
                    .entry((call.kind.clone(), removed_target(base, call), method))
                    .or_default()
                    .push(call);
            }
            for ((kind, target_module, _), mut calls) in groups {
                calls.sort();
                let first = calls[0];
                let noun = if kind == RemovedKind::Module {
                    "module"
                } else {
                    "method"
                };
                let key = match target_module {
                    RemovedTarget::Known(key) => Some(key),
                    RemovedTarget::Unknown { .. } => None,
                };
                let label_key = key
                    .clone()
                    .unwrap_or_else(|| ModuleKey::new(first.from_module.project(), &first.module, None));
                let target = if kind == RemovedKind::Module {
                    format!("Module {}", inline_code(&out.labels.module(&label_key)))
                } else {
                    inline_code(&out.labels.method(&label_key, &first.method))
                };
                let mut item = finding(
                    "removed-call",
                    key,
                    if kind == RemovedKind::ExportRemoved {
                        format!("This MR stops exporting {target}, but other modules still call it:")
                    } else {
                        format!("This MR removes or renames {target}, but these calls remain:")
                    },
                );
                let places = bsla_core::boundaries::counted_word(calls.len(), ["call site", "call sites"]);
                item.title = if kind == RemovedKind::ExportRemoved {
                    format!(
                        "method still called after export removal ({} {places})",
                        calls.len()
                    )
                } else {
                    format!("removed {noun} still called ({} {places})", calls.len())
                };
                item.advice = Some(if kind == RemovedKind::ExportRemoved {
                    "restore Export or fix these calls.".into()
                } else {
                    format!("restore the {noun} or fix these calls.")
                });
                item.sites = calls
                    .iter()
                    .map(|call| SiteRef {
                        file: call.file.clone(),
                        line: call.line,
                    })
                    .collect();
                out.push(item);
            }
        }
    }
    out.check(
        input,
        "removed-call",
        "No calls to removed methods or modules.",
        &["removed-call"],
        true,
    );
}
