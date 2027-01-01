//! Shared export change text using declaration locations from DiffResult.
use crate::label::{LabelContext, inline_code};
use crate::*;

/// Describe a single change for both the rule and the MR comment.
pub fn message(
    head: &Snapshot,
    base: Option<&Snapshot>,
    diff: Option<&DiffResult>,
    change: &ExportChange,
    labels: &LabelContext,
) -> String {
    let description = match change.change {
        ExportChangeKind::Removed => "removed",
        ExportChangeKind::ExportRemoved => "no longer exported",
        ExportChangeKind::Added => "public interface expanded",
        ExportChangeKind::Moved => "moved",
        ExportChangeKind::SignatureChanged => "signature changed",
        ExportChangeKind::BodyChanged => "only the body changed",
    };
    let description = if change.change == ExportChangeKind::SignatureChanged {
        let class = match change.compatibility {
            Compatibility::Compatible => " (compatible)",
            Compatibility::Incompatible => " (incompatible)",
            _ => "",
        };
        signature_description(head, base, diff, change).map_or_else(
            || format!("{description}{class}"),
            |signature| format!("{description}{class}; {signature}"),
        )
    } else {
        description.to_string()
    };

    let render = |description: &str| {
        format!(
            "Exported method {}: {description}. Call sites in base: {} (tests: {}), in head: {} (tests: {}).",
            inline_code(&labels.method(&change.module, &change.method)),
            change.callers_base.len(),
            test_sites(base, &change.callers_base),
            change.callers_head.len(),
            test_sites(Some(head), &change.callers_head)
        )
    };
    let text = render(&description);
    if text.chars().count() > crate::boundaries::FINDING_TEXT_LIMIT
        && change.change == ExportChangeKind::SignatureChanged
    {
        let class = if change.compatibility == Compatibility::Compatible {
            "compatible"
        } else {
            "incompatible"
        };
        render(&format!(
            "signature changed ({class}), see the architecture map for signatures"
        ))
    } else {
        text
    }
}

/// Count test sites on the selected side of the comparison.
pub fn test_sites(snapshot: Option<&Snapshot>, sites: &[SiteRef]) -> usize {
    sites
        .iter()
        .filter(|site| {
            snapshot.is_some_and(|s| {
                s.modules
                    .iter()
                    .any(|m| m.path == site.file && m.role == ProjectRole::Test)
            })
        })
        .count()
}

/// Format both signatures from their declaration locations.
pub fn signature_description(
    head: &Snapshot,
    base: Option<&Snapshot>,
    diff: Option<&DiffResult>,
    change: &ExportChange,
) -> Option<String> {
    let base = base
        .and_then(|base| base.modules.iter().find(|m| m.key == change.module))
        .and_then(|m| {
            m.methods
                .iter()
                .find(|m| name::eq(&m.name, &change.method) && change.base_line == Some(m.name_line))
        });
    let head_module = diff
        .and_then(|d| d.modules_renamed.iter().find(|r| r.from == change.module))
        .map_or(&change.module, |r| &r.to);
    let head = head.modules.iter().find(|m| &m.key == head_module).and_then(|m| {
        m.methods
            .iter()
            .find(|m| name::eq(&m.name, &change.method) && change.head_line == Some(m.name_line))
    });
    let signature = |method: &Method| {
        let params = method
            .parameters
            .iter()
            .map(|p| {
                format!(
                    "{}{}{}",
                    if p.by_value { "Val " } else { "" },
                    p.name,
                    p.default
                        .as_ref()
                        .map_or_else(String::new, |v| format!(" = {}", v.replace('\n', " ")))
                )
            })
            .collect::<Vec<_>>()
            .join(", ");
        format!(
            "{}{}({params}){}",
            if method.is_async { "Async " } else { "" },
            if method.kind == MethodKind::Function {
                "Function"
            } else {
                "Procedure"
            },
            if method.export { " Export" } else { "" }
        )
    };
    match (base, head) {
        (Some(base), Some(head)) => Some(format!(
            "before: {}, after: {}",
            inline_code(&signature(base)),
            inline_code(&signature(head))
        )),
        _ => None,
    }
}

/// Method name for an item that already identifies the module.
pub fn method_name(labels: &LabelContext, module: &ModuleKey, method: &str) -> String {
    let full = labels.method(module, method);
    full.strip_prefix(&format!("{}.", labels.module(module)))
        .unwrap_or(&full)
        .to_string()
}

#[cfg(test)]
mod text_render_tests {
    use super::*;

    #[test]
    fn long_signatures_are_removed_before_revision_call_counts() {
        let key = ModuleKey::new("П", "CommonModule.Расчёты", None);
        let method = Method {
            name: "Итог".into(),
            name_line: 1,
            export: true,
            parameters: (0..12)
                .map(|i| Param {
                    name: format!("Параметр{i}"),
                    by_value: false,
                    default: Some("Неопределено".into()),
                })
                .collect(),
            ..Default::default()
        };
        let base = Snapshot {
            modules: vec![Module {
                key: key.clone(),
                name: "Расчёты".into(),
                kind: ModuleKind::CommonModule,
                methods: vec![method],
                ..Default::default()
            }],
            ..Default::default()
        };
        let mut head = base.clone();
        head.modules[0].methods[0].parameters[0].default = Some("Истина".into());
        let change = ExportChange {
            module: key,
            method: "Итог".into(),
            base_line: Some(1),
            head_line: Some(1),
            change: ExportChangeKind::SignatureChanged,
            compatibility: Compatibility::Compatible,
            callers_base: vec![
                SiteRef {
                    file: "Вызовы.bsl".into(),
                    line: 1
                };
                3
            ],
            callers_head: vec![
                SiteRef {
                    file: "Вызовы.bsl".into(),
                    line: 1
                };
                5
            ],
            ..Default::default()
        };
        let labels = LabelContext::new(&head, Some(&base));
        assert_eq!(
            message(&head, Some(&base), None, &change, &labels),
            "Exported method `Расчёты.Итог`: signature changed (compatible), see the architecture map for signatures. Call sites in base: 3 (tests: 0), in head: 5 (tests: 0)."
        );
        head.modules[0].methods[0].parameters.clear();
        let mut short = base;
        short.modules[0].methods[0].parameters.clear();
        assert!(
            message(&head, Some(&short), None, &change, &labels)
                .contains("before: `Procedure() Export`, after: `Procedure() Export`")
        );
    }
}
