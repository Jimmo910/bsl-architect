use super::*;

#[test]
fn text_api_break_groups_two_kinds_and_mentions_external_clients_once() {
    let module = module("Интерфейс");
    let base = snapshot(vec![module.clone()]);
    let head = snapshot(vec![]);
    let graph = GraphMetrics::default();
    let diff = DiffResult {
        exports_changed: (0..6)
            .map(|i| ExportChange {
                module: module.key.clone(),
                method: format!("Метод{i}"),
                public: true,
                change: if i < 2 {
                    ExportChangeKind::Removed
                } else {
                    ExportChangeKind::Moved
                },
                compatibility: Compatibility::Incompatible,
                callers_base: vec![site(2); i + 1],
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    let result = run(
        &head,
        &graph,
        Some((&base, &graph)),
        Some(&diff),
        &one_rule("api-break"),
    );
    assert_eq!(result.len(), 1);
    let text = &result[0].message;
    assert!(text.chars().count() <= 600, "{text}");
    assert!(
        text.contains("removed 2 methods: `Метод0`, `Метод1`; call sites in base: 3"),
        "{text}"
    );
    assert!(
        text.contains(
            "moved 4 methods, old qualified names are no longer available: `Метод2`, `Метод3`, `Метод4` and 1 more"
        ),
        "{text}"
    );
    assert!(text.contains("call sites in base: 18"), "{text}");
    assert_eq!(
        text.matches("Customer extensions in other repositories").count(),
        1
    );
    assert!(!text.contains("Метод5"));
}

#[test]
fn text_project_cycles_have_values_and_three_names_without_event_words() {
    let modules = (0..45).map(|i| module(&format!("М{i:02}"))).collect::<Vec<_>>();
    let head = snapshot(modules.clone());
    let graph = GraphMetrics {
        cycles: [0..40, 40..45]
            .map(|range| Cycle {
                modules: modules[range].iter().map(|m| m.key.clone()).collect(),
                edges: vec![],
            })
            .into(),
        ..Default::default()
    };
    let result = run(&head, &graph, None, None, &one_rule("new-cycle"));
    assert_eq!(
        result.iter().map(|f| f.value).collect::<BTreeSet<_>>(),
        BTreeSet::from([Some(5), Some(40)])
    );
    let forty = result.iter().find(|f| f.value == Some(40)).unwrap();
    assert_eq!(
        forty.message,
        "Dependency cycle involving 40 modules: `М00`, `М01`, `М02` and 37 more."
    );
    for f in result {
        for text in [&f.title, &f.message] {
            assert!(
                !text.contains("New") && !text.contains("new") && !text.contains("appeared"),
                "{text}"
            );
        }
    }
}

#[test]
fn text_project_dependency_advice_describes_existing_dependencies() {
    let module = module("Расчёты");
    let head = snapshot(vec![module.clone()]);
    let graph = metrics(vec![ModuleMetrics {
        module: module.key,
        ce: 7,
        ..Default::default()
    }]);
    let found = run(&head, &graph, None, None, &one_rule("ce"));
    assert_eq!(found.len(), 1);
    assert_eq!(
        found[0].advice.as_deref(),
        Some("check whether all dependencies are necessary.")
    );
}

#[test]
fn text_renamed_module_with_compatible_signature_does_not_call_it_incompatible() {
    let old = module("Старый");
    let new = module("Новый");
    let base = snapshot(vec![old.clone()]);
    let head = snapshot(vec![new.clone()]);
    let graph = GraphMetrics::default();
    let diff = DiffResult {
        modules_renamed: vec![Renamed {
            from: old.key.clone(),
            to: new.key,
            uuid: "один-объект".into(),
        }],
        exports_changed: vec![ExportChange {
            module: old.key,
            method: "Расчёт".into(),
            change: ExportChangeKind::Moved,
            public: true,
            compatibility: Compatibility::Incompatible,
            details: vec![SignatureChange::DefaultAdded {
                name: "Параметр".into(),
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let found = run(
        &head,
        &graph,
        Some((&base, &graph)),
        Some(&diff),
        &one_rule("api-break"),
    );
    assert_eq!(found.len(), 1);
    assert!(
        found[0]
            .message
            .contains("signature changed for 1 method: `Расчёт`")
    );
    assert!(!found[0].message.contains("incompatible signature"));
    assert_eq!(found[0].level, Level::Warn);
}

#[test]
fn api_keeps_names_in_every_group_before_signature_details() {
    let mut target = module("Интерфейс");
    target.methods = (0..3)
        .map(|i| Method {
            name: format!("Метод{i}"),
            name_line: i + 1,
            export: true,
            parameters: (0..12)
                .map(|j| Param {
                    name: format!("Параметр{j}"),
                    by_value: false,
                    default: Some("Неопределено".into()),
                })
                .collect(),
            ..Default::default()
        })
        .collect();
    let base = snapshot(vec![target.clone()]);
    let head = base.clone();
    let graph = GraphMetrics::default();
    let diff = DiffResult {
        exports_changed: (0..3)
            .map(|i| ExportChange {
                module: target.key.clone(),
                method: format!("Метод{i}"),
                public: true,
                base_line: Some(i + 1),
                head_line: Some(i + 1),
                change: if i == 0 {
                    ExportChangeKind::Removed
                } else {
                    ExportChangeKind::SignatureChanged
                },
                compatibility: Compatibility::Incompatible,
                callers_base: vec![site(2); i as usize + 1],
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    let findings = run(
        &head,
        &graph,
        Some((&base, &graph)),
        Some(&diff),
        &one_rule("api-break"),
    );
    let text = &findings[0].message;
    assert!(text.chars().count() <= 600, "{text}");
    assert!(
        text.contains("removed 1 method: `Метод0`; call sites in base: 1"),
        "{text}"
    );
    assert!(
        text.contains("incompatible signature for 2 methods: `Метод1`, `Метод2`; call sites in base: 5"),
        "{text}"
    );
    assert!(!text.contains("before: `"), "{text}");
    assert!(
        text.ends_with("See the architecture map for signatures of 3 declarations."),
        "{text}"
    );
}

#[test]
fn ce_uses_metric_growth_dependency_lines_and_explicit_moved_code() {
    for (growth, new, expected) in [
        (
            2,
            1,
            Some(
                "`Клиент` now depends on 2 more modules (`Б`, line 10, 1 more without new call sites). Outgoing coupling 1 → 3.",
            ),
        ),
        // Growth without any new dependency produces no finding.
        (2, 0, None),
        (
            4,
            4,
            Some(
                "`Клиент` now depends on 4 more modules (`Б`, line 10; `В`, line 20; `Г`, line 30 and 1 more). Outgoing coupling 1 → 5.",
            ),
        ),
    ] {
        let caller = module("Клиент");
        let targets = ["Б", "В", "Г", "Д"].map(module);
        let head = snapshot(std::iter::once(caller.clone()).chain(targets.clone()).collect());
        let old = metrics(vec![ModuleMetrics {
            module: caller.key.clone(),
            ce: 1,
            ..Default::default()
        }]);
        let current = metrics(vec![ModuleMetrics {
            module: caller.key.clone(),
            ce: growth + 1,
            callees: targets
                .iter()
                .take(new)
                .map(|m| CalleeUsage {
                    module: m.key.clone(),
                    sites: 1,
                })
                .collect(),
            ..Default::default()
        }]);
        let diff = DiffResult {
            edges_added: targets
                .iter()
                .take(new)
                .map(|m| ModuleEdgeDelta {
                    from: caller.key.clone(),
                    to: m.key.clone(),
                    sites: 1,
                })
                .collect(),
            sites_added: targets
                .iter()
                .take(new)
                .enumerate()
                .map(|(i, m)| Edge {
                    from_module: Some(caller.key.clone()),
                    to: Target::Internal {
                        module: m.key.clone(),
                        method: "Вызов".into(),
                    },
                    file: caller.path.clone(),
                    line: u32::try_from(i + 1).unwrap() * 10,
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        };
        let mut settings = one_rule("ce");
        settings.thresholds.ce = 1;
        let found = run(&head, &current, Some((&head, &old)), Some(&diff), &settings);
        let Some(expected) = expected else {
            assert_eq!(found, vec![]);
            continue;
        };
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].message, expected);
        assert_eq!(found[0].sites.len(), new);
    }
}

#[test]
fn cycle_names_follow_human_labels_instead_of_metadata_keys() {
    let modules = [
        "CommonModule.Я",
        "Catalog.А/ManagerModule",
        "CommonModule.Б",
        "CommonModule.В",
    ]
    .map(|key| {
        let (owner, part) = key.split_once('/').map_or((key, None), |(o, p)| (o, Some(p)));
        Module {
            key: ModuleKey::new("П", owner, part),
            ..Default::default()
        }
    });
    let head = snapshot(modules.clone().into());
    let graph = GraphMetrics {
        cycles: vec![Cycle {
            modules: modules.iter().map(|m| m.key.clone()).collect(),
            edges: vec![],
        }],
        ..Default::default()
    };
    let result = run(&head, &graph, None, None, &one_rule("new-cycle"));
    assert_eq!(
        result[0].message,
        "Dependency cycle involving 4 modules: `Catalog.А/Manager`, `Б`, `В` and 1 more."
    );
}

#[test]
fn api_retains_one_name_per_group_when_larger_lists_do_not_fit() {
    let target = module("Интерфейс");
    let base = snapshot(vec![target.clone()]);
    let head = Snapshot::default();
    let graph = GraphMetrics::default();
    let names = (0..8)
        .map(|i| format!("М{i}{}", "я".repeat(98)))
        .collect::<Vec<_>>();
    let diff = DiffResult {
        exports_changed: names
            .iter()
            .enumerate()
            .map(|(i, method)| ExportChange {
                module: target.key.clone(),
                method: method.clone(),
                public: true,
                change: if i < 4 {
                    ExportChangeKind::Removed
                } else {
                    ExportChangeKind::Moved
                },
                compatibility: Compatibility::Incompatible,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    let found = run(
        &head,
        &graph,
        Some((&base, &graph)),
        Some(&diff),
        &one_rule("api-break"),
    );
    let text = &found[0].message;
    assert!(text.chars().count() <= 600, "{text}");
    assert!(
        text.contains(&format!("removed 4 methods: `{}` and 3 more", names[0])),
        "{text}"
    );
    assert!(
        text.contains(&format!("no longer available: `{}` and 3 more", names[4])),
        "{text}"
    );
    assert!(!text.contains(&names[1]));
    assert!(!text.contains(&names[5]));
}

#[test]
fn api_signature_pairs_stay_with_names_and_count_only_hidden_pairs() {
    let mut target = module("Сервис");
    target.methods = (0..4)
        .map(|i| Method {
            name: format!("М{i}"),
            name_line: i + 1,
            export: true,
            parameters: vec![Param {
                name: format!("А{i}"),
                by_value: false,
                default: None,
            }],
            ..Default::default()
        })
        .collect();
    let base = snapshot(vec![target.clone()]);
    let mut head = base.clone();
    for method in &mut head.modules[0].methods {
        method.parameters.clear();
    }
    let graph = GraphMetrics::default();
    let diff = DiffResult {
        exports_changed: (0..4)
            .map(|i| ExportChange {
                module: target.key.clone(),
                method: format!("М{i}"),
                public: true,
                base_line: Some(i + 1),
                head_line: Some(i + 1),
                change: ExportChangeKind::SignatureChanged,
                compatibility: Compatibility::Incompatible,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    let result = run(
        &head,
        &graph,
        Some((&base, &graph)),
        Some(&diff),
        &one_rule("api-break"),
    );
    let text = &result[0].message;
    for i in 0..3 {
        assert!(
            text.contains(&format!(
                "`М{i}` (before: `Procedure(А{i}) Export`, after: `Procedure() Export`)"
            )),
            "{text}"
        );
    }
    assert!(
        text.ends_with("See the architecture map for signatures of 1 more declaration."),
        "{text}"
    );
}
