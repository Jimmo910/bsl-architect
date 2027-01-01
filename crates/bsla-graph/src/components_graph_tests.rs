use super::*;

#[test]
fn only_through_entries_are_resolved_inside_the_named_group() {
    let snapshot = sample(
        &[("Заплаты", &["ВходА", "Закрытый"]), ("Чужая", &["ВходЛишний"])],
        &[("Клиент", "Закрытый")],
    );
    let settings = ArchitectureSettings {
        groups: vec![ArchitectureGroup {
            name: "Заплаты".into(),
            subsystems: vec!["Заплаты".into()],
            ..Default::default()
        }],
        only_through: vec![ArchitectureOnlyThrough {
            name: "Вход".into(),
            group: "Заплаты".into(),
            modules: vec!["Вход*".into()],
        }],
        ..Default::default()
    };
    let violations = contract_violations(&snapshot, &settings, &BTreeMap::new());
    assert_eq!(violations.len(), 1);
    assert_eq!(violations[0].entry_modules, [module("ВходА").key]);
    assert_eq!(violations[0].to, module("Закрытый").key);
}

fn module(name: &str) -> Module {
    Module {
        key: ModuleKey::new("Рабочий", &format!("CommonModule.{name}"), None),
        project: "Рабочий".into(),
        owner: format!("CommonModule.{name}"),
        name: name.into(),
        lines: 10,
        kind: ModuleKind::CommonModule,
        methods: vec![Method {
            name: "Пуск".into(),
            export: true,
            ..Default::default()
        }],
        ..Default::default()
    }
}
fn sample(membership: &[(&str, &[&str])], calls: &[(&str, &str)]) -> Snapshot {
    let names: BTreeSet<_> = membership
        .iter()
        .flat_map(|(_, names)| names.iter().copied())
        .chain(calls.iter().flat_map(|(a, b)| [*a, *b]))
        .collect();
    let modules: Vec<_> = names.into_iter().map(module).collect();
    Snapshot {
        projects: vec![Project {
            name: "Рабочий".into(),
            role: ProjectRole::Production,
            configuration_name: "Рабочий".into(),
            uuid: "1".into(),
            is_extension: true,
            name_prefix: None,
        }],
        object_belongings: modules
            .iter()
            .map(|m| (object_key(&m.key), Belonging::Own))
            .collect(),
        modules,
        subsystems: membership
            .iter()
            .map(|(path, names)| Subsystem {
                project: "Рабочий".into(),
                path: (*path).into(),
                name: path.rsplit('/').next().unwrap().into(),
                parent: path.rsplit_once('/').map(|(p, _)| p.into()),
                belonging: Belonging::Own,
                content: names.iter().map(|n| format!("CommonModule.{n}")).collect(),
                in_command_interface: false,
                ..Default::default()
            })
            .collect(),
        edges: calls
            .iter()
            .enumerate()
            .map(|(i, (a, b))| Edge {
                kind: EdgeKind::Call,
                form: CallForm::CommonModule,
                source: EdgeSource::Both,
                from_module: Some(module(a).key),
                from_method: Some("Пуск".into()),
                from_object: None,
                to: Target::Internal {
                    module: module(b).key,
                    method: "Пуск".into(),
                },
                file: format!("{a}.bsl"),
                line: i as u32 + 2,
                col: 0,
                method_line: i as u32 + 2,
                method_col: 0,
                method_end_col: 4,
            })
            .collect(),
        ..Default::default()
    }
}
fn key(name: &str) -> ComponentKey {
    ComponentKey::new("Рабочий", name)
}
#[test]
fn shared_membership_multiple_membership_and_unplaced_objects() {
    let s = sample(
        &[
            ("А", &["Первый", "Общий"]),
            ("Б", &["Второй", "Общий"]),
            ("В", &["Третий"]),
        ],
        &[
            ("Первый", "Общий"),
            ("Общий", "Второй"),
            ("Общий", "Третий"),
            ("Вне", "Первый"),
        ],
    );
    let r = report(&s);
    assert_eq!(
        r.edges
            .iter()
            .map(|e| (e.from.clone(), e.to.clone(), e.sites))
            .collect::<Vec<_>>(),
        [(key("А"), key("В"), 1), (key("Б"), key("В"), 1)]
    );
    assert_eq!(
        r.components
            .iter()
            .map(|m| (
                m.key.clone(),
                m.objects,
                m.modules,
                m.lines,
                m.ce,
                m.ca,
                m.instability
            ))
            .collect::<Vec<_>>(),
        [
            (key("А"), 2, 2, 20, 1, 0, Some(1.0)),
            (key("Б"), 2, 2, 20, 1, 0, Some(1.0)),
            (key("В"), 1, 1, 10, 0, 2, Some(0.0))
        ]
    );
    assert_eq!(r.mutual, []);
    assert_eq!(r.cycles, Vec::<Vec<ComponentKey>>::new());
}
#[test]
fn mutual_three_node_cycle_and_ancestor_exclusion() {
    let mut s = sample(
        &[("А", &["Первый"]), ("Б", &["Второй"]), ("В", &["Третий"])],
        &[
            ("Первый", "Второй"),
            ("Второй", "Первый"),
            ("Второй", "Третий"),
            ("Третий", "Первый"),
        ],
    );
    let r = report(&s);
    assert_eq!(r.mutual, [(key("А"), key("Б"))]);
    assert_eq!(r.cycles, [vec![key("А"), key("Б"), key("В")]]);
    let edges = vec![
        ComponentEdge {
            from: key("А"),
            to: key("А/Б"),
            ..Default::default()
        },
        ComponentEdge {
            from: key("А/Б"),
            to: key("А"),
            ..Default::default()
        },
    ];
    assert_eq!(mutual_pairs(&edges), []);
    s.modules.reverse();
    s.edges.reverse();
    s.subsystems.reverse();
    assert_eq!(report(&s), r);
}
#[test]
fn interface_counts_one_of_two_modules_and_one_of_ten_methods() {
    let mut s = sample(
        &[("А", &["Клиент"]), ("Б", &["Один", "Девять"]), ("В", &["Другой"])],
        &[("Клиент", "Один"), ("Другой", "Девять")],
    );
    let nine = s.modules.iter_mut().find(|m| m.name == "Девять").unwrap();
    nine.methods = (0..9)
        .map(|i| Method {
            name: if i == 0 {
                "Пуск".into()
            } else {
                format!("Метод{i}")
            },
            export: true,
            visibility: Visibility::Public,
            ..Default::default()
        })
        .collect();
    let r = report(&s);
    let edge = &r.edges[0];
    assert_eq!(
        (
            edge.interface_methods,
            edge.used_methods,
            edge.interface_modules,
            edge.used_modules
        ),
        (10, 1, 2, 1)
    );
    assert_eq!(edge.module_pairs, [(module("Клиент").key, module("Один").key)]);
    s.modules.iter_mut().for_each(|m| m.role = ProjectRole::Test);
    assert_eq!(report(&s).edges, []);
}
#[test]
fn same_subsystem_name_in_two_production_projects_is_distinct() {
    let mut s = sample(&[("А", &["Первый"])], &[]);
    let mut other = s.clone();
    other.projects[0].name = "Другой".into();
    other.modules[0].key = ModuleKey::new("Другой", "CommonModule.Первый", None);
    other.modules[0].project = "Другой".into();
    other.subsystems[0].project = "Другой".into();
    s.projects.extend(other.projects);
    s.modules.extend(other.modules);
    s.subsystems.extend(other.subsystems);
    s.object_belongings
        .insert("Другой:CommonModule.Первый".into(), Belonging::Own);
    let r = report(&s);
    assert_eq!(
        r.components.iter().map(|m| &m.key.0).collect::<Vec<_>>(),
        ["Другой:А", "Рабочий:А"]
    );
}
fn settings() -> ArchitectureSettings {
    ArchitectureSettings {
        groups: vec![
            ArchitectureGroup {
                name: "Верх".into(),
                modules: vec!["Первый".into()],
                ..Default::default()
            },
            ArchitectureGroup {
                name: "Низ".into(),
                subsystems: vec!["Б".into()],
                ..Default::default()
            },
        ],
        layers: vec![ArchitectureLayers {
            name: "Слои".into(),
            order: vec!["Верх".into(), "Низ".into()],
        }],
        forbidden: vec![ArchitectureForbidden {
            name: "Запрет".into(),
            from: "Верх".into(),
            to: "Низ".into(),
        }],
        independent: vec![ArchitectureIndependent {
            name: "Раздел".into(),
            groups: vec!["Верх".into(), "Низ".into()],
        }],
        only_through: vec![ArchitectureOnlyThrough {
            name: "Вход".into(),
            group: "Низ".into(),
            modules: vec!["Второй".into()],
        }],
    }
}
#[test]
fn all_four_contract_kinds_positive_and_negative() {
    let s = sample(
        &[("А", &["Первый"]), ("Б/Дочь", &["Второй", "Закрытый"])],
        &[
            ("Первый", "Второй"),
            ("Второй", "Первый"),
            ("Первый", "Закрытый"),
            ("Второй", "Закрытый"),
        ],
    );
    let settings = settings();
    assert_eq!(validate_architecture(&s, &settings), Ok(()));
    let violations = contract_violations(&s, &settings, &BTreeMap::new());
    assert_eq!(
        violations
            .iter()
            .map(|v| (v.contract.as_str(), v.from.clone(), v.to.clone()))
            .collect::<Vec<_>>(),
        [
            ("Вход", module("Первый").key, module("Закрытый").key),
            ("Запрет", module("Первый").key, module("Второй").key),
            ("Запрет", module("Первый").key, module("Закрытый").key),
            ("Раздел", module("Второй").key, module("Первый").key),
            ("Раздел", module("Первый").key, module("Второй").key),
            ("Раздел", module("Первый").key, module("Закрытый").key),
            ("Слои", module("Второй").key, module("Первый").key)
        ]
    );
    assert_eq!(
        violations.iter().find(|v| v.contract == "Слои").unwrap().sites,
        [SiteRef {
            file: "Второй.bsl".into(),
            line: 3
        }]
    );
    let negative = sample(
        &[("А", &["Первый"]), ("Б/Дочь", &["Второй", "Закрытый"])],
        &[("Второй", "Закрытый")],
    );
    assert_eq!(contract_violations(&negative, &settings, &BTreeMap::new()), []);
}

