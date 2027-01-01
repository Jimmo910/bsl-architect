use bsla_core::{
    Report,
    label::{LabelContext, inline_code},
    name,
};
use std::collections::BTreeMap;

pub(super) fn summary(report: &Report) -> Vec<String> {
    let b = &report.head_metrics.boundaries;
    let mut lines = vec![
        format!(
            "Internal exported methods: call sites {}, from tests {}, allowed by family or component {}, possible violations {}.",
            b.private_calls.len(),
            b.private_calls.iter().filter(|c| c.test).count(),
            b.private_calls
                .iter()
                .filter(|c| !c.test && c.exempt.is_some())
                .count(),
            b.private_calls
                .iter()
                .filter(|c| !c.test && c.exempt.is_none())
                .count()
        ),
        format!(
            "Internal modules of the base configuration: call sites {}, allowed by settings {}, from tests {}.",
            b.external_internal.len(),
            b.external_internal.iter().filter(|c| c.exempt.is_some()).count(),
            b.external_internal.iter().filter(|c| c.test).count()
        ),
        format!(
            "Overridable modules: {}, unrelated incoming calls: {}, outgoing call sites: {}, invalid methods: {}.",
            b.overridable_modules.len(),
            b.overridable_calls.len(),
            b.overridable_dependencies.len(),
            b.overridable_shape.len()
        ),
        format!(
            "Exported methods outside interface regions: {}.",
            b.exports_outside_api.len()
        ),
    ];
    let labels = LabelContext::new(&report.head, report.base.as_ref());
    let mut counts = BTreeMap::new();
    for entry in &b.exports_outside_api {
        *counts.entry(&entry.module).or_insert(0_usize) += 1;
    }
    let mut modules: Vec<_> = counts
        .into_iter()
        .map(|(key, count)| (labels.module(key), count))
        .collect();
    modules.sort_by_key(|(label, _)| (name::fold(label), label.clone()));
    lines.extend(super::listing(
        "Exports outside the interface by module:",
        modules
            .iter()
            .map(|(label, count)| format!("{} - {count}.", inline_code(label)))
            .collect(),
    ));
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use bsla_core::*;

    #[test]
    fn hidden_module_counts_use_english_plurals() {
        for (hidden, word) in [
            (1, "module"),
            (2, "modules"),
            (5, "modules"),
            (11, "modules"),
            (21, "modules"),
        ] {
            let mut report = Report::default();
            report.head_metrics.boundaries.exports_outside_api = (0..hidden + 5)
                .map(|i| BoundaryMethod {
                    module: ModuleKey::new("П", &format!("CommonModule.Модуль{i}"), None),
                    ..Default::default()
                })
                .collect();
            assert_eq!(
                summary(&report)[10],
                format!("- and {hidden} more - see the full architecture map")
            );
            assert_eq!(
                bsla_core::boundaries::counted_word(hidden, ["module", "modules"]),
                word
            );
        }
    }

    #[test]
    fn summary_counts_each_kind_and_separates_tests_and_exemptions() {
        let mut report = Report::default();
        report.head_metrics.boundaries = BoundaryReport {
            private_calls: vec![
                BoundaryCall::default(),
                BoundaryCall {
                    test: true,
                    ..Default::default()
                },
                BoundaryCall {
                    exempt: Some("component".into()),
                    ..Default::default()
                },
            ],
            external_internal: vec![
                ExternalBoundaryCall::default(),
                ExternalBoundaryCall {
                    test: true,
                    ..Default::default()
                },
                ExternalBoundaryCall {
                    exempt: Some("allowed".into()),
                    ..Default::default()
                },
            ],
            overridable_modules: vec![ModuleKey::new("П", "CommonModule.ОбменПереопределяемый", None)],
            overridable_calls: vec![BoundaryCall::default()],
            overridable_dependencies: vec![BoundaryCall::default(), BoundaryCall::default()],
            overridable_shape: vec![BoundaryMethod::default()],
            exports_outside_api: vec![
                BoundaryMethod {
                    module: ModuleKey::new("П", "CommonModule.Обмен", None),
                    ..Default::default()
                };
                2
            ],
        };
        assert_eq!(
            summary(&report),
            vec![
                "Internal exported methods: call sites 3, from tests 1, allowed by family or component 1, possible violations 1.",
                "Internal modules of the base configuration: call sites 3, allowed by settings 1, from tests 1.",
                "Overridable modules: 1, unrelated incoming calls: 1, outgoing call sites: 2, invalid methods: 1.",
                "Exported methods outside interface regions: 2.",
                "Exports outside the interface by module:",
                "- `Обмен` - 2.",
            ]
        );
    }

    #[test]
    fn module_export_counts_use_shared_labels_and_keep_ten_line_limit() {
        let mut report = Report::default();
        report.head_metrics.boundaries.exports_outside_api = (0..7)
            .flat_map(|i| {
                vec![
                    BoundaryMethod {
                        module: ModuleKey::new("П", &format!("Document.Заказ{i}"), Some("ManagerModule")),
                        ..Default::default()
                    };
                    i + 1
                ]
            })
            .collect();
        let lines = summary(&report);
        assert_eq!(lines.len(), 11);
        assert_eq!(lines[3], "Exported methods outside interface regions: 28.");
        assert_eq!(lines[5], "- `Document.Заказ0/Manager` - 1.");
        assert_eq!(lines[9], "- `Document.Заказ4/Manager` - 5.");
        assert_eq!(lines[10], "- and 2 more - see the full architecture map");
    }
}
