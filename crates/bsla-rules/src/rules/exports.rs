use super::*;

pub(super) fn evaluate(input: &RuleInput<'_>, out: &mut Findings<'_>) {
    for metric in &input.head_metrics.modules {
        let Some(module) = input.head.modules.iter().find(|m| m.key == metric.module) else {
            continue;
        };
        if out.enabled("unused-export")
            && module.role == ProjectRole::Production
            && matches!(module.kind, ModuleKind::CommonModule | ModuleKind::ManagerModule)
        {
            for unused in &metric.unused_exports {
                if unused.state == UnusedState::InternalOnly
                    || previous_export(input, &module.key, &unused.method)
                {
                    continue;
                }
                let Some(method) = module
                    .methods
                    .iter()
                    .find(|m| name::eq(&m.name, &unused.method) && m.export && !m.extension_hook)
                else {
                    continue;
                };
                if input.settings.public_api.iter().any(|pattern| {
                    mask::Mask::new(pattern).matches(&format!("{}.{}", module.name, method.name))
                }) {
                    continue;
                }
                let state = match unused.state {
                    UnusedState::NoCalls => "has no calls",
                    UnusedState::TestsOnly => "is called only from tests",
                    UnusedState::InternalOnly => continue,
                };
                let subject = if input.base.is_some() {
                    "New exported method"
                } else {
                    "Exported method"
                };
                let mut item = finding(
                    "unused-export",
                    Some(module.key.clone()),
                    format!(
                        "{subject} {} (line {}) {state}. Export may be unnecessary.",
                        inline_code(&out.labels.method(&module.key, &method.name)),
                        method.name_line
                    ),
                );
                if input.base.is_none() {
                    item.title = "exported method without production calls".into();
                }
                item.sites.push(SiteRef {
                    file: module.path.clone(),
                    line: method.name_line,
                });
                out.push(item);
            }
        }
    }
    if let (Some(diff), Some((_base, _))) = (input.diff, input.base) {
        if out.enabled("export-changed") {
            for change in &diff.exports_changed {
                if compat::api_break(change)
                    || !match change.change {
                        ExportChangeKind::Removed
                        | ExportChangeKind::ExportRemoved
                        | ExportChangeKind::Moved => true,
                        ExportChangeKind::Added => change.public,
                        _ => !change.callers_head.is_empty(),
                    }
                    || (change.callers_base.is_empty()
                        && change.callers_head.is_empty()
                        && change.change != ExportChangeKind::Added)
                {
                    continue;
                }
                let mut item = finding(
                    "export-changed",
                    Some(change.module.clone()),
                    bsla_core::export_text::message(
                        input.head,
                        input.base.map(|(s, _)| s),
                        input.diff,
                        change,
                        &out.labels,
                    ),
                );
                if change.change == ExportChangeKind::Added {
                    item.title = "public interface expanded".into();
                }
                item.sites = change.callers_head.clone();
                out.push(item);
            }
        }
    }
}