#[test]
fn interface_usage_includes_calls_hidden_from_graph_by_shared_membership() {
    let s = sample(
        &[("А", &["Клиент", "Общий"]), ("Б", &["Один", "Общий"])],
        &[("Клиент", "Один"), ("Клиент", "Общий")],
    );
    let r = report(&s);
    assert_eq!(
        r.edges,
        [ComponentEdge {
            from: key("А"),
            to: key("Б"),
            sites: 1,
            module_pairs: vec![(module("Клиент").key, module("Один").key)],
            interface_methods: 2,
            used_methods: 2,
            interface_modules: 2,
            used_modules: 2,
        }]
    );
}

#[test]
fn two_calls_on_one_line_preserve_contract_site_multiplicity_after_normalization() {
    let mut s = sample(
        &[("А", &["Первый"]), ("Б", &["Второй"])],
        &[("Первый", "Второй"), ("Первый", "Второй")],
    );
    s.edges[1].line = s.edges[0].line;
    s.edges[1].method_line = s.edges[0].method_line;
    s.edges[1].col = 20;
    s.edges[1].method_col = 20;
    s.edges[1].method_end_col = 24;
    let mut settings = settings();
    settings.layers.clear();
    settings.independent.clear();
    settings.only_through.clear();
    let mut r = report_with_settings(&s, &settings);
    let expected = vec![ContractViolation {
        contract: "Запрет".into(),
        from_group: Some("Верх".into()),
        to_group: Some("Низ".into()),
        from: module("Первый").key,
        to: module("Второй").key,
        sites: vec![
            SiteRef {
                file: "Первый.bsl".into(),
                line: 2
            };
            2
        ],
        ..Default::default()
    }];
    assert_eq!(r.contract_violations, expected);
    r.normalize();
    assert_eq!(r.contract_violations, expected);
}

