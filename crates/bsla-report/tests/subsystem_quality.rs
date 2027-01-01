#![allow(clippy::unwrap_used)]
#![forbid(unsafe_code)]
use bsla_core::*;
use bsla_report::{CommentOptions, render_comment};
fn scene() -> Report {
    let mut report = Report {
        mode: ReportMode::Diff,
        base: Some(Snapshot::default()),
        diff: Some(DiffResult::default()),
        ..Default::default()
    };
    report.head.projects.push(Project {
        name: "П".into(),
        ..Default::default()
    });
    for i in (0..8).rev() {
        let name = format!("Часть{i}");
        let object = format!("П:CommonModule.{name}");
        report.head_metrics.components.placements.push(ObjectPlacement {
            object: object.clone(),
            containers: vec![ComponentKey::new("П", "Корень")],
            placement: Placement::ContainerOnly,
            ..Default::default()
        });
        report.head_metrics.components.unplaced.push(UnplacedObject {
            object,
            hint: Some(PlacementHint {
                target: "Заплаты".into(),
                kind: PlacementHintKind::Suggested,
                sites: i,
                ..Default::default()
            }),
            ..Default::default()
        });
        report
            .head_metrics
            .components
            .unplaced
            .last_mut()
            .unwrap()
            .placement = Placement::ContainerOnly;
        report.findings.push(Finding {
            rule: "no-subsystem".into(),
            module: Some(ModuleKey::new("П", &format!("CommonModule.{name}"), None)),
            level: Level::Warn,
            message: format!("New object `{name}` is assigned only to the parent subsystem `Корень`."),
            ..Default::default()
        });
    }
    report
}
fn render(report: &Report) -> String {
    render_comment(
        report,
        &CommentOptions {
            max_chars: 60_000,
            artifacts_url: None,
        },
    )
}
#[test]
fn equal_unplaced_items_group_from_data_ignore_site_count_and_preserve_json() {
    let report = scene();
    let before = serde_json::to_value(&report).unwrap();
    let comment = render(&report);
    assert!(comment.contains("Findings to check: 1"), "{comment}");
    assert!(comment.contains("New objects (8): `Часть0`, `Часть1`, `Часть2` and 5 more are assigned only to the parent subsystem `Корень`, not to its children. Hint: create subsystem `Заплаты` for this placement (belongs to the suggested group)."));
    assert_eq!(comment.matches("Hint: create").count(), 1);
    assert_eq!(serde_json::to_value(&report).unwrap(), before);
    assert_eq!(report.findings.len(), 8);
}
#[test]
fn grouping_keeps_levels_placement_containers_target_kind_and_basis_separate() {
    for change in 0..7 {
        let mut report = scene();
        let object = &mut report.head_metrics.components.unplaced[0];
        match change {
            0 => report.findings[0].level = Level::Info,
            1 => object.placement = Placement::None,
            2 => {
                report.head_metrics.components.placements[0].containers =
                    vec![ComponentKey::new("П", "Другой")];
            }
            3 => object.hint.as_mut().unwrap().target = "Другая".into(),
            4 => object.hint.as_mut().unwrap().kind = PlacementHintKind::Existing,
            5 => object.hint.as_mut().unwrap().basis = HintBasis::Name,
            _ => object.hint = None,
        }
        let comment = render(&report);
        assert!(comment.contains("New objects (7)"), "{change}: {comment}");
        assert!(comment.contains("New object `Часть7`"), "{change}: {comment}");
        assert!(comment.contains(if change == 0 {
            "Findings to check: 1"
        } else {
            "Findings to check: 2"
        }));
    }
    let mut report = scene();
    for o in &mut report.head_metrics.components.unplaced {
        o.hint = None;
    }
    assert!(
        render(&report)
            .contains("No clear candidate. Choose a subsystem based on the purpose of the object.")
    );
}

#[test]
fn cohesion_block_keeps_separation_in_message_and_uses_the_common_advice_renderer() {
    // The renderer prints any advice supplied by the caller.
    // The subsystem-cohesion rule embeds the action in the message.
    let advice = "Check the parts.";
    for rule in ["subsystem-cohesion", "no-subsystem"] {
        let report = Report {
            findings: vec![Finding {
                rule: rule.into(),
                level: Level::Block,
                message: if rule == "subsystem-cohesion" {
                    format!(
                        "Two parts. Different subsystems use different parts. Consider separating them. Action: {advice}"
                    )
                } else {
                    "Object has no component.".into()
                },
                advice: Some(advice.into()),
                ..Default::default()
            }],
            ..Default::default()
        };
        let rendered = render(&report);
        assert_eq!(
            rendered.matches(advice).count(),
            if rule == "subsystem-cohesion" { 2 } else { 1 },
            "{rule}"
        );
        assert_eq!(rendered.matches("**What to do:**").count(), 1);
        assert_eq!(
            rendered.matches("Consider separating them").count(),
            usize::from(rule == "subsystem-cohesion")
        );
    }
}

