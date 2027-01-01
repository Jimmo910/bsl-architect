use super::*;

#[test]
fn architecture_indexes_many_new_sites_without_losing_same_line_calls() {
    let mut h = graph();
    let mut d = DiffResult::default();
    let mut s = settings();
    s.architecture.forbidden.push(ArchitectureForbidden {
        name: "Запрет".into(),
        from: "А".into(),
        to: "Б".into(),
    });
    let mut sites = Vec::new();
    for line in 1..=10_000 {
        let edge = Edge {
            from_module: Some(key("Первый")),
            to: Target::Internal {
                module: key("Второй"),
                method: "Пуск".into(),
            },
            file: "А.bsl".into(),
            line,
            ..Default::default()
        };
        sites.push(SiteRef {
            file: edge.file.clone(),
            line,
        });
        d.sites_added.push(edge);
    }
    sites.push(sites[0].clone());
    d.sites_added.push(Edge {
        col: 20,
        ..d.sites_added[0].clone()
    });
    // Exclude unrelated sites and kinds from the directed pair.
    d.sites_added.push(Edge {
        kind: EdgeKind::ByName,
        ..d.sites_added[0].clone()
    });
    d.sites_added.push(Edge {
        from_module: Some(key("Третий")),
        ..d.sites_added[0].clone()
    });
    h.components.contract_violations.push(ContractViolation {
        contract: "Запрет".into(),
        from: key("Первый"),
        to: key("Второй"),
        sites: sites.clone(),
        ..Default::default()
    });
    let result = run(&Snapshot::default(), &h, &graph(), &d, &s);
    assert_eq!(result.findings.len(), 1);
    sites.sort();
    assert_eq!(result.findings[0].sites, sites);
}
fn key(s: &str) -> ModuleKey {
    ModuleKey::new("Рабочий", &format!("CommonModule.{s}"), None)
}
fn component(s: &str) -> ComponentKey {
    ComponentKey::new("Рабочий", s)
}
fn graph() -> GraphMetrics {
    GraphMetrics {
        components: ComponentsReport {
            components: vec![
                ComponentMetrics {
                    key: component("А"),
                    ..Default::default()
                },
                ComponentMetrics {
                    key: component("Б"),
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
        ..Default::default()
    }
}
fn settings() -> Settings {
    let mut s = Settings::default();
    for (rule, level) in &mut s.rules {
        if rule != "subsystem-cycle" && rule != "architecture" {
            *level = RuleLevel::Off;
        }
    }
    s
}
fn run(
    head: &Snapshot,
    h: &GraphMetrics,
    b: &GraphMetrics,
    d: &DiffResult,
    s: &Settings,
) -> crate::Evaluation {
    {
        let mut snapshot = head.clone();
        let keys: BTreeSet<_> = [&h.components, &b.components]
            .into_iter()
            .flat_map(|report| {
                report
                    .components
                    .iter()
                    .map(|c| &c.key)
                    .chain(report.cycles.iter().flatten())
                    .chain(report.mutual.iter().flat_map(|(a, b)| [a, b]))
                    .chain(report.edges.iter().flat_map(|e| [&e.from, &e.to]))
            })
            .collect();
        for key in keys {
            let (project, path) = key.0.split_once(':').unwrap();
            if !snapshot
                .subsystems
                .iter()
                .any(|s| s.project == project && s.path == path)
            {
                snapshot.subsystems.push(Subsystem {
                    project: project.into(),
                    path: path.into(),
                    ..Default::default()
                });
            }
        }
        let mut result = crate::evaluate(&RuleInput {
            head: &snapshot,
            head_metrics: h,
            base: Some((&snapshot, b)),
            diff: Some(d),
            settings: s,
            history: None,
            history_changed_modules: None,
        });
        result
            .checks
            .retain(|c| c.id == "architecture" || c.id == "subsystem-cycle");
        result
    }
}
#[test]
fn subsystem_cycle_new_reverse_call_and_inherited_pair() {
    let snapshot = Snapshot::default();
    let mut h = graph();
    let b = graph();
    let mut d = DiffResult::default();
    h.components.mutual = vec![(component("А"), component("Б"))];
    h.components.cycles = vec![vec![component("А"), component("Б")]];
    h.components.edges = vec![ComponentEdge {
        from: component("Б"),
        to: component("А"),
        sites: 1,
        module_pairs: vec![(key("Второй"), key("Первый"))],
        ..Default::default()
    }];
    d.sites_added.push(Edge {
        kind: EdgeKind::Call,
        form: CallForm::CommonModule,
        source: EdgeSource::Both,
        from_module: Some(key("Второй")),
        from_method: None,
        from_object: None,
        to: Target::Internal {
            module: key("Первый"),
            method: "Пуск".into(),
        },
        file: "Б.bsl".into(),
        line: 7,
        col: 0,
        method_line: 7,
        method_col: 0,
        method_end_col: 4,
    });
    let result = run(&snapshot, &h, &b, &d, &settings());
    assert_eq!(result.findings.len(), 1);
    assert_eq!(result.findings[0].rule, "subsystem-cycle");
    assert_eq!(
        result.findings[0].sites,
        [SiteRef {
            file: "Б.bsl".into(),
            line: 7
        }]
    );
    assert_eq!(
        result.findings[0].message,
        "New mutual dependency between subsystems `А`, `Б`. New calls created a reverse dependency:"
    );
    assert_eq!(result.checks, []);
    let inherited = run(&snapshot, &h, &h, &d, &settings());
    assert_eq!(inherited.findings, []);
    assert_eq!(
        inherited.checks,
        [Check {
            id: "subsystem-cycle".into(),
            text: "No new mutual subsystem dependencies.".into()
        }]
    );
}
#[test]
fn architecture_compares_contract_name_and_module_pair() {
    let snapshot = Snapshot::default();
    let mut h = graph();
    let mut d = DiffResult::default();
    let mut s = settings();
    s.architecture.forbidden.push(ArchitectureForbidden {
        name: "Запрет".into(),
        from: "А".into(),
        to: "Б".into(),
    });
    h.components.contract_violations.push(ContractViolation {
        contract: "Запрет".into(),
        from: key("Первый"),
        to: key("Второй"),
        sites: vec![
            SiteRef {
                file: "А.bsl".into(),
                line: 3
            };
            2
        ],
        ..Default::default()
    });
    assert_eq!(run(&snapshot, &h, &graph(), &d, &s).findings, []);
    d.sites_added = vec![
        Edge {
            from_module: Some(key("Первый")),
            to: Target::Internal {
                module: key("Второй"),
                method: "Пуск".into()
            },
            file: "А.bsl".into(),
            line: 3,
            ..Default::default()
        };
        2
    ];
    let result = run(&snapshot, &h, &h, &d, &s);
    assert_eq!(result.findings.len(), 1);
    assert!(result.findings[0].message.contains("forbidden direction"));
    assert_eq!(
        result.findings[0].sites,
        vec![
            SiteRef {
                file: "А.bsl".into(),
                line: 3
            };
            2
        ]
    );
    s.rules.insert("architecture".into(), RuleLevel::Block);
    assert_eq!(
        crate::decide(&run(&snapshot, &h, &h, &d, &s).findings, RunMode::Block).code,
        1
    );
    s.rules.insert("architecture".into(), RuleLevel::Off);
    assert_eq!(run(&snapshot, &h, &h, &d, &s).findings, []);
}
#[test]
fn analyze_partial_and_disabled_checks_stay_silent() {
    let mut snapshot = Snapshot::default();
    let h = graph();
    let mut b = graph();
    let d = DiffResult::default();
    let mut s = settings();
    assert_eq!(
        crate::evaluate(&RuleInput {
            head: &snapshot,
            head_metrics: &h,
            base: None,
            diff: None,
            settings: &s,
            history: None,
            history_changed_modules: None,
        }),
        crate::Evaluation::default()
    );
    b.components.components.clear();
    assert_eq!(run(&snapshot, &b, &b, &d, &s).checks, []);
    s.rules.insert("subsystem-cycle".into(), RuleLevel::Off);
    assert_eq!(run(&snapshot, &h, &b, &d, &s).checks, []);
    s.rules.insert("subsystem-cycle".into(), RuleLevel::Warn);
    snapshot.unparsed.push(UnparsedFile {
        file: "А.bsl".into(),
        line: None,
        reason: "error".into(),
    });
    assert_eq!(run(&snapshot, &h, &b, &d, &s).checks, []);
}
#[test]
fn component_rules_use_shared_labels_for_documents_and_common_modules() {
    for document in [false, true] {
        let from = if document {
            ModuleKey::new("Рабочий", "Document.Заказ", Some("ManagerModule"))
        } else {
            key("Заказ")
        };
        let snapshot = Snapshot {
            modules: vec![Module {
                key: from.clone(),
                project: "Рабочий".into(),
                owner: from.owner().into(),
                part: from.part().map(String::from),
                kind: if document {
                    ModuleKind::ManagerModule
                } else {
                    ModuleKind::CommonModule
                },
                name: "Заказ".into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        let mut h = graph();
        let b = graph();
        let mut d = DiffResult::default();
        h.components.mutual = vec![(component("А"), component("Б"))];
        h.components.edges.push(ComponentEdge {
            from: component("А"),
            to: component("Б"),
            module_pairs: vec![(from.clone(), key("Сосед"))],
            ..Default::default()
        });
        h.components.contract_violations.push(ContractViolation {
            sites: vec![SiteRef {
                file: "А.bsl".into(),
                line: 9,
            }],
            contract: "Запрет".into(),
            from: from.clone(),
            to: key("Сосед"),
            ..Default::default()
        });
        d.sites_added.push(Edge {
            kind: EdgeKind::Call,
            form: CallForm::Manager,
            source: EdgeSource::Both,
            from_module: Some(from),
            from_method: None,
            from_object: None,
            to: Target::Internal {
                module: key("Сосед"),
                method: "Пуск".into(),
            },
            file: "А.bsl".into(),
            line: 9,
            col: 0,
            method_line: 9,
            method_col: 0,
            method_end_col: 4,
        });
        let result = run(&snapshot, &h, &b, &d, &settings());
        assert_eq!(
            result
                .findings
                .iter()
                .map(|f| f.rule.as_str())
                .collect::<BTreeSet<_>>(),
            BTreeSet::from(["architecture", "subsystem-cycle"])
        );
        assert_eq!(result.findings.len(), 2);
        for finding in result.findings {
            if finding.rule == "architecture" {
                assert!(finding.message.contains(if document {
                    "`Document.Заказ/Manager`"
                } else {
                    "`Заказ`"
                }));
            }
            let text = format!(
                "{} {} {}",
                finding.title,
                finding.message,
                finding.advice.unwrap_or_default()
            );
            crate::tests::assert_display_labels(&text, if document { &["Заказ/Manager"] } else { &[] });
            assert_eq!(finding.cause, None);
        }
    }
}

#[test]
fn inherited_component_pairs_and_cycles_ignore_path_case_but_preserve_project_case() {
    let snapshot = Snapshot::default();
    let mut old = graph();
    old.components.mutual = vec![(component("А"), component("Б"))];
    old.components.cycles = vec![vec![component("А"), component("Б"), component("В")]];
    let mut head = old.clone();
    // Changing case also changes pair and strongly connected component ordering.
    head.components.mutual = vec![(component("Б"), component("а"))];
    head.components.cycles = vec![vec![component("Б"), component("В"), component("а")]];
    let mut settings = settings();
    settings.rules.insert("subsystem-cycle".into(), RuleLevel::Block);
    let result = run(&snapshot, &head, &old, &DiffResult::default(), &settings);
    assert_eq!(result.findings, []);
    assert_eq!(crate::decide(&result.findings, RunMode::Block).code, 0);
    assert_eq!(
        result.checks,
        [Check {
            id: "subsystem-cycle".into(),
            text: "No new mutual subsystem dependencies.".into()
        }]
    );
    head.components.cycles.clear();
    head.components.mutual = vec![(
        ComponentKey::new("рабочий", "А"),
        ComponentKey::new("рабочий", "Б"),
    )];
    let result = run(&snapshot, &head, &old, &DiffResult::default(), &settings);
    assert_eq!(result.findings.len(), 1);
    assert!(result.findings[0].message.contains("`рабочий: А`, `рабочий: Б`"));
}

#[test]
fn removing_a_reverse_edge_does_not_create_an_inherited_mutual_pair() {
    let snapshot = Snapshot::default();
    let mut old = graph();
    old.components.components.push(ComponentMetrics {
        key: component("В"),
        ..Default::default()
    });
    old.components.edges = [("А", "Б"), ("Б", "А"), ("Б", "В"), ("В", "Б")]
        .into_iter()
        .map(|(from, to)| ComponentEdge {
            from: component(from),
            to: component(to),
            sites: 1,
            module_pairs: vec![(key(from), key(to))],
            ..Default::default()
        })
        .collect();
    old.components.mutual = vec![(component("А"), component("Б")), (component("Б"), component("В"))];
    old.components.cycles = vec![vec![component("А"), component("Б"), component("В")]];
    let mut head = old.clone();
    // Remove only the third module's call to the second. The first two still call each other.
    head.components.edges.pop();
    head.components.mutual.pop();
    head.components.cycles = vec![vec![component("А"), component("Б")]];
    let result = run(&snapshot, &head, &old, &DiffResult::default(), &settings());
    assert_eq!(result.findings, []);
    assert_eq!(result.checks.len(), 1);
}

#[test]
fn architecture_only_reports_new_sites_even_when_membership_changes() {
    let mut h = graph();
    h.components.contract_violations.push(ContractViolation {
        contract: "Запрет".into(),
        from: key("Первый"),
        to: key("Второй"),
        sites: vec![
            SiteRef {
                file: "А.bsl".into(),
                line: 2,
            },
            SiteRef {
                file: "А.bsl".into(),
                line: 3,
            },
        ],
        ..Default::default()
    });
    let snapshot = Snapshot::default();
    let mut d = DiffResult::default();
    assert_eq!(run(&snapshot, &h, &graph(), &d, &settings()).findings, []);
    d.sites_added.push(Edge {
        from_module: Some(key("Первый")),
        to: Target::Internal {
            module: key("Второй"),
            method: "Пуск".into(),
        },
        file: "А.bsl".into(),
        line: 3,
        ..Default::default()
    });
    let result = run(&snapshot, &h, &h, &d, &settings());
    assert_eq!(result.findings.len(), 1);
    assert_eq!(
        result.findings[0].sites,
        [SiteRef {
            file: "А.bsl".into(),
            line: 3
        }]
    );
}

#[test]
fn subsystem_cycles_shrink_split_grow_and_join() {
    let snapshot = Snapshot::default();
    let mut b = graph();
    b.components.cycles = vec![vec![
        component("А"),
        component("Б"),
        component("В"),
        component("Г"),
    ]];
    for (groups, expected) in [
        (vec![vec!["А", "Б", "В"]], 0),
        (vec![vec!["А", "Б"], vec!["В", "Г"]], 0),
        (vec![vec!["А", "Б", "В", "Г", "Д"]], 1),
        (vec![vec!["А", "Д"]], 1),
    ] {
        let mut h = graph();
        h.components.cycles = groups
            .iter()
            .map(|g| g.iter().map(|s| component(s)).collect())
            .collect();
        assert_eq!(
            run(&snapshot, &h, &b, &DiffResult::default(), &settings())
                .findings
                .len(),
            expected,
            "{groups:?}"
        );
    }
}

#[test]
fn subsystem_rename_and_reparent_by_uuid_preserve_old_cycles() {
    let base = Snapshot {
        subsystems: ["А", "Б"]
            .iter()
            .enumerate()
            .map(|(i, path)| Subsystem {
                project: "Рабочий".into(),
                path: (*path).into(),
                name: (*path).into(),
                uuid: i.to_string(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    for path in ["НовоеИмя", "Родитель/А"] {
        let mut head = base.clone();
        head.subsystems[0].path = path.into();
        let mut b = graph();
        b.components.mutual = vec![(component("А"), component("Б"))];
        b.components.cycles = vec![vec![component("А"), component("Б")]];
        let mut h = graph();
        h.components.mutual = vec![(component(path), component("Б"))];
        h.components.cycles = vec![vec![component(path), component("Б")]];
        let result = crate::evaluate(&RuleInput {
            head: &head,
            head_metrics: &h,
            base: Some((&base, &b)),
            diff: Some(&DiffResult::default()),
            settings: &settings(),
            history: None,
            history_changed_modules: None,
        });
        assert_eq!(result.findings, [], "{path}");
    }
}

#[test]
fn subsystem_cycle_sites_exclude_new_calls_on_old_forward_dependency() {
    let mut b = graph();
    let forward = ComponentEdge {
        from: component("А"),
        to: component("Б"),
        module_pairs: vec![(key("Первый"), key("Второй"))],
        ..Default::default()
    };
    b.components.edges.push(forward.clone());
    let mut h = b.clone();
    h.components.edges.push(ComponentEdge {
        from: component("Б"),
        to: component("А"),
        module_pairs: vec![(key("Второй"), key("Первый"))],
        ..Default::default()
    });
    h.components.mutual.push((component("А"), component("Б")));
    let d = DiffResult {
        sites_added: [("Первый", "Второй", 3), ("Второй", "Первый", 2)]
            .into_iter()
            .map(|(a, b, line)| Edge {
                from_module: Some(key(a)),
                to: Target::Internal {
                    module: key(b),
                    method: "Пуск".into(),
                },
                file: format!("{a}.bsl"),
                line,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    let result = run(&Snapshot::default(), &h, &b, &d, &settings());
    assert_eq!(result.findings.len(), 1);
    assert_eq!(
        result.findings[0].sites,
        [SiteRef {
            file: "Второй.bsl".into(),
            line: 2
        }]
    );
}

#[test]
fn architecture_explains_each_contract_kind_and_direction() {
    for (kind, text, advice) in [
        (
            0,
            "layers: `Данные` must not call `Интерфейс` (call from `Первый` to `Второй`)",
            "from `Данные` to `Интерфейс`",
        ),
        (
            1,
            "forbidden direction: `Данные` must not call `Интерфейс` (call from `Первый` to `Второй`)",
            "forbidden call",
        ),
        (
            2,
            "independent groups: `Данные` must not call `Интерфейс` (call from `Первый` to `Второй`)",
            "independent groups",
        ),
        (3, "interface only", "interface module"),
    ] {
        let mut s = settings();
        match kind {
            0 => s.architecture.layers.push(ArchitectureLayers {
                name: "Правило".into(),
                order: vec!["Интерфейс".into(), "Логика".into(), "Данные".into()],
            }),
            1 => s.architecture.forbidden.push(ArchitectureForbidden {
                name: "Правило".into(),
                from: "Данные".into(),
                to: "Интерфейс".into(),
            }),
            2 => s.architecture.independent.push(ArchitectureIndependent {
                name: "Правило".into(),
                groups: vec!["Данные".into(), "Интерфейс".into()],
            }),
            _ => s.architecture.only_through.push(ArchitectureOnlyThrough {
                name: "Правило".into(),
                group: "Интерфейс".into(),
                modules: vec!["Вход".into()],
            }),
        }
        let mut h = graph();
        h.components.contract_violations.push(ContractViolation {
            contract: "Правило".into(),
            from_group: (kind != 3).then(|| "Данные".into()),
            to_group: Some("Интерфейс".into()),
            from: key("Первый"),
            to: key("Второй"),
            sites: vec![SiteRef {
                file: "А.bsl".into(),
                line: 2,
            }],
            ..Default::default()
        });
        let d = DiffResult {
            sites_added: vec![Edge {
                from_module: Some(key("Первый")),
                to: Target::Internal {
                    module: key("Второй"),
                    method: "Пуск".into(),
                },
                file: "А.bsl".into(),
                line: 2,
                ..Default::default()
            }],
            ..Default::default()
        };
        let result = run(&Snapshot::default(), &h, &graph(), &d, &s);
        assert_eq!(result.findings.len(), 1);
        let f = &result.findings[0];
        assert!(f.message.contains(text), "{}", f.message);
        assert!(f.message.contains("`Первый`") && f.message.contains("`Второй`"));
        assert!(f.advice.as_deref().unwrap().contains(advice));
        assert!(!f.message.contains("line"));
    }
}

#[test]
fn architecture_uses_shared_novelty_after_method_rename_or_move() {
    for (module, method) in [("Второй", "НовоеИмя"), ("Третий", "Пуск")] {
        let mut h = graph();
        h.components.contract_violations.push(ContractViolation {
            contract: "Запрет".into(),
            from: key(module),
            to: key("Первый"),
            sites: vec![SiteRef {
                file: format!("{module}.bsl"),
                line: 3,
            }],
            ..Default::default()
        });
        // Head settings and modules reproduce the same violation in base.
        let mut s = settings();
        s.architecture.forbidden.push(ArchitectureForbidden {
            name: "Запрет".into(),
            from: "Низ".into(),
            to: "Верх".into(),
        });
        s.architecture.groups = vec![
            ArchitectureGroup {
                name: "Низ".into(),
                modules: vec![module.into()],
                ..Default::default()
            },
            ArchitectureGroup {
                name: "Верх".into(),
                modules: vec!["Первый".into()],
                ..Default::default()
            },
        ];
        let mut snapshot = Snapshot {
            modules: [module, "Первый"]
                .iter()
                .map(|n| Module {
                    key: key(n),
                    project: "Рабочий".into(),
                    role: ProjectRole::Production,
                    owner: format!("CommonModule.{n}"),
                    name: (*n).into(),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        };
        snapshot.edges.push(Edge {
            from_module: Some(key(module)),
            from_method: Some(method.into()),
            to: Target::Internal {
                module: key("Первый"),
                method: "Пуск".into(),
            },
            file: format!("{module}.bsl"),
            line: 3,
            ..Default::default()
        });
        let d = DiffResult {
            methods_moved: vec![MovedMethod {
                from: key("Второй"),
                to: key(module),
                method: "Пуск".into(),
                to_method: method.into(),
                basis: MoveBasis::NameAndBody,
                ..Default::default()
            }],
            ..Default::default()
        };
        // The diff already matched the old site. The rule must leave it matched.
        assert_eq!(run(&snapshot, &h, &graph(), &d, &s).findings, []);
    }
}

#[test]
fn architecture_only_through_describes_boundary_without_unrelated_names() {
    let mut s = settings();
    s.architecture.only_through.push(ArchitectureOnlyThrough {
        name: "Вход".into(),
        group: "Б".into(),
        modules: vec!["Вход*".into()],
    });
    s.architecture.groups.push(ArchitectureGroup {
        name: "Б".into(),
        modules: vec!["ВходА".into(), "ВходБ".into(), "Второй".into()],
        ..Default::default()
    });
    let snapshot = Snapshot {
        modules: ["ВходБ", "ВходА", "ВходТест", "ВходЛишний", "Первый", "Второй"]
            .iter()
            .map(|n| Module {
                key: key(n),
                project: "Рабочий".into(),
                role: if *n == "ВходТест" {
                    ProjectRole::Test
                } else {
                    ProjectRole::Production
                },
                owner: format!("CommonModule.{n}"),
                name: (*n).into(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    let mut h = graph();
    h.components.contract_violations.push(ContractViolation {
        entry_modules: vec![key("ВходА"), key("ВходБ")],
        from_group: None,
        to_group: Some("Б".into()),
        contract: "Вход".into(),
        from: key("Первый"),
        to: key("Второй"),
        sites: vec![SiteRef {
            file: "А.bsl".into(),
            line: 2,
        }],
    });
    let d = DiffResult {
        sites_added: vec![Edge {
            from_module: Some(key("Первый")),
            to: Target::Internal {
                module: key("Второй"),
                method: "Пуск".into(),
            },
            file: "А.bsl".into(),
            line: 2,
            ..Default::default()
        }],
        ..Default::default()
    };
    let result = run(&snapshot, &h, &graph(), &d, &s);
    assert_eq!(result.findings.len(), 1);
    assert_eq!(
        result.findings[0].message,
        "Contract `Вход` violated: interface only: `Первый` calls `Второй` directly, bypassing the entry point of group `Б`. Allowed entry modules: `ВходА`, `ВходБ`."
    );
}

#[test]
fn architecture_only_through_without_entries_explains_closed_group() {
    let mut s = settings();
    s.architecture.groups.push(ArchitectureGroup {
        name: "Б".into(),
        modules: vec!["Второй".into()],
        ..Default::default()
    });
    s.architecture.only_through.push(ArchitectureOnlyThrough {
        name: "Вход".into(),
        group: "Б".into(),
        modules: vec![],
    });
    let edge = Edge {
        from_module: Some(key("Первый")),
        to: Target::Internal {
            module: key("Второй"),
            method: "Пуск".into(),
        },
        file: "А.bsl".into(),
        line: 2,
        ..Default::default()
    };
    let snapshot = Snapshot {
        modules: ["Первый", "Второй"]
            .iter()
            .map(|n| Module {
                key: key(n),
                project: "Рабочий".into(),
                owner: format!("CommonModule.{n}"),
                name: (*n).into(),
                methods: vec![Method {
                    name: "Пуск".into(),
                    export: true,
                    ..Default::default()
                }],
                ..Default::default()
            })
            .collect(),
        edges: vec![edge.clone()],
        ..Default::default()
    };
    let mut h = graph();
    h.components.contract_violations.push(ContractViolation {
        contract: "Вход".into(),
        from: key("Первый"),
        to: key("Второй"),
        sites: vec![SiteRef {
            file: "А.bsl".into(),
            line: 2,
        }],
        ..Default::default()
    });
    let d = DiffResult {
        sites_added: vec![edge],
        ..Default::default()
    };
    let result = run(&snapshot, &h, &graph(), &d, &s);
    assert_eq!(result.findings.len(), 1);
    assert_eq!(
        result.findings[0].message,
        "Contract `Вход` violated: interface only: `Первый` calls `Второй`, but the group has no configured entry point."
    );
    assert_eq!(
        result.findings[0].advice.as_deref(),
        Some("remove the external call or specify a group interface module in the contract settings.")
    );
}

/// The architecture rule gives two possible reasons for existing sites. A module rename cannot cause this
/// because base uses masks with head names.
#[test]
fn architecture_became_text_names_move_and_membership_but_not_module_rename() {
    assert_eq!(
        text::BECAME_ONE,
        "An existing call became a violation in this MR because a caller or callee moved or subsystem membership changed."
    );
    assert_eq!(
        text::BECAME_MANY,
        "Existing calls became violations in this MR because a caller or callee moved or subsystem membership changed."
    );
    for tail in [text::BECAME_ONE, text::BECAME_MANY] {
        assert!(!tail.contains("renamed"), "{tail}");
    }
}