#[test]
fn architecture_module_masks_match_nfc_and_nfd_for_membership_and_entry() {
    for (declared, pattern) in [
        ("МойСервис", "Мои\u{306}Сервис"),
        ("Мои\u{306}Сервис", "МойСервис"),
    ] {
        let s = sample(&[], &[("Клиент", declared)]);
        let mut settings = ArchitectureSettings {
            groups: vec![ArchitectureGroup {
                name: "Данные".into(),
                modules: vec![pattern.into()],
                ..Default::default()
            }],
            only_through: vec![ArchitectureOnlyThrough {
                name: "Вход".into(),
                group: "Данные".into(),
                modules: vec![pattern.into()],
            }],
            ..Default::default()
        };
        assert_eq!(validate_architecture(&s, &settings), Ok(()));
        assert_eq!(contract_violations(&s, &settings, &BTreeMap::new()), []);
        settings.only_through[0].modules.clear();
        let violations = contract_violations(&s, &settings, &BTreeMap::new());
        assert_eq!(violations.len(), 1);
        assert_eq!(
            (&violations[0].contract, &violations[0].from, &violations[0].to),
            (&"Вход".to_string(), &module("Клиент").key, &module(declared).key)
        );
    }
}
#[test]
fn dead_masks_and_empty_groups_name_the_record() {
    let s = sample(&[("А", &["Первый"]), ("Б", &["Второй"])], &[]);
    for (modules, subsystems, needle) in [
        (vec!["Нет"], vec![], "group has no modules"),
        (vec!["Первый", "Нет"], vec![], "pattern \"Нет\""),
        (vec!["Первый"], vec!["Нет"], "subsystem \"Нет\""),
    ] {
        let settings = ArchitectureSettings {
            groups: vec![ArchitectureGroup {
                name: "Запись".into(),
                modules: modules.into_iter().map(String::from).collect(),
                subsystems: subsystems.into_iter().map(String::from).collect(),
            }],
            ..Default::default()
        };
        let error = validate_architecture(&s, &settings).unwrap_err();
        assert!(error.contains("Запись") && error.contains(needle), "{error}");
    }
}
#[test]
fn base_violations_use_head_names_after_rename() {
    let s = sample(&[("А", &["Старый"]), ("Б", &["Второй"])], &[("Старый", "Второй")]);
    let settings = settings();
    let renames = BTreeMap::from([(module("Старый").key, module("Первый").key)]);
    let r = contract_violations(&s, &settings, &renames);
    assert_eq!(
        r.iter().map(|v| v.contract.as_str()).collect::<Vec<_>>(),
        ["Запрет", "Раздел"]
    );
    assert_eq!(r[0].from, module("Старый").key);
}