#[test]
fn cohesion_action_prints_exactly_once_at_block_and_is_visible_at_warn() {
    let action = "Action: move the related part to a separate subsystem or remove the unrelated object.";
    for level in [Level::Block, Level::Warn] {
        let report = Report {
            findings: vec![Finding {
                rule: "subsystem-cohesion".into(),
                level: level.clone(),
                title: "subsystem gained unrelated parts".into(),
                message: format!(
                    "Subsystem `Цельная`: subsystem gained unrelated parts. Parts: 3 objects (`А`, `Б`, `В`); 1 object (`Чужой`). {action}"
                ),
                advice: None,
                ..Default::default()
            }],
            ..Default::default()
        };
        let rendered = render(&report);
        assert_eq!(rendered.matches(action).count(), 1, "{level:?}: {rendered}");
        assert_eq!(
            rendered.matches("move the related part").count(),
            1,
            "{level:?}: {rendered}"
        );
        assert!(!rendered.contains("**What to do:**"), "{level:?}: {rendered}");
    }
}

#[test]
fn suggested_targets_with_equal_names_in_different_projects_do_not_group() {
    let mut report = scene();
    report.head.projects.push(Project {
        name: "Другой".into(),
        ..Default::default()
    });
    // Without containers, only the target project differs.
    report.head_metrics.components.placements.clear();
    for object in &mut report.head_metrics.components.unplaced {
        object.placement = Placement::None;
    }
    let mut others = report.head_metrics.components.unplaced.clone();
    for object in &mut others {
        object.object = object.object.replacen("П:", "Другой:", 1);
    }
    report.head_metrics.components.unplaced.extend(others);
    let labels = label::LabelContext::new(&report.head, None);
    report.findings = report
        .head_metrics
        .components
        .unplaced
        .iter()
        .map(|object| Finding {
            rule: "no-subsystem".into(),
            module: Some(ModuleKey::new(
                object.object.split_once(':').unwrap().0,
                object.object.split_once(':').unwrap().1,
                None,
            )),
            level: Level::Warn,
            message: format!(
                "New object {} is outside all subsystems.",
                label::inline_code(&labels.object(&object.object))
            ),
            ..Default::default()
        })
        .collect();
    let comment = render(&report);
    assert!(comment.contains("Findings to check: 2"), "{comment}");
    assert_eq!(comment.matches("New objects (8)").count(), 2);
    assert!(comment.contains("create subsystem `П: Заплаты`"));
    assert!(comment.contains("create subsystem `Другой: Заплаты`"));
}

#[test]
fn identical_object_labels_use_module_addresses_for_grouping() {
    for (module_owner, module_label) in [
        ("CommonModule.Configuration", "Configuration"),
        ("CommonModule.Конфигурация", "Конфигурация"),
    ] {
        let mut r = scene();
        r.findings.truncate(2);
        r.head_metrics.components.unplaced.truncate(2);
        r.head_metrics.components.placements.truncate(2);
        let labels = bsla_core::label::LabelContext::new(&r.head, r.base.as_ref());
        for (i, (owner, label)) in [("Configuration", "Configuration"), (module_owner, module_label)]
            .into_iter()
            .enumerate()
        {
            let object = format!("П:{owner}");
            assert_eq!(labels.object(&object), label);
            r.findings[i].module = Some(ModuleKey::new("П", owner, None));
            r.findings[i].message = format!("New object `{label}` has no subsystem.");
            r.head_metrics.components.unplaced[i].object = object.clone();
            r.head_metrics.components.placements[i].object = object;
        }
        r.head_metrics.components.unplaced[0].placement = Placement::None;
        r.head_metrics.components.placements[0].containers.clear();
        let text = render(&r);
        assert!(text.contains("Findings to check: 2"), "{text}");
        assert_eq!(text.matches("New objects (").count(), 0);
    }
}

#[test]
fn grouped_unplaced_text_budgets_long_container_labels_and_exact_remainders() {
    let mut r = scene();
    let containers: Vec<_> = (0..4)
        .map(|i| ComponentKey::new("П", &format!("{}{i}", "Д".repeat(180))))
        .collect();
    for placement in &mut r.head_metrics.components.placements {
        placement.containers = containers.clone();
    }
    let text = render(&r);
    let item = text
        .lines()
        .find(|line| line.contains("New objects (8)"))
        .unwrap();
    assert!(item.chars().count() <= 605, "{item}");
    assert!(item.contains("`Часть0`, `Часть1`, `Часть2` and 5 more"), "{item}");
    assert!(item.contains(" and 2 more, not to their children"), "{item}");
    assert!(item.contains("belongs to the suggested group"));
}
