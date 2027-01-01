use bsla_core::{
    label::{LabelContext, inline_code},
    *,
};
pub(super) fn summary(report: &Report) -> Vec<String> {
    let stats = &report.head_metrics.hooks;
    let labels = LabelContext::new(&report.head, report.base.as_ref());
    // Render annotations as code as in hook-replace and hook-modifying.
    let around = inline_code("&Around");
    let mut rows = vec![format!(
        "Interceptors (including tests): {} {}, {} {}, {around} {}, {} {}. {around} without ProceedWithCall: {}.",
        inline_code("&Before"),
        stats.before,
        inline_code("&After"),
        stats.after,
        stats.around,
        inline_code("&ChangeAndValidate"),
        stats.change_and_validate,
        stats.around_without_proceed.len()
    )];
    rows.extend(super::listing(
        "Complete overrides of standard behavior:",
        stats
            .around_without_proceed
            .iter()
            .map(|hook| {
                format!(
                    "{} (line {}): {around} without ProceedWithCall.",
                    inline_code(&labels.method(&hook.module, &hook.method)),
                    hook.line
                )
            })
            .collect(),
    ));
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replacements_use_the_shared_document_label_in_project_summary() {
        let key = ModuleKey::new("Рабочий", "Document.Заказ", Some("ManagerModule"));
        let report = Report {
            head: Snapshot {
                modules: vec![Module {
                    key: key.clone(),
                    project: "Рабочий".into(),
                    owner: "Document.Заказ".into(),
                    name: "Document.Заказ/ManagerModule".into(),
                    kind: ModuleKind::ManagerModule,
                    part: Some("ManagerModule".into()),
                    ..Default::default()
                }],
                ..Default::default()
            },
            head_metrics: GraphMetrics {
                hooks: HookStats {
                    before: 1,
                    after: 2,
                    around: 3,
                    change_and_validate: 4,
                    around_without_proceed: vec![HookChange {
                        module: key,
                        method: "Подмена".into(),
                        line: 7,
                        base: None,
                        head: HookState {
                            kind: HookKind::Around,
                            target: Some("типовой".into()),
                            proceeds: false,
                        },
                    }],
                },
                ..Default::default()
            },
            ..Default::default()
        };
        assert_eq!(
            summary(&report),
            vec![
                "Interceptors (including tests): `&Before` 1, `&After` 2, `&Around` 3, `&ChangeAndValidate` 4. `&Around` without ProceedWithCall: 1.",
                "Complete overrides of standard behavior:",
                "- `Document.Заказ/Manager.Подмена` (line 7): `&Around` without ProceedWithCall.",
            ]
        );
        assert_eq!(
            summary(&Report::default()),
            vec![
                "Interceptors (including tests): `&Before` 0, `&After` 0, `&Around` 0, `&ChangeAndValidate` 0. `&Around` without ProceedWithCall: 0."
            ]
        );
    }
}