#[test]
fn public_interface_unplaced_caller_and_internal_exports_are_distinct() {
    let mut s = sample(&[("Б", &["Первый"])], &[("Вне", "Первый")]);
    s.modules
        .iter_mut()
        .find(|m| m.name == "Первый")
        .unwrap()
        .methods
        .push(Method {
            name: "Закрытый".into(),
            export: true,
            ..Default::default()
        });
    let r = report(&s);
    assert_eq!(r.edges, []);
    s.subsystems.push(Subsystem {
        project: "Рабочий".into(),
        path: "А".into(),
        name: "А".into(),
        parent: None,
        belonging: Belonging::Own,
        content: vec!["CommonModule.Вне".into()],
        in_command_interface: false,
        ..Default::default()
    });
    let r = report(&s);
    assert_eq!((r.edges[0].interface_methods, r.edges[0].used_methods), (1, 1));
    s.edges[0].kind = EdgeKind::ByName;
    assert_eq!(report(&s).edges, []);
}

#[test]
fn contracts_allow_same_group_downward_and_interface_calls() {
    let mut s = sample(
        &[("А", &["Первый"]), ("Б", &["Второй", "Закрытый"])],
        &[("Первый", "Второй"), ("Второй", "Закрытый")],
    );
    let mut settings = settings();
    // Only the reverse direction is forbidden. Calls within the lower layer are allowed.
    settings.forbidden[0].from = "Низ".into();
    settings.forbidden[0].to = "Верх".into();
    settings.independent.clear();
    assert_eq!(validate_architecture(&s, &settings), Ok(()));
    assert_eq!(contract_violations(&s, &settings, &BTreeMap::new()), []);

    // By-name references and test calls cannot violate production graph rules.
    s.edges = sample(&[], &[("Второй", "Первый")]).edges;
    s.edges[0].kind = EdgeKind::ByName;
    assert_eq!(contract_violations(&s, &settings, &BTreeMap::new()), []);
    s.edges[0].kind = EdgeKind::Call;
    s.modules.iter_mut().find(|m| m.name == "Второй").unwrap().role = ProjectRole::Test;
    assert_eq!(contract_violations(&s, &settings, &BTreeMap::new()), []);
}

