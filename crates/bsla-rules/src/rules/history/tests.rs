use super::*;
use std::collections::BTreeSet;

fn model() -> (Snapshot, GraphMetrics, HistoryInfo, DiffResult) {
    let modules: Vec<_> = ["А", "Б", "В", "Г", "Д"]
        .map(|n| Module {
            key: ModuleKey::new("Проект", &format!("CommonModule.{n}"), None),
            project: "Проект".into(),
            owner: format!("CommonModule.{n}"),
            name: n.into(),
            kind: ModuleKind::CommonModule,
            lines: 1000,
            ..Default::default()
        })
        .into();
    let history = HistoryInfo {
        modules: modules
            .iter()
            .enumerate()
            .map(|(i, m)| ModuleHistory {
                module: m.key.clone(),
                commits: 8,
                tasks: 3,
                hotspot: i == 0,
                pain: i < 2,
                ..Default::default()
            })
            .collect(),
        pairs: (1..5)
            .map(|i| ChangePair {
                a: modules[0].key.clone(),
                b: modules[i].key.clone(),
                shared: 6,
                degree: 0.75,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    let graph = GraphMetrics {
        modules: modules
            .iter()
            .map(|m| ModuleMetrics {
                module: m.key.clone(),
                ca_files: 12,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    let diff = DiffResult {
        modules_changed: vec![modules[0].key.clone()],
        ..Default::default()
    };
    (
        Snapshot {
            modules,
            ..Default::default()
        },
        graph,
        history,
        diff,
    )
}
/// Enable change-coupling explicitly for hint tests.
fn change_coupling_settings() -> Settings {
    let mut settings = Settings::default();
    settings.rules.insert("change-coupling".into(), RuleLevel::Info);
    settings
}
fn run<'a>(
    head: &'a Snapshot,
    base: &'a Snapshot,
    graph: &'a GraphMetrics,
    history: Option<&'a HistoryInfo>,
    diff: Option<&'a DiffResult>,
    settings: &'a Settings,
) -> crate::Evaluation {
    let changed: BTreeSet<_> = diff
        .into_iter()
        .flat_map(|d| d.modules_changed.iter().cloned())
        .collect();
    let changed = HistoryModules::from(changed);
    crate::evaluate(&RuleInput {
        head,
        head_metrics: graph,
        base: Some((base, graph)),
        diff,
        settings,
        history,
        history_changed_modules: Some(&changed),
    })
}

#[test]
fn hotspot_merges_pain_and_only_changed_modules() {
    let (s, g, h, mut d) = model();
    let settings = change_coupling_settings();
    let result = run(&s, &s, &g, Some(&h), Some(&d), &settings);
    let f: Vec<_> = result.iter().filter(|f| f.rule == "hotspot").collect();
    assert_eq!(f.len(), 1);
    assert_eq!(
        f[0].message,
        "You are editing hotspot `А`: 8 changes in 12 months across 3 tasks, 1000 lines in base. Add tests. 12 modules depend on it, making it a pain zone too."
    );
    assert_eq!(result.iter().filter(|f| f.rule == "pain-zone").count(), 0);
    assert_eq!(f[0].level, Level::Info);
    assert_eq!(f[0].cause, None);
    assert_eq!(crate::decide(&result.findings, RunMode::Block).code, 0);
    d.modules_changed.clear();
    assert_eq!(run(&s, &s, &g, Some(&h), Some(&d), &settings).findings, vec![]);
    assert_eq!(run(&s, &s, &g, None, Some(&d), &settings).findings, vec![]);
    assert_eq!(run(&s, &s, &g, Some(&h), None, &settings).findings, vec![]);
}

#[test]
fn pain_zone_without_hotspot_and_disabled_rules() {
    let (s, g, h, mut d) = model();
    d.modules_changed = vec![s.modules[1].key.clone()];
    let mut settings = change_coupling_settings();
    let result = run(&s, &s, &g, Some(&h), Some(&d), &settings);
    let f: Vec<_> = result.iter().filter(|f| f.rule == "pain-zone").collect();
    assert_eq!(f.len(), 1);
    assert_eq!(
        f[0].message,
        "Module `Б`: 12 modules depend on it, 8 changes in 12 months across 3 tasks. Check callers and tests."
    );
    settings.rules.insert("pain-zone".into(), RuleLevel::Off);
    assert_eq!(
        run(&s, &s, &g, Some(&h), Some(&d), &settings)
            .iter()
            .filter(|f| f.rule == "pain-zone")
            .count(),
        0
    );
}

#[test]
fn change_coupling_three_partners_both_changed_family_and_removed() {
    let (s, g, mut h, mut d) = model();
    let mut settings = change_coupling_settings();
    let result = run(&s, &s, &g, Some(&h), Some(&d), &settings);
    let f: Vec<_> = result.iter().filter(|f| f.rule == "change-coupling").collect();
    assert_eq!(f.len(), 1);
    assert_eq!(
        f[0].message,
        "This MR changes module `А` but omits its usual co-changed modules: `Б` (6 of 8 changes), `В` (6 of 8), `Г` (6 of 8) and 1 more. Did you miss a related change?"
    );
    d.modules_changed = s.modules.iter().map(|m| m.key.clone()).collect();
    assert_eq!(
        run(&s, &s, &g, Some(&h), Some(&d), &settings)
            .iter()
            .filter(|f| f.rule == "change-coupling")
            .count(),
        0
    );
    d.modules_changed.truncate(1);
    h.pairs.truncate(1);
    h.pairs[0].same_family = true;
    assert_eq!(
        run(&s, &s, &g, Some(&h), Some(&d), &settings)
            .iter()
            .filter(|f| f.rule == "change-coupling")
            .count(),
        0
    );
    settings.history.coupling_same_family = true;
    assert_eq!(
        run(&s, &s, &g, Some(&h), Some(&d), &settings)
            .iter()
            .filter(|f| f.rule == "change-coupling")
            .count(),
        1
    );
    d.modules_removed = vec![s.modules[1].key.clone()];
    assert_eq!(
        run(&s, &s, &g, Some(&h), Some(&d), &settings)
            .iter()
            .filter(|f| f.rule == "change-coupling")
            .count(),
        0
    );
}

#[test]
fn history_rule_label_guard_documents_common_modules_and_renames() {
    for document in [false, true] {
        let (mut s, mut g, mut h, mut d) = model();
        if document {
            for i in 0..2 {
                let m = &mut s.modules[i];
                m.owner = format!("Document.{}", m.name);
                m.part = Some("ManagerModule".into());
                m.kind = ModuleKind::ManagerModule;
                m.key = ModuleKey::new("Проект", &m.owner, m.part.as_deref());
                m.name = format!("{}/ManagerModule", m.owner);
                h.modules[i].module = m.key.clone();
                g.modules[i].module = m.key.clone();
            }
            d.modules_changed = vec![s.modules[0].key.clone(), s.modules[1].key.clone()];
            h.pairs = vec![ChangePair {
                a: s.modules[0].key.clone(),
                b: s.modules[2].key.clone(),
                shared: 6,
                degree: 0.75,
                ..Default::default()
            }];
        } else {
            d.modules_changed.push(s.modules[1].key.clone());
        }
        let r = run(&s, &s, &g, Some(&h), Some(&d), &change_coupling_settings());
        let findings: Vec<_> = r
            .iter()
            .filter(|f| ["hotspot", "pain-zone", "change-coupling"].contains(&f.rule.as_str()))
            .collect();
        assert_eq!(
            findings.iter().map(|f| f.rule.as_str()).collect::<BTreeSet<_>>(),
            BTreeSet::from(["hotspot", "pain-zone", "change-coupling"])
        );
        let labels = bsla_core::label::LabelContext::new(&s, None);
        for f in findings {
            let text = format!("{} {} {}", f.title, f.message, f.advice.as_deref().unwrap_or(""));
            crate::tests::assert_display_labels(
                &text,
                if document {
                    &["А/Manager", "Б/Manager"]
                } else {
                    &[]
                },
            );
            assert!(
                f.message
                    .contains(&inline_code(&labels.module(f.module.as_ref().unwrap())))
            );
        }
    }
    let (base, g, h, mut d) = model();
    let mut head = base.clone();
    let old = head.modules[0].key.clone();
    head.modules[0].key = ModuleKey::new("Проект", "CommonModule.НовоеИмя", None);
    head.modules[0].name = "НовоеИмя".into();
    head.modules[0].owner = "CommonModule.НовоеИмя".into();
    d.modules_changed = vec![head.modules[0].key.clone()];
    d.modules_renamed = vec![Renamed {
        from: old,
        to: head.modules[0].key.clone(),
        uuid: "постоянный".into(),
    }];
    assert_eq!(
        run(&head, &base, &g, Some(&h), Some(&d), &change_coupling_settings())
            .iter()
            .find(|f| f.rule == "hotspot")
            .unwrap()
            .module,
        Some(head.modules[0].key.clone())
    );
}

#[test]
fn all_history_rule_levels_and_off_are_respected() {
    let (s, g, h, mut d) = model();
    d.modules_changed.push(s.modules[1].key.clone());
    for rule in ["hotspot", "pain-zone", "change-coupling"] {
        for (configured, expected) in [
            (RuleLevel::Info, Some(Level::Info)),
            (RuleLevel::Warn, Some(Level::Warn)),
            (RuleLevel::Block, Some(Level::Block)),
            (RuleLevel::Off, None),
        ] {
            let mut settings = change_coupling_settings();
            for (name, level) in &mut settings.rules {
                *level = if name == rule {
                    configured.clone()
                } else {
                    RuleLevel::Off
                };
            }
            let result = run(&s, &s, &g, Some(&h), Some(&d), &settings);
            assert_eq!(
                result
                    .iter()
                    .map(|f| (f.rule.as_str(), f.level.clone()))
                    .collect::<Vec<_>>(),
                expected.map(|level| vec![(rule, level)]).unwrap_or_default()
            );
        }
    }
}

#[test]
fn unavailable_history_stays_silent_for_changed_hot_and_pain_modules() {
    let (s, g, h, mut d) = model();
    d.modules_changed.push(s.modules[1].key.clone());
    let settings = change_coupling_settings();
    let result = run(&s, &s, &g, None, Some(&d), &settings);
    assert_eq!(result.findings, vec![]);
    assert_eq!(
        result.checks.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(),
        vec![
            "removed-call",
            "new-cycle",
            "modules",
            "parse",
            "api-visibility",
            "external-internal-api",
            "api-break",
            "hook-replace",
            "god-module",
            "sdp",
        ]
    );
    assert_eq!(run(&s, &s, &g, Some(&h), None, &settings).findings, vec![]);
}

#[test]
fn renamed_partner_is_unchanged_and_creates_a_pair_reminder() {
    let (base, g, mut h, mut d) = model();
    let mut head = base.clone();
    h.pairs.truncate(1);
    let old = head.modules[1].key.clone();
    let partner = &mut head.modules[1];
    partner.owner = "CommonModule.НовоеИмя".into();
    partner.key = ModuleKey::new("Проект", &partner.owner, None);
    partner.name = "НовоеИмя".into();
    d.modules_renamed = vec![Renamed {
        from: old,
        to: partner.key.clone(),
        uuid: "постоянный".into(),
    }];
    let result = run(&head, &base, &g, Some(&h), Some(&d), &change_coupling_settings());
    assert_eq!(
        result
            .iter()
            .find(|f| f.rule == "change-coupling")
            .unwrap()
            .message,
        "This MR changes module `А` but omits its usual co-changed modules: `НовоеИмя` (6 of 8 changes). Did you miss a related change?"
    );
    assert_eq!(
        result
            .iter()
            .map(|f| (f.rule.as_str(), f.module.clone()))
            .collect::<Vec<_>>(),
        vec![
            ("change-coupling", Some(head.modules[0].key.clone())),
            ("hotspot", Some(head.modules[0].key.clone()))
        ]
    );
}

#[test]
fn hotspot_text_uses_the_base_size_when_mr_crosses_the_threshold() {
    let (base, g, h, d) = model();
    let mut head = base.clone();
    head.modules[0].lines = 100;
    let result = run(&head, &base, &g, Some(&h), Some(&d), &change_coupling_settings());
    let hotspot = result.iter().find(|f| f.rule == "hotspot").unwrap();
    assert_eq!(
        hotspot.message,
        "You are editing hotspot `А`: 8 changes in 12 months across 3 tasks, 1000 lines in base. Add tests. 12 modules depend on it, making it a pain zone too."
    );
}

#[test]
fn file_changes_include_both_partners_even_when_structural_diff_omits_one() {
    let (s, g, mut h, d) = model();
    h.pairs.truncate(1);
    let changed = HistoryModules::from(BTreeSet::from([
        s.modules[0].key.clone(),
        s.modules[1].key.clone(),
    ]));
    let result = crate::evaluate(&RuleInput {
        head: &s,
        head_metrics: &g,
        base: Some((&s, &g)),
        diff: Some(&d),
        settings: &change_coupling_settings(),
        history: Some(&h),
        history_changed_modules: Some(&changed),
    });
    assert_eq!(
        result.iter().map(|f| f.rule.as_str()).collect::<Vec<_>>(),
        vec!["hotspot", "pain-zone"]
    );
}

/// Run history rules once with two file sets identified by model module indices and a single strong pair.
fn run_with_modules(substantive: &[usize], touched: &[usize]) -> Vec<Finding> {
    let (s, g, mut h, d) = model();
    h.pairs.truncate(1);
    let pick = |indexes: &[usize]| indexes.iter().map(|i| s.modules[*i].key.clone()).collect();
    let modules = HistoryModules {
        substantive: pick(substantive),
        touched: pick(touched),
    };
    crate::evaluate(&RuleInput {
        head: &s,
        head_metrics: &g,
        base: Some((&s, &g)),
        diff: Some(&d),
        settings: &change_coupling_settings(),
        history: Some(&h),
        history_changed_modules: Some(&modules),
    })
    .findings
}

/// Rule and module names in finding order.
fn rules_of(findings: &[Finding]) -> Vec<(&str, &str)> {
    let (s, ..) = model();
    let name = |f: &Finding| {
        let key = f.module.as_ref().unwrap();
        ["А", "Б", "В", "Г", "Д"][s.modules.iter().position(|m| &m.key == key).unwrap()]
    };
    let mut found: Vec<_> = findings.iter().map(|f| (f.rule.as_str(), name(f))).collect();
    found.sort_unstable();
    found
}

#[test]
fn partner_changed_only_by_address_replacement_is_not_named_missing() {
    // The first module is a hotspot and both are pain zones. They form a strong pair. A call target change
    // alone still puts the second module in the MR.
    let findings = run_with_modules(&[0], &[0, 1]);
    assert_eq!(rules_of(&findings), vec![("hotspot", "А")]);
}

#[test]
fn untouched_partner_is_named_missing() {
    let findings = run_with_modules(&[0], &[0]);
    assert_eq!(
        rules_of(&findings),
        vec![("change-coupling", "А"), ("hotspot", "А")]
    );
    let coupling = findings.iter().find(|f| f.rule == "change-coupling").unwrap();
    assert_eq!(
        coupling.message,
        "This MR changes module `А` but omits its usual co-changed modules: `Б` (6 of 8 changes). Did you miss a related change?"
    );
}

#[test]
fn both_modules_changed_in_substance_name_no_missing_partner() {
    let findings = run_with_modules(&[0, 1], &[0, 1]);
    assert_eq!(rules_of(&findings), vec![("hotspot", "А"), ("pain-zone", "Б")]);
}

#[test]
fn module_changed_only_by_address_replacement_gets_no_hints_of_its_own() {
    // Neither module gets hints when both change only call targets.
    assert_eq!(rules_of(&run_with_modules(&[], &[0, 1])), vec![]);
    // Only the first module changes substantially and gets a hotspot hint. The second gets no pain zone
    // hint.
    let findings = run_with_modules(&[0], &[0, 1]);
    assert!(findings.iter().all(|f| f.rule != "pain-zone"));
}

#[test]
fn no_file_set_does_not_fall_back_to_structural_changes() {
    let (s, g, h, mut d) = model();
    d.modules_added.push(s.modules[1].key.clone());
    let empty = HistoryModules::default();
    for files in [None, Some(&empty)] {
        let result = crate::evaluate(&RuleInput {
            head: &s,
            head_metrics: &g,
            base: Some((&s, &g)),
            diff: Some(&d),
            settings: &change_coupling_settings(),
            history: Some(&h),
            history_changed_modules: files,
        });
        assert_eq!(result.findings, vec![]);
    }
}

#[test]
fn history_messages_agree_with_single_plural_and_twenty_one_counts() {
    for (count, edits, months, tasks, lines, callers) in [
        (1, "change", "month", "task", "line", "1 module depends"),
        (2, "changes", "months", "tasks", "lines", "2 modules depend"),
        (5, "changes", "months", "tasks", "lines", "5 modules depend"),
        (11, "changes", "months", "tasks", "lines", "11 modules depend"),
        (21, "changes", "months", "tasks", "lines", "21 modules depend"),
        (22, "changes", "months", "tasks", "lines", "22 modules depend"),
    ] {
        let (mut snapshot, mut graph, mut history, diff) = model();
        snapshot.modules[0].lines = count;
        graph.modules[0].ca_files = count;
        history.modules[0].commits = count;
        history.modules[0].tasks = count;
        let mut settings = change_coupling_settings();
        settings.history.months = count;
        let found = run(
            &snapshot,
            &snapshot,
            &graph,
            Some(&history),
            Some(&diff),
            &settings,
        );
        let item = found.findings.iter().find(|f| f.rule == "hotspot").unwrap();
        assert_eq!(
            item.message,
            format!(
                "You are editing hotspot `А`: {count} {edits} in {count} {months} across {count} {tasks}, {count} {lines} in base. Add tests. {callers} on it, making it a pain zone too."
            )
        );
    }
}

#[test]
fn change_coupling_keeps_parentheses_in_project_labels() {
    let (mut snapshot, mut graph, mut history, mut diff) = model();
    for module in &mut snapshot.modules {
        module.key.0 = module.key.0.replace("Проект:", "Расширение):");
        module.project = "Расширение)".into();
    }
    for metric in &mut graph.modules {
        metric.module.0 = metric.module.0.replace("Проект:", "Расширение):");
    }
    for module in &mut history.modules {
        module.module.0 = module.module.0.replace("Проект:", "Расширение):");
    }
    for pair in &mut history.pairs {
        pair.a.0 = pair.a.0.replace("Проект:", "Расширение):");
        pair.b.0 = pair.b.0.replace("Проект:", "Расширение):");
    }
    for module in &mut diff.modules_changed {
        module.0 = module.0.replace("Проект:", "Расширение):");
    }
    snapshot.projects.push(Project {
        name: "Расширение)".into(),
        role: ProjectRole::Production,
        ..Default::default()
    });
    snapshot.projects.push(Project {
        name: "Другое".into(),
        role: ProjectRole::Production,
        ..Default::default()
    });
    // Two production projects force LabelContext to show project prefixes.
    let result = run(
        &snapshot,
        &snapshot,
        &graph,
        Some(&history),
        Some(&diff),
        &change_coupling_settings(),
    );
    let finding = result.iter().find(|f| f.rule == "change-coupling").unwrap();
    assert_eq!(
        finding.message,
        "This MR changes module `Расширение): А` but omits its usual co-changed modules: `Расширение): Б` (6 of 8 changes), `Расширение): В` (6 of 8), `Расширение): Г` (6 of 8) and 1 more. Did you miss a related change?"
    );
}
