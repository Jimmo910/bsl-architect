//! Coverage, component graph and contract violation summary.
use bsla_core::{
    Report, ReportMode, SubsystemCoverage,
    label::{LabelContext, inline_code},
};

/// Own object coverage line also used in CLI log checks.
pub fn coverage_summary(c: &SubsystemCoverage) -> String {
    format!(
        "Subsystems: own {}, components {}, containers {}. Objects: {} total, in own subsystems {}/{} ({}), in components {}, only in containers {}, only in adopted subsystems {}, unassigned {}.",
        c.subsystems,
        c.components,
        c.containers,
        c.objects,
        c.objects_in_own,
        c.objects,
        bsla_core::boundaries::ratio_percent(u64::from(c.objects_in_own), u64::from(c.objects)),
        c.objects_placed,
        c.objects_container_only,
        c.objects_adopted_only,
        c.objects_none
    )
}

pub(super) fn stderr_summary(report: &Report) -> String {
    if report.mode != ReportMode::Project {
        return String::new();
    }
    let rows = summary(report);
    let text = rows.join("\n");
    format!("{text}\n")
}
pub(super) fn summary(report: &Report) -> Vec<String> {
    let c = &report.head_metrics.components;
    let labels = LabelContext::new(&report.head, report.base.as_ref());
    let mut rows = vec![
        coverage_summary(&c.coverage),
        format!(
            "Components: {}, dependencies: {}, mutual pairs: {}, cycles: {}, contract violations: {}.",
            c.components.len(),
            c.edges.len(),
            c.mutual.len(),
            c.cycles.len(),
            c.contract_violations.len()
        ),
    ];
    rows.extend(super::listing(
        "Mutual subsystem dependencies:",
        c.mutual
            .iter()
            .map(|(a, b)| {
                format!(
                    "{} ↔ {}.",
                    inline_code(&labels.component(a)),
                    inline_code(&labels.component(b))
                )
            })
            .collect(),
    ));
    rows.extend(super::listing(
        "Subsystem cycles:",
        c.cycles
            .iter()
            .map(|cycle| {
                let mut names = cycle.iter().map(|key| labels.component(key)).collect::<Vec<_>>();
                names.sort_by_key(|s| bsla_core::name::fold(s));
                let names = names.iter().map(|s| inline_code(s)).collect::<Vec<_>>();
                format!("{}.", bsla_core::boundaries::short_list(&names, 3))
            })
            .collect(),
    ));
    rows.extend(super::listing(
        "Contract violations:",
        c.contract_violations
            .iter()
            .map(|v| {
                format!(
                    "Contract {}: {} calls {} (sites: {}).",
                    inline_code(&v.contract),
                    inline_code(&labels.module(&v.from)),
                    inline_code(&labels.module(&v.to)),
                    v.sites.len()
                )
            })
            .collect(),
    ));
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use bsla_core::*;
    #[test]
    fn component_summary_includes_counts_and_shared_module_labels() {
        let key = ModuleKey::new("Рабочий", "Document.Заказ", Some("ManagerModule"));
        let mut report = Report::default();
        report.head.modules.push(Module {
            key: key.clone(),
            project: "Рабочий".into(),
            kind: ModuleKind::ManagerModule,
            owner: "Document.Заказ".into(),
            part: Some("ManagerModule".into()),
            ..Default::default()
        });
        report.head_metrics.components.components.push(ComponentMetrics {
            key: ComponentKey::new("Рабочий", "А"),
            ..Default::default()
        });
        report
            .head_metrics
            .components
            .contract_violations
            .push(ContractViolation {
                contract: "Запрет".into(),
                from: key.clone(),
                to: key,
                sites: vec![
                    SiteRef {
                        file: "А.bsl".into(),
                        line: 2,
                    };
                    2
                ],
                ..Default::default()
            });
        let rows = summary(&report);
        assert_eq!(rows.len(), 4);
        assert_eq!(
            rows[1],
            "Components: 1, dependencies: 0, mutual pairs: 0, cycles: 0, contract violations: 1."
        );
        assert_eq!(
            rows[3],
            "- Contract `Запрет`: `Document.Заказ/Manager` calls `Document.Заказ/Manager` (sites: 2)."
        );
    }

    #[test]
    fn component_stderr_summary_caps_rows_and_only_describes_analyze() {
        let mut report = Report {
            mode: ReportMode::Project,
            ..Default::default()
        };
        report.head_metrics.components.mutual = (0..12)
            .map(|i| {
                (
                    ComponentKey::new("Рабочий", &format!("А{i:02}")),
                    ComponentKey::new("Рабочий", "Б"),
                )
            })
            .collect();
        let text = stderr_summary(&report);
        // Two count lines, heading, five pairs and a remainder.
        assert_eq!(text.lines().count(), 9);
        assert!(text.contains("`А04` ↔ `Б`."));
        assert!(!text.contains("`А05`"));
        assert!(text.ends_with("and 7 more - see the full architecture map\n"));
        for mode in [ReportMode::Diff, ReportMode::Query] {
            report.mode = mode;
            assert_eq!(stderr_summary(&report), "");
        }
    }
}

#[cfg(test)]
mod percentage_tests {
    use super::*;

    #[test]
    fn coverage_rounds_the_integer_ratio_at_the_half_tenth_boundary() {
        let text = coverage_summary(&SubsystemCoverage {
            objects: 80,
            objects_in_own: 23,
            ..Default::default()
        });
        assert!(text.contains("in own subsystems 23/80 (28.8%)"), "{text}");
    }
}

#[cfg(test)]
mod text_render_tests {
    use super::*;
    use bsla_core::*;

    #[test]
    fn cycle_list_selects_first_labels_after_case_folding() {
        let mut report = Report::default();
        report.head_metrics.components.cycles = vec![
            ["а", "Б", "в", "Г"]
                .map(|name| ComponentKey::new("П", name))
                .into(),
        ];
        let rows = summary(&report);
        assert_eq!(
            rows.last().map(String::as_str),
            Some("- `а`, `Б`, `в` and 1 more.")
        );
    }
}