#[test]
fn renamed_interface_entry_does_not_turn_old_calls_into_violations() {
    let s = sample(
        &[("А", &["Первый"]), ("Б", &["Старый", "Закрытый"])],
        &[("Первый", "Старый"), ("Первый", "Закрытый")],
    );
    let settings = ArchitectureSettings {
        groups: vec![ArchitectureGroup {
            name: "Интерфейс".into(),
            modules: vec!["Новый".into(), "Закрытый".into()],
            ..Default::default()
        }],
        only_through: vec![ArchitectureOnlyThrough {
            name: "Вход".into(),
            group: "Интерфейс".into(),
            modules: vec!["Новый".into()],
        }],
        ..Default::default()
    };
    let renames = BTreeMap::from([(module("Старый").key, module("Новый").key)]);
    assert_eq!(
        contract_violations(&s, &settings, &renames),
        [ContractViolation {
            entry_modules: vec![module("Старый").key],
            from_group: None,
            to_group: Some("Интерфейс".into()),
            contract: "Вход".into(),
            from: module("Первый").key,
            to: module("Закрытый").key,
            sites: vec![SiteRef {
                file: "Первый.bsl".into(),
                line: 3
            }],
        }]
    );
}

#[test]
fn interface_denominator_includes_unplaced_callers_but_not_unused_internal_exports() {
    let mut s = sample(
        &[("А", &["Клиент"]), ("Б", &["Первый", "Второй"])],
        &[("Клиент", "Первый"), ("Вне", "Второй"), ("Клиент", "Первый")],
    );
    let target = s.modules.iter_mut().find(|m| m.name == "Первый").unwrap();
    target.methods.extend([
        Method {
            name: "Публичный".into(),
            export: true,
            visibility: Visibility::Public,
            ..Default::default()
        },
        Method {
            name: "Служебный".into(),
            export: true,
            visibility: Visibility::Internal,
            ..Default::default()
        },
        Method {
            name: "Локальный".into(),
            visibility: Visibility::Public,
            ..Default::default()
        },
    ]);
    let r = report(&s);
    assert_eq!(
        r.edges,
        [ComponentEdge {
            from: key("А"),
            to: key("Б"),
            sites: 2,
            module_pairs: vec![(module("Клиент").key, module("Первый").key)],
            interface_methods: 3,
            used_methods: 1,
            interface_modules: 2,
            used_modules: 1,
        }]
    );
    assert_eq!(
        r.components
            .iter()
            .map(|c| (c.ce, c.ca, c.instability))
            .collect::<Vec<_>>(),
        [(1, 0, Some(1.0)), (0, 1, Some(0.0))]
    );
}

#[test]
fn component_metrics_count_an_owner_once_and_keep_empty_components() {
    let mut s = sample(&[("А", &["Первый"]), ("Б", &[])], &[]);
    let owner = "Document.Заказ";
    s.object_belongings
        .insert(format!("Рабочий:{owner}"), Belonging::Own);
    s.subsystems[0].content.push(owner.into());
    for (part, kind, lines) in [
        ("ManagerModule", ModuleKind::ManagerModule, 20),
        ("ObjectModule", ModuleKind::ObjectModule, 30),
    ] {
        s.modules.push(Module {
            key: ModuleKey::new("Рабочий", owner, Some(part)),
            project: "Рабочий".into(),
            owner: owner.into(),
            part: Some(part.into()),
            kind,
            lines,
            ..Default::default()
        });
    }
    let r = report(&s);
    assert_eq!(
        r.components,
        [
            ComponentMetrics {
                key: key("А"),
                objects: 2,
                modules: 3,
                lines: 60,
                ..Default::default()
            },
            ComponentMetrics {
                key: key("Б"),
                ..Default::default()
            },
        ]
    );
    assert_eq!(r.edges, []);
}

#[test]
fn internal_only_export_is_not_component_interface() {
    let s = sample(&[("А", &["К"]), ("Б", &["X", "Y"])], &[("К", "X"), ("X", "Y")]);
    let r = report(&s);
    assert_eq!(r.edges.len(), 1);
    let e = &r.edges[0];
    assert_eq!((&e.from, &e.to), (&key("А"), &key("Б")));
    assert_eq!(
        (
            e.interface_methods,
            e.used_methods,
            e.interface_modules,
            e.used_modules
        ),
        (1, 1, 1, 1)
    );
}

