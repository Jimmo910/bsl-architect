//! Informational findings for added and changed declarations from bsla-diff.
use super::*;

pub(super) fn evaluate(input: &RuleInput<'_>, out: &mut Findings<'_>) {
    let (Some(diff), Some((base, _))) = (input.diff, input.base) else {
        return;
    };
    let threshold = input.settings.thresholds.server_calls;
    for metric in &input.head_metrics.modules {
        let Some(module) = input.head.modules.iter().find(|m| m.key == metric.module) else {
            continue;
        };
        if module.role != ProjectRole::Production {
            continue;
        }
        let callers = reference::CallerIndex::new(module);
        for calls in &metric.server_calls {
            let changed = diff.methods_added.iter().any(|m| {
                m.module == module.key && m.line == calls.line && name::eq(&m.method, &calls.method)
            }) || diff.methods_changed.iter().any(|m| {
                m.module == module.key && m.line == calls.line && name::eq(&m.method, &calls.method)
            });
            if changed && (calls.sites > threshold || calls.in_loop > 0) {
                let mut item = Finding {
                    rule: "server-calls".into(),
                    module: Some(module.key.clone()),
                    title: "client method calls the server multiple times".into(),
                    message: format!(
                        "Client method {} (line {}): server calls {}, in loops {}. Each call requires a server round trip (standard 487).",
                        inline_code(&out.labels.method(&module.key, &calls.method)),
                        calls.line,
                        calls.sites,
                        calls.in_loop
                    ),
                    advice: Some(
                        "combine requests by sending all the data and doing the work in one server call."
                            .into(),
                    ),
                    value: Some(calls.sites.into()),
                    threshold: Some(threshold.into()),
                    ..Default::default()
                };
                // Use head sites and determine new declarations from the diff alone.
                if let Some(method) = module
                    .methods
                    .iter()
                    .find(|m| m.name_line == calls.line && name::eq(&m.name, &calls.method))
                {
                    item.sites = input
                        .head
                        .edges
                        .iter()
                        .filter(|e| {
                            e.kind == EdgeKind::Call
                                && e.from_module.as_ref() == Some(&module.key)
                                && callers.method(e) == Some(method)
                                && reference::is_server_call(
                                    module,
                                    method,
                                    e,
                                    match &e.to {
                                        Target::Internal { module, .. } => {
                                            input.head.modules.iter().find(|m| &m.key == module)
                                        }
                                        Target::External { .. } => None,
                                    },
                                )
                        })
                        .map(|e| SiteRef {
                            file: e.file.clone(),
                            line: e.line,
                        })
                        .collect();
                }
                out.push(item);
            }
        }
    }
    for change in &diff.methods_changed {
        let Some(module) = input.head.modules.iter().find(|m| m.key == change.module) else {
            continue;
        };
        if module.role != ProjectRole::Production {
            continue;
        }
        let Some(method) = module
            .methods
            .iter()
            .find(|m| m.name_line == change.line && name::eq(&m.name, &change.method))
        else {
            continue;
        };
        let Some(previous) = base
            .modules
            .iter()
            .find(|m| m.key == change.base_module)
            .and_then(|m| {
                m.methods
                    .iter()
                    .find(|m| m.name_line == change.base_line && name::eq(&m.name, &change.base_method))
            })
        else {
            continue;
        };
        if previous.complexity > input.settings.thresholds.complexity
            && method.complexity > previous.complexity
        {
            out.push(Finding {
                rule: "complexity-growth".into(),
                module: Some(module.key.clone()),
                title: "complex method became more complex".into(),
                message: format!(
                    "Cyclomatic complexity of method {} (line {}) increased from {} to {}.",
                    inline_code(&out.labels.method(&module.key, &method.name)),
                    method.name_line,
                    previous.complexity,
                    method.complexity
                ),
                advice: Some("simplify branching or extract steps into separate methods.".into()),
                value: Some(method.complexity.into()),
                base_value: Some(previous.complexity.into()),
                threshold: Some(input.settings.thresholds.complexity.into()),
                ..Default::default()
            });
        }
    }
}

#[cfg(test)]
mod tests;
