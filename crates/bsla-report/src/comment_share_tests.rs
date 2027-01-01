//! Subsystem quality samples with and without interface usage shares.
//! Check how those shares appear in findings and summaries.
use super::*;

/// Populate every summary list with many entries and include eight
/// unplaced objects with the same hint.
pub(super) fn quality_sample(mode: ReportMode) -> Report {
    let diff = mode == ReportMode::Diff;
    let mut report = Report {
        mode,
        base: diff.then(Snapshot::default),
        diff: diff.then(DiffResult::default),
        ..Default::default()
    };
    report.head.projects.push(Project {
        name: "Рабочий".into(),
        ..Default::default()
    });
    fill_components(&mut report.head_metrics.components);
    for i in 0..8 {
        add_unplaced_query(&mut report, i, diff);
    }
    if diff {
        report.findings.extend(cohesion_and_suggestion_findings());
    }
    report.history = Some(quality_history());
    report
}

fn quality_object(name: &str) -> String {
    format!("Рабочий:CommonModule.{name}")
}

fn quality_user(name: &str) -> GroupUser {
    GroupUser {
        component: ComponentKey::new("Рабочий", name),
        sites: 1,
    }
}

/// Eight mixed subsystems with a high module share and seven suggestions.
fn fill_components(quality: &mut ComponentsReport) {
    quality.components = (0..8)
        .map(|i| ComponentMetrics {
            key: ComponentKey::new("Рабочий", &format!("Продажи{i}")),
            objects: 4,
            mixed: true,
            dump: true,
            share: 0.4625,
            groups: vec![
                vec![
                    quality_object(&format!("Цены{i}")),
                    quality_object(&format!("Скидки{i}")),
                ],
                vec![
                    quality_object(&format!("Отгрузка{i}")),
                    quality_object(&format!("Склад{i}")),
                ],
            ],
            group_users: vec![
                ["Касса", "Склад", "Закупки", "Финансы"]
                    .map(quality_user)
                    .to_vec(),
                vec![quality_user("Доставка")],
            ],
            ..Default::default()
        })
        .collect();
    quality.suggestions = (0..7)
        .map(|i| SubsystemSuggestion {
            name: format!("Группа{i}"),
            objects: (0..6)
                .map(|j| quality_object(&format!("Группа{i}Часть{j}")))
                .collect(),
            shared_callers: 2,
            ..Default::default()
        })
        .collect();
}

/// One of eight container-only objects named "Заплаты{i}" with a group hint.
fn add_unplaced_query(report: &mut Report, i: u32, diff: bool) {
    let name = format!("Заплаты{i}");
    let quality = &mut report.head_metrics.components;
    quality.placements.push(ObjectPlacement {
        object: quality_object(&name),
        containers: vec![ComponentKey::new("Рабочий", "Корень")],
        placement: Placement::ContainerOnly,
        ..Default::default()
    });
    quality.unplaced.push(UnplacedObject {
        object: quality_object(&name),
        placement: Placement::ContainerOnly,
        hint: Some(PlacementHint {
            target: "Заплаты".into(),
            kind: PlacementHintKind::Suggested,
            basis: HintBasis::Group,
            sites: i,
        }),
    });
    if diff {
        report.findings.push(Finding {
            rule: "no-subsystem".into(),
            level: Level::Warn,
            module: Some(ModuleKey::new("Рабочий", &format!("CommonModule.{name}"), None)),
            title: "new object without a functional subsystem".into(),
            message: format!(
                "New object `{name}` is assigned only to the parent subsystem `Корень`, not to its children. Hint: create subsystem `Заплаты` for this placement (belongs to the suggested group)."
            ),
            advice: Some("add the object to a suitable functional subsystem.".into()),
            ..Default::default()
        });
    }
}

fn cohesion_and_suggestion_findings() -> [Finding; 2] {
    [
        Finding {
            rule: "subsystem-cohesion".into(),
            level: Level::Warn,
            title: "subsystem gained unrelated parts".into(),
            message: "Subsystem `Продажи0`: subsystem gained unrelated parts. Parts: 2 objects (`Скидки0`, `Цены0`). Used by: `Касса` (2 of 10 subsystem interface methods), `Склад` (3 of 10), `Закупки` (1 of 10) and 1 more; 2 objects (`Отгрузка0`, `Склад0`). Used by: `Доставка` (4 of 10). Different subsystems use different parts. Consider separating them. Action: move the related part to a separate subsystem or remove the unrelated object.".into(),
            advice: None,
            ..Default::default()
        },
        Finding {
            rule: "subsystem-suggestion".into(),
            level: Level::Info,
            title: "new subsystem suggested".into(),
            message: "Suggested subsystem `Заплаты`: 8 objects (`Заплаты0`, `Заплаты1`, `Заплаты2` and 5 more), shared callers 13, internal call sites 0.".into(),
            advice: Some("check the suggested group and create a functional subsystem.".into()),
            ..Default::default()
        },
    ]
}

fn quality_history() -> HistoryInfo {
    HistoryInfo {
        since: "2025-12-04".into(),
        until: "2026-12-04".into(),
        ccp_inside_share: Some(0.125),
        component_pairs: vec![ComponentChangePair {
            a: ComponentKey::new("Рабочий", "Продажи0"),
            b: ComponentKey::new("Рабочий", "Продажи1"),
            shared: 5,
            degree: 0.625,
        }],
        pairs: vec![ChangePair {
            a: ModuleKey::new("Рабочий", "CommonModule.Заплаты0", None),
            b: ModuleKey::new("Рабочий", "CommonModule.Заплаты1", None),
            shared: 6,
            degree: 0.75,
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// Each subsystem exposes ten interface methods.
/// Each caller uses a different share.
pub(super) fn shared_quality_sample(mode: ReportMode) -> Report {
    let mut report = quality_sample(mode);
    let users = ["Касса", "Склад", "Закупки", "Финансы", "Доставка"];
    report.head_metrics.components.edges = (0..8)
        .flat_map(|i| {
            users
                .into_iter()
                .zip([2, 3, 1, 5, 4])
                .map(move |(from, used_methods)| ComponentEdge {
                    from: ComponentKey::new("Рабочий", from),
                    to: ComponentKey::new("Рабочий", &format!("Продажи{i}")),
                    interface_methods: 10,
                    used_methods,
                    ..Default::default()
                })
        })
        .collect();
    report
}

#[test]
fn quality_sample_prints_interface_shares_in_summary_and_in_the_finding() {
    let summary = crate::summary::families(&shared_quality_sample(ReportMode::Project));
    let record = "- `Продажи0`: part 1, 2 objects. Used by: `Касса` (2 of 10 subsystem interface methods), `Склад` (3 of 10), `Закупки` (1 of 10) and 1 more.";
    assert!(summary.contains(record), "{summary}");
    let diff = shared_quality_sample(ReportMode::Diff);
    let cohesion = diff
        .findings
        .iter()
        .find(|f| f.rule == "subsystem-cohesion")
        .unwrap();
    assert_eq!(cohesion.message.matches("subsystem interface methods").count(), 1);
    assert!(
        cohesion.message.contains("`Склад` (3 of 10)"),
        "{}",
        cohesion.message
    );
}