#[test]
fn only_through_empty_entry_list_closes_group_to_external_calls() {
    let snapshot = sample(&[], &[("Первый", "Второй")]);
    let settings = ArchitectureSettings {
        groups: vec![ArchitectureGroup {
            name: "Б".into(),
            modules: vec!["Второй".into()],
            ..Default::default()
        }],
        only_through: vec![ArchitectureOnlyThrough {
            name: "Вход".into(),
            group: "Б".into(),
            modules: vec![],
        }],
        ..Default::default()
    };
    assert_eq!(validate_architecture(&snapshot, &settings), Ok(()));
    assert_eq!(
        report_with_settings(&snapshot, &settings).contract_violations,
        [ContractViolation {
            contract: "Вход".into(),
            from_group: None,
            to_group: Some("Б".into()),
            from: module("Первый").key,
            to: module("Второй").key,
            sites: vec![SiteRef {
                file: "Первый.bsl".into(),
                line: 2
            }],
            ..Default::default()
        }]
    );
}

#[test]
fn contract_groups_follow_each_contract_and_skip_intermediate_layers() {
    let snapshot = sample(
        &[("Состав", &["Пакеты", "Формы", "Логика", "Вход"])],
        &[("Пакеты", "Формы")],
    );
    let settings = ArchitectureSettings {
        groups: [
            ("Данные", vec!["Пакеты"]),
            ("Интерфейс", vec!["Формы", "Вход"]),
            ("Логика", vec!["Логика"]),
            ("Отчёты", vec!["Пакеты"]),
            ("Обмен", vec!["Формы"]),
        ]
        .into_iter()
        .map(|(name, modules)| ArchitectureGroup {
            name: name.into(),
            modules: modules.into_iter().map(str::to_owned).collect(),
            ..Default::default()
        })
        .collect(),
        layers: vec![ArchitectureLayers {
            name: "Слои".into(),
            order: vec!["Интерфейс".into(), "Логика".into(), "Данные".into()],
        }],
        forbidden: vec![ArchitectureForbidden {
            name: "Запрет".into(),
            from: "Отчёты".into(),
            to: "Обмен".into(),
        }],
        independent: vec![ArchitectureIndependent {
            name: "Независимость".into(),
            groups: vec!["Данные".into(), "Интерфейс".into()],
        }],
        only_through: vec![ArchitectureOnlyThrough {
            name: "Вход".into(),
            group: "Интерфейс".into(),
            modules: vec!["Вход".into()],
        }],
    };
    assert_eq!(validate_architecture(&snapshot, &settings), Ok(()));
    let violations = contract_violations(&snapshot, &settings, &BTreeMap::new());
    assert_eq!(
        violations
            .iter()
            .map(|v| (
                v.contract.as_str(),
                v.from_group.as_deref(),
                v.to_group.as_deref(),
                v.entry_modules.clone()
            ))
            .collect::<Vec<_>>(),
        [
            ("Вход", None, Some("Интерфейс"), vec![module("Вход").key]),
            ("Запрет", Some("Отчёты"), Some("Обмен"), vec![]),
            ("Независимость", Some("Данные"), Some("Интерфейс"), vec![]),
            ("Слои", Some("Данные"), Some("Интерфейс"), vec![]),
        ]
    );
    let mut reordered = snapshot.clone();
    reordered.modules.reverse();
    let mut reordered_settings = settings.clone();
    reordered_settings.groups.reverse();
    assert_eq!(
        contract_violations(&reordered, &reordered_settings, &BTreeMap::new()),
        violations
    );
    let allowed = sample(
        &[("Состав", &["Пакеты", "Формы", "Логика", "Вход"])],
        &[("Логика", "Пакеты")],
    );
    assert_eq!(contract_violations(&allowed, &settings, &BTreeMap::new()), []);
}

/// Subsystem with UUID and common module members. Derive parent and name from the path.
fn identified(uuid: &str, path: &str, content: &[&str]) -> Subsystem {
    Subsystem {
        uuid: uuid.into(),
        project: "Рабочий".into(),
        path: path.into(),
        name: path.rsplit('/').next().unwrap_or(path).into(),
        parent: path.rsplit_once('/').map(|(parent, _)| parent.into()),
        belonging: Belonging::Own,
        content: content.iter().map(|n| format!("CommonModule.{n}")).collect(),
        ..Default::default()
    }
}

/// Snapshot with own common modules, subsystems and no calls.
fn with_subsystems(objects: &[&str], subsystems: Vec<Subsystem>) -> Snapshot {
    let mut s = sample(&[], &[]);
    s.modules = objects.iter().map(|name| module(name)).collect();
    s.object_belongings = s
        .modules
        .iter()
        .map(|m| (object_key(&m.key), Belonging::Own))
        .collect();
    s.subsystems = subsystems;
    s
}

fn paths(list: &[Subsystem]) -> Vec<(&str, &str, &[String])> {
    list.iter()
        .map(|s| (s.path.as_str(), s.uuid.as_str(), s.content.as_slice()))
        .collect()
}

fn names(items: &[&str]) -> Vec<String> {
    items.iter().map(|n| format!("CommonModule.{n}")).collect()
}

#[test]
fn base_side_subsystems_use_head_paths_base_content_and_created_subsystems() {
    let base = with_subsystems(
        &["X", "Y", "Z", "W"],
        vec![
            identified("a", "А", &["X", "Y"]),
            identified("b", "Б", &["Z"]),
            identified("g", "Г", &["W"]),
        ],
    );
    let head = with_subsystems(
        &["X", "Y", "Z", "W"],
        vec![
            identified("a", "А2", &["X"]),
            identified("b", "Б", &["Z", "Y"]),
            identified("v", "В", &["Z"]),
        ],
    );
    let list = base_side_subsystems(&base, &head, &BTreeMap::new());
    // Matches use the head path with base members. Created subsystems use head members and deleted ones
    // retain their own.
    let (x_y, z, w) = (names(&["X", "Y"]), names(&["Z"]), names(&["W"]));
    assert_eq!(
        paths(&list),
        vec![
            ("А2", "a", x_y.as_slice()),
            ("Б", "b", z.as_slice()),
            ("В", "v", z.as_slice()),
            ("Г", "g", w.as_slice()),
        ]
    );
    let index = ComponentIndex::with_subsystems(&base, &list);
    let components = |name: &str| index.object_components(&object_key(&module(name).key)).to_vec();
    assert_eq!(components("X"), vec![key("А2")]);
    assert_eq!(components("Y"), vec![key("А2")]);
    assert_eq!(components("Z"), vec![key("Б"), key("В")]);
    assert_eq!(components("W"), vec![key("Г")]);
    // The snapshot index sees the original base paths.
    let own = ComponentIndex::new(&base);
    assert_eq!(own.object_components(&object_key(&module("Y").key)), [key("А")]);
}

#[test]
fn base_side_subsystems_translate_renamed_objects_in_created_subsystems() {
    let base = with_subsystems(&["Старый"], vec![]);
    let head = with_subsystems(&["Новый"], vec![identified("v", "В", &["Новый"])]);
    let object = object_key(&module("Старый").key);
    let renames = BTreeMap::from([(
        "Рабочий:commonmodule.новый".to_string(),
        "Рабочий:commonmodule.старый".to_string(),
    )]);
    let list = base_side_subsystems(&base, &head, &renames);
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].path, "В");
    let index = ComponentIndex::with_subsystems(&base, &list);
    assert_eq!(index.object_components(&object), [key("В")]);
    let untranslated = base_side_subsystems(&base, &head, &BTreeMap::new());
    let index = ComponentIndex::with_subsystems(&base, &untranslated);
    assert_eq!(index.object_components(&object), []);
}

#[test]
fn base_side_deleted_subsystem_follows_translated_parent() {
    let mut child = identified("d", "П/Д", &["X"]);
    child.parent = Some("П".into());
    let base = with_subsystems(&["X"], vec![identified("p", "П", &[]), child]);
    let head = with_subsystems(&["X"], vec![identified("p", "Q", &[])]);
    let list = base_side_subsystems(&base, &head, &BTreeMap::new());
    assert_eq!(
        list.iter()
            .map(|s| (s.path.as_str(), s.parent.as_deref()))
            .collect::<Vec<_>>(),
        vec![("Q", None), ("Q/Д", Some("Q"))]
    );
    assert_eq!(list[1].name, "Д");
    assert_eq!(list[1].content, names(&["X"]));
    let index = ComponentIndex::with_subsystems(&base, &list);
    let object = object_key(&module("X").key);
    assert_eq!(index.container_keys, BTreeSet::from([key("Q")]));
    assert_eq!(index.object_components(&object), [key("Q/Д")]);
    assert_eq!(index.object_containers(&object), []);
}

/// The MR deletes a child, renames its parent and creates a child with the same name under the new path.
/// Translating the deleted path would merge memberships, so retain the base path and parent for the deleted
/// child.
#[test]
fn base_side_deleted_subsystem_keeps_its_path_when_translated_path_is_taken_by_a_created_one() {
    let mut deleted = identified("d", "П/Д", &["X"]);
    deleted.parent = Some("П".into());
    let base = with_subsystems(&["X", "Y"], vec![identified("p", "П", &[]), deleted]);
    let head = with_subsystems(
        &["X", "Y"],
        vec![identified("p", "Q", &[]), identified("n", "Q/Д", &["Y"])],
    );
    let list = base_side_subsystems(&base, &head, &BTreeMap::new());
    let (y, x) = (names(&["Y"]), names(&["X"]));
    assert_eq!(
        paths(&list),
        vec![
            ("Q", "p", [].as_slice()),
            ("Q/Д", "n", y.as_slice()),
            ("П/Д", "d", x.as_slice()),
        ]
    );
    assert_eq!(list[2].parent.as_deref(), Some("П"));
    let index = ComponentIndex::with_subsystems(&base, &list);
    assert_eq!(
        index.object_components(&object_key(&module("X").key)),
        [key("П/Д")]
    );
    assert_eq!(
        index.object_components(&object_key(&module("Y").key)),
        [key("Q/Д")]
    );
    // Translate the parent when paths do not collide. Compare paths case-insensitively.
    let head = with_subsystems(
        &["X", "Y"],
        vec![identified("p", "Q", &[]), identified("n", "q/д", &["Y"])],
    );
    let list = base_side_subsystems(&base, &head, &BTreeMap::new());
    assert_eq!(
        list.iter().map(|s| s.path.as_str()).collect::<Vec<_>>(),
        ["Q", "q/д", "П/Д"]
    );
}

#[test]
fn contract_violations_with_index_resolve_head_paths_on_base() {
    let calls = [("Второй", "Первый")];
    let mut base = sample(&[("А", &["Первый"]), ("Б", &["Второй"])], &calls);
    base.subsystems[0].uuid = "a".into();
    base.subsystems[1].uuid = "b".into();
    let mut head = sample(&[("А", &["Первый"]), ("ОбменДанными", &["Второй"])], &calls);
    head.subsystems[0].uuid = "a".into();
    head.subsystems[1].uuid = "b".into();
    let settings = ArchitectureSettings {
        groups: vec![
            ArchitectureGroup {
                name: "Верх".into(),
                modules: vec!["Первый".into()],
                ..Default::default()
            },
            ArchitectureGroup {
                name: "Низ".into(),
                subsystems: vec!["ОбменДанными".into()],
                ..Default::default()
            },
        ],
        forbidden: vec![ArchitectureForbidden {
            name: "Запрет".into(),
            from: "Низ".into(),
            to: "Верх".into(),
        }],
        ..Default::default()
    };
    let list = base_side_subsystems(&base, &head, &BTreeMap::new());
    let index = ComponentIndex::with_subsystems(&base, &list);
    let violations = contract_violations_with_index(&base, &index, &settings, &BTreeMap::new());
    assert_eq!(
        violations
            .iter()
            .map(|v| (v.contract.as_str(), v.from.clone(), v.to.clone(), v.sites.clone()))
            .collect::<Vec<_>>(),
        vec![(
            "Запрет",
            module("Второй").key,
            module("Первый").key,
            vec![SiteRef {
                file: "Второй.bsl".into(),
                line: 2
            }]
        )]
    );
    // The base snapshot index cannot find the group at its head path.
    assert_eq!(
        contract_violations_with_index(&base, &ComponentIndex::new(&base), &settings, &BTreeMap::new()),
        []
    );
    assert_eq!(contract_violations(&base, &settings, &BTreeMap::new()), []);
}
