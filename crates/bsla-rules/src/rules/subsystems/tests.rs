use super::*;

pub(super) fn has_remainder(message: &str) -> bool {
    message.split(" and ").skip(1).any(|tail| {
        tail.split_once(" more")
            .is_some_and(|(n, _)| n.parse::<usize>().is_ok_and(|count| count > 0))
    })
}

pub(super) fn scene(names: &[&str], placed: &[&str]) -> Snapshot {
    let modules: Vec<_> = names
        .iter()
        .map(|n| Module {
            key: ModuleKey::new("Рабочий", &format!("CommonModule.{n}"), None),
            owner: format!("CommonModule.{n}"),
            project: "Рабочий".into(),
            name: (*n).into(),
            kind: ModuleKind::CommonModule,
            role: ProjectRole::Production,
            belonging: Belonging::Own,
            ..Default::default()
        })
        .collect();
    Snapshot {
        projects: vec![Project {
            name: "Рабочий".into(),
            role: ProjectRole::Production,
            ..Default::default()
        }],
        object_belongings: modules
            .iter()
            .map(|m| (object_key(&m.key), Belonging::Own))
            .collect(),
        modules,
        subsystems: vec![Subsystem {
            project: "Рабочий".into(),
            path: "Подсистема".into(),
            name: "Подсистема".into(),
            belonging: Belonging::Own,
            content: placed.iter().map(|n| format!("CommonModule.{n}")).collect(),
            ..Default::default()
        }],
        ..Default::default()
    }
}
pub(super) fn run(
    base: &Snapshot,
    head: &Snapshot,
    settings: &Settings,
    diff: &DiffResult,
) -> crate::Evaluation {
    let bm = bsla_graph::metrics(base, settings, &Default::default());
    let hm = bsla_graph::metrics(head, settings, &Default::default());
    crate::evaluate(&RuleInput {
        head,
        head_metrics: &hm,
        base: Some((base, &bm)),
        diff: Some(diff),
        settings,
        history: None,
        history_changed_modules: None,
    })
}
pub(super) fn settings() -> Settings {
    let mut s = Settings::default();
    s.rules
        .retain(|r, _| ["subsystem-cohesion", "subsystem-suggestion", "no-subsystem"].contains(&r.as_str()));
    s.components.dump_share = 1.0;
    s.components.suggest_min_objects = 3;
    s
}
fn rules(e: &crate::Evaluation) -> Vec<&str> {
    e.findings.iter().map(|f| f.rule.as_str()).collect()
}
#[test]
fn cohesion_detects_new_isolate_and_large_group_split_but_not_singleton_merger() {
    let settings = settings();
    let base = scene(&["А", "АКлиент", "АСервер", "Фон"], &["А", "АКлиент", "АСервер"]);
    let head = scene(
        &["А", "АКлиент", "АСервер", "Посторонний", "Фон"],
        &["А", "АКлиент", "АСервер", "Посторонний"],
    );
    let e = run(&base, &head, &settings, &DiffResult::default());
    assert_eq!(rules(&e), ["subsystem-cohesion"]);
    assert!(e[0].message.contains("Посторонний"));
    assert!(
        e[0].message
            .contains("3 objects (`А`, `АКлиент`, `АСервер`, common stem `А`)")
    );
    assert!(e[0].message.contains("1 object (`Посторонний`)"));
    let mut base = scene(&["А", "Б", "В", "Г"], &["А", "Б", "В", "Г"]);
    let mut head = base.clone();
    let link = |a: usize, b: usize| Edge {
        kind: EdgeKind::Call,
        from_module: Some(base.modules[a].key.clone()),
        to: Target::Internal {
            module: base.modules[b].key.clone(),
            method: "М".into(),
        },
        ..Default::default()
    };
    head.edges.push(link(0, 1));
    assert_eq!(
        rules(&run(&base, &head, &settings, &DiffResult::default())),
        Vec::<&str>::new()
    );
    base.edges = vec![link(0, 1), link(1, 2), link(2, 3)];
    head.edges = vec![link(0, 1), link(2, 3)];
    assert_eq!(
        rules(&run(&base, &head, &settings, &DiffResult::default())),
        ["subsystem-cohesion"]
    );
}
#[test]
fn no_subsystem_only_new_own_objects_and_container_setting() {
    let settings = settings();
    let base = scene(&["Старый"], &[]);
    let mut head = scene(&["Старый", "Новый"], &[]);
    let e = run(&base, &head, &settings, &DiffResult::default());
    assert_eq!(rules(&e), ["no-subsystem"]);
    assert!(e[0].message.contains("`Новый` is outside"));
    head.subsystems[0].content = vec!["CommonModule.Новый".into()];
    assert_eq!(
        rules(&run(&base, &head, &settings, &DiffResult::default())),
        Vec::<&str>::new()
    );
    head.subsystems.push(Subsystem {
        project: "Рабочий".into(),
        path: "Подсистема/Лист".into(),
        name: "Лист".into(),
        parent: Some("Подсистема".into()),
        belonging: Belonging::Own,
        ..Default::default()
    });
    let e = run(&base, &head, &settings, &DiffResult::default());
    assert_eq!(rules(&e), ["no-subsystem"]);
    assert!(e[0].message.contains("only to the parent subsystem `Подсистема`"));
    let mut allowed = settings.clone();
    allowed.components.container_is_placement = true;
    assert_eq!(
        rules(&run(&base, &head, &allowed, &DiffResult::default())),
        Vec::<&str>::new()
    );
    allowed = settings.clone();
    allowed.components.exempt = vec!["Новый".into()];
    assert_eq!(
        rules(&run(&base, &head, &allowed, &DiffResult::default())),
        Vec::<&str>::new()
    );
    head.subsystems.clear();
    assert_eq!(
        rules(&run(&base, &head, &settings, &DiffResult::default())),
        Vec::<&str>::new()
    );
    head = scene(&["Старый", "Новый"], &[]);
    head.object_belongings
        .insert("Рабочий:CommonModule.Новый".into(), Belonging::Adopted);
    head.modules[1].belonging = Belonging::Adopted;
    assert_eq!(
        rules(&run(&base, &head, &settings, &DiffResult::default())),
        Vec::<&str>::new()
    );
}
#[test]
fn suggestion_only_new_name_or_new_object_and_info_does_not_change_exit() {
    let settings = settings();
    let base = scene(&["ЗаплатыА", "ЗаплатыБ"], &[]);
    let mut head = scene(&["ЗаплатыА", "ЗаплатыБ", "ЗаплатыВ"], &[]);
    head.subsystems.clear();
    for b in [1, 2] {
        head.edges.push(Edge {
            kind: EdgeKind::Call,
            from_module: Some(head.modules[0].key.clone()),
            to: Target::Internal {
                module: head.modules[b].key.clone(),
                method: "М".into(),
            },
            ..Default::default()
        });
    }
    let e = run(&base, &head, &settings, &DiffResult::default());
    assert_eq!(rules(&e), ["subsystem-suggestion"]);
    assert_eq!(crate::decide(&e, RunMode::Block).code, 0);
    assert!(e[0].message.contains("`Заплаты`"));
    assert_eq!(
        rules(&run(&head, &head, &settings, &DiffResult::default())),
        Vec::<&str>::new()
    );
    let base = head;
    let mut head = base.clone();
    let extra = scene(&["ЗаплатыГ"], &[]);
    head.modules.extend(extra.modules);
    head.object_belongings.extend(extra.object_belongings);
    head.edges.push(Edge {
        kind: EdgeKind::Call,
        from_module: Some(head.modules[0].key.clone()),
        to: Target::Internal {
            module: head.modules[3].key.clone(),
            method: "М".into(),
        },
        ..Default::default()
    });
    let expanded = run(&base, &head, &settings, &DiffResult::default());
    assert_eq!(rules(&expanded), ["subsystem-suggestion"]);
    assert!(expanded[0].message.contains("`Заплаты`: 4 objects"));
    assert_eq!(crate::decide(&expanded, RunMode::Block).code, 0);
}

#[test]
fn adopted_working_callers_create_an_info_suggestion_without_new_own_objects() {
    let settings = settings();
    let mut base = scene(&["ЗаплатыА", "ЗаплатыБ", "ЗаплатыВ", "Первый", "Второй"], &[]);
    for caller in [3, 4] {
        base.modules[caller].belonging = Belonging::Adopted;
        base.object_belongings
            .insert(object_key(&base.modules[caller].key), Belonging::Adopted);
    }
    let mut head = base.clone();
    for caller in [3, 4] {
        for target in 0..3 {
            head.edges.push(Edge {
                kind: EdgeKind::Call,
                from_module: Some(head.modules[caller].key.clone()),
                to: Target::Internal {
                    module: head.modules[target].key.clone(),
                    method: "Выполнить".into(),
                },
                ..Default::default()
            });
        }
    }
    // A new group name triggers info even without new own objects.
    let e = run(&base, &head, &settings, &DiffResult::default());
    assert_eq!(rules(&e), ["subsystem-suggestion"]);
    assert_eq!(e[0].level, Level::Info);
    assert_eq!(
        e[0].message,
        "Suggested subsystem `Заплаты`: 3 objects (`ЗаплатыА`, `ЗаплатыБ`, `ЗаплатыВ`), shared callers 2, internal call sites 0."
    );
    assert_eq!(crate::decide(&e, RunMode::Block).code, 0);
    // An inherited group and a test caller create no new suggestion.
    assert_eq!(
        rules(&run(&head, &head, &settings, &DiffResult::default())),
        Vec::<&str>::new()
    );
    head.modules[4].role = ProjectRole::Test;
    assert_eq!(
        rules(&run(&base, &head, &settings, &DiffResult::default())),
        Vec::<&str>::new()
    );
}

#[test]
fn removing_empty_child_preserves_direct_membership_for_cohesion() {
    let names = ["А", "АКлиент", "АСервер", "АПовтИсп"];
    let mut base = scene(&names, &names);
    base.subsystems.push(Subsystem {
        project: "Рабочий".into(),
        path: "Подсистема/Пустой".into(),
        parent: Some("Подсистема".into()),
        ..Default::default()
    });
    let mut head = base.clone();
    head.subsystems.pop();
    let measured = bsla_graph::metrics(&head, &settings(), &Default::default());
    assert_eq!(
        (
            measured.components.components[0].dump,
            measured.components.components[0].groups.len()
        ),
        (true, 1)
    );
    assert_eq!(
        rules(&run(&base, &head, &settings(), &DiffResult::default())),
        Vec::<&str>::new()
    );
    // Detect a new unrelated object after a container becomes a leaf.
    let mut extra = scene(&["Чужой"], &["Чужой"]);
    head.modules.append(&mut extra.modules);
    head.object_belongings.extend(extra.object_belongings);
    head.subsystems[0].content.push("CommonModule.Чужой".into());
    assert_eq!(
        rules(&run(&base, &head, &settings(), &DiffResult::default())),
        ["subsystem-cohesion"]
    );
}

#[test]
fn added_isolate_is_named_even_beyond_the_five_part_preview() {
    let mut core: Vec<String> = vec!["Ядро".into()];
    core.extend(
        [
            "КлиентСервер",
            "ВызовСервера",
            "ПовтИсп",
            "Переопределяемый",
            "Клиент",
            "Сервер",
            "Глобальный",
            "ПолныеПрава",
        ]
        .iter()
        .map(|s| format!("Ядро{s}")),
    );
    core.extend(["А", "Б", "В", "Г"].map(String::from));
    let names: Vec<_> = core.iter().map(String::as_str).collect();
    let mut base = scene(&names, &names);
    base.modules.extend(scene(&["Фон"], &[]).modules);
    base.object_belongings
        .insert("Рабочий:CommonModule.Фон".into(), Belonging::Own);
    core.push("Ячейка".into());
    let names: Vec<_> = core.iter().map(String::as_str).collect();
    let mut head = scene(&names, &names);
    // A share of 14/15 rules out a dump, leaving only the new singleton condition.
    head.modules.extend(scene(&["Фон"], &[]).modules);
    head.object_belongings
        .insert("Рабочий:CommonModule.Фон".into(), Belonging::Own);
    let e = run(&base, &head, &settings(), &DiffResult::default());
    assert_eq!(rules(&e), ["subsystem-cohesion"]);
    assert!(
        e[0].message.contains("Added: `Ячейка`. Parts:"),
        "{}",
        e[0].message
    );
}

#[test]
fn cohesion_action_uses_suggestion_for_the_cause_instead_of_old_core() {
    let core = ["ОбменА", "ОбменБ", "ОбменВ", "ОбменГ"];
    let base = scene(&core, &core);
    let mut head = scene(
        &[
            "ОбменА",
            "ОбменБ",
            "ОбменВ",
            "ОбменГ",
            "ПечатьА",
            "ПечатьБ",
            "ПечатьВ",
        ],
        &["ОбменА", "ОбменБ", "ОбменВ", "ОбменГ", "ПечатьА"],
    );
    for (a, b) in [(0, 1), (1, 2), (2, 3), (4, 5), (5, 6)] {
        head.edges.push(Edge {
            kind: EdgeKind::Call,
            from_module: Some(head.modules[a].key.clone()),
            to: Target::Internal {
                module: head.modules[b].key.clone(),
                method: "М".into(),
            },
            ..Default::default()
        });
    }
    let e = run(&base, &head, &settings(), &DiffResult::default());
    let f = e
        .findings
        .iter()
        .find(|f| f.rule == "subsystem-cohesion")
        .unwrap();
    // Include the action once in the finding with no separate advice.
    assert_eq!(f.advice, None);
    assert!(f.message.ends_with(
        "Action: move the related part into suggested subsystem `Печать` and check for unrelated objects."
    ));
    assert_eq!(f.message.matches("move the related part").count(), 1);
    assert!(!f.message.contains("suggested subsystem `Обмен`"));
    // New large parts in an existing empty leaf also qualify.
    let base = scene(&["Фон"], &[]);
    let mut head = scene(
        &[
            "ОбменА",
            "ОбменБ",
            "ОбменВ",
            "ОбменГ",
            "ОбменД",
            "ПечатьА",
            "ПечатьБ",
            "ПечатьВ",
            "ПечатьГ",
            "ПечатьД",
            "Фон",
        ],
        &["ОбменА", "ОбменБ", "ПечатьА", "ПечатьБ"],
    );
    for (a, b) in [(0, 1), (1, 2), (2, 3), (3, 4), (5, 6), (6, 7), (7, 8), (8, 9)] {
        head.edges.push(Edge {
            kind: EdgeKind::Call,
            from_module: Some(head.modules[a].key.clone()),
            to: Target::Internal {
                module: head.modules[b].key.clone(),
                method: "М".into(),
            },
            ..Default::default()
        });
    }
    let mut tie_settings = settings();
    tie_settings.components.generic_stems.clear();
    let e = run(&base, &head, &tie_settings, &DiffResult::default());
    let f = e
        .findings
        .iter()
        .find(|f| f.rule == "subsystem-cohesion")
        .unwrap();
    assert_eq!(f.advice, None);
    assert!(f.message.ends_with(
        "Action: move the related part into suggested subsystem `Обмен` and check for unrelated objects."
    ));
    assert_eq!(f.message.matches("move the related part").count(), 1);
}

#[test]
fn part_description_omits_extension_prefix_from_common_stem() {
    let mut head = scene(
        &["ПадьЛуг_Печора", "ПадьЛуг_Обмен", "Запрос", "ЗапросКлиент", "Фон"],
        &["ПадьЛуг_Печора", "ПадьЛуг_Обмен", "Запрос", "ЗапросКлиент"],
    );
    head.projects[0].name_prefix = Some("ПадьЛуг_".into());
    head.edges.push(Edge {
        kind: EdgeKind::Call,
        from_module: Some(head.modules[0].key.clone()),
        to: Target::Internal {
            module: head.modules[1].key.clone(),
            method: "М".into(),
        },
        ..Default::default()
    });
    let base = scene(&[], &[]);
    let e = run(&base, &head, &settings(), &DiffResult::default());
    let f = e
        .findings
        .iter()
        .find(|f| f.rule == "subsystem-cohesion")
        .unwrap();
    assert!(f.message.contains("common stem `Запрос`"));
    assert!(!f.message.contains("common stem `ПадьЛуг`"), "{}", f.message);
}
#[test]
fn inherited_violation_survives_method_rename_and_move_without_findings() {
    let settings = settings();
    let mut base = scene(&["ЗаплатыА", "ЗаплатыБ", "ЗаплатыВ"], &[]);
    base.modules[0].methods = vec![
        Method {
            name: "СтароеИмя".into(),
            name_line: 1,
            line_start: 1,
            line_end: 2,
            body_hash: hash::sha256_hex(&[]),
            ..Default::default()
        },
        Method {
            name: "Перенесённый".into(),
            name_line: 4,
            line_start: 4,
            line_end: 5,
            body_hash: hash::sha256_hex(&[]),
            ..Default::default()
        },
    ];
    let mut head = base.clone();
    head.modules[0].methods[0].name = "НовоеИмя".into();
    let moved = head.modules[0].methods.remove(1);
    head.modules[1].methods.push(moved);
    let diff = DiffResult {
        methods_moved: vec![MovedMethod {
            from: base.modules[0].key.clone(),
            to: head.modules[1].key.clone(),
            method: "Перенесённый".into(),
            to_method: "Перенесённый".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    assert_eq!(rules(&run(&base, &head, &settings, &diff)), Vec::<&str>::new());
}
#[test]
fn subsystem_rename_without_membership_change_has_no_quality_findings() {
    let settings = settings();
    let names = ["А", "АКлиент", "Б", "БКлиент"];
    let mut base = scene(&names, &names);
    let mut metadata = serde_json::to_value(&base.subsystems[0]).unwrap();
    metadata["uuid"] = serde_json::json!("3a6c11de-d964-43e3-a570-20cb322d2b8a");
    base.subsystems[0] = serde_json::from_value(metadata).unwrap();
    let mut head = base.clone();
    head.subsystems[0].path = "ДругоеИмя".into();
    head.subsystems[0].name = "ДругоеИмя".into();
    assert_eq!(
        rules(&run(&base, &head, &settings, &DiffResult::default())),
        Vec::<&str>::new()
    );
}
#[test]
fn subsystem_rule_texts_use_shared_labels_guard() {
    let settings = settings();
    let base = scene(&[], &[]);
    let mut head = scene(&["ЗаплатыА", "ЗаплатыБ", "ЗаплатыВ", "Заказ"], &[]);
    head.modules[3].key = ModuleKey::new("Рабочий", "Document.Заказ", Some("ManagerModule"));
    head.modules[3].owner = "Document.Заказ".into();
    head.modules[3].kind = ModuleKind::ManagerModule;
    head.object_belongings.remove("Рабочий:CommonModule.Заказ");
    head.object_belongings
        .insert("Рабочий:Document.Заказ".into(), Belonging::Own);
    for b in [1, 2] {
        head.edges.push(Edge {
            kind: EdgeKind::Call,
            from_module: Some(head.modules[0].key.clone()),
            to: Target::Internal {
                module: head.modules[b].key.clone(),
                method: "М".into(),
            },
            ..Default::default()
        });
    }
    head.subsystems[0].content = head.modules.iter().map(|m| m.owner.clone()).collect();
    let result = run(&base, &head, &settings, &DiffResult::default());
    assert!(result.findings.iter().any(|f| f.rule == "subsystem-cohesion"));
    for f in &result.findings {
        let text = format!("{} {} {:?}", f.title, f.message, f.advice);
        crate::tests::assert_display_labels(&text, &["Заказ"]);
        assert!(!text.contains("Рабочий:"), "{text}");
    }
    head.subsystems[0].content.clear();
    let result = run(&base, &head, &settings, &DiffResult::default());
    assert_eq!(
        result
            .findings
            .iter()
            .filter(|f| f.rule == "no-subsystem")
            .count(),
        4
    );
    assert_eq!(
        result
            .findings
            .iter()
            .filter(|f| f.rule == "subsystem-suggestion")
            .count(),
        1
    );
    for f in &result.findings {
        let text = format!("{} {} {:?}", f.title, f.message, f.advice);
        crate::tests::assert_display_labels(&text, &["Заказ"]);
        assert!(!text.contains("Рабочий:"), "{text}");
    }
    assert!(
        result
            .findings
            .iter()
            .any(|f| f.message.contains("`Document.Заказ`"))
    );
}

// Keep the action in the finding at every severity. Empty advice prevents a duplicate "What to do" line.
#[test]
fn cohesion_action_is_in_the_message_once_and_advice_is_empty_at_every_level() {
    let isolate_base = scene(&["А", "АКлиент", "АСервер", "Фон"], &["А", "АКлиент", "АСервер"]);
    let isolate_head = scene(
        &["А", "АКлиент", "АСервер", "Посторонний", "Фон"],
        &["А", "АКлиент", "АСервер", "Посторонний"],
    );
    let dump_names = ["А", "АКлиент", "АСервер", "АПовтИсп"];
    let dump_base = scene(&dump_names, &dump_names);
    let dump_head = scene(
        &["А", "АКлиент", "АСервер", "АПовтИсп", "АГлобальный"],
        &["А", "АКлиент", "АСервер", "АПовтИсп", "АГлобальный"],
    );
    for (base, head, dump_share, action, reason) in [
        (
            &isolate_base,
            &isolate_head,
            1.0,
            "Action: move the related part to a separate subsystem or remove the unrelated object.",
            "unrelated parts",
        ),
        (
            &dump_base,
            &dump_head,
            0.4,
            "Action: assign objects to child subsystems.",
            "high module share",
        ),
    ] {
        for (rule_level, level) in [
            (RuleLevel::Info, Level::Info),
            (RuleLevel::Warn, Level::Warn),
            (RuleLevel::Block, Level::Block),
        ] {
            let mut settings = settings();
            settings.components.dump_share = dump_share;
            settings.rules.insert("subsystem-cohesion".into(), rule_level);
            let result = run(base, head, &settings, &DiffResult::default());
            assert_eq!(rules(&result), ["subsystem-cohesion"], "{action}");
            let finding = &result.findings[0];
            assert_eq!(finding.level, level, "{action}");
            assert_eq!(finding.advice, None, "{action}");
            assert!(finding.message.contains(reason), "{}", finding.message);
            assert!(finding.message.ends_with(action), "{}", finding.message);
            assert_eq!(
                finding.message.matches("Action:").count(),
                1,
                "{}",
                finding.message
            );
        }
    }
}

#[test]
fn cohesion_new_mixed_and_dump_addition_are_distinct_cases() {
    let mut settings = settings();
    let mut base = scene(&["А", "АКлиент", "Б", "БКлиент", "Фон"], &[]);
    base.subsystems.clear();
    let head = scene(
        &["А", "АКлиент", "Б", "БКлиент", "Фон"],
        &["А", "АКлиент", "Б", "БКлиент"],
    );
    let result = run(&base, &head, &settings, &DiffResult::default());
    assert_eq!(rules(&result), ["subsystem-cohesion"]);
    settings.components.dump_share = 0.4;
    let base = scene(
        &["А", "АКлиент", "АСервер", "АПовтИсп"],
        &["А", "АКлиент", "АСервер", "АПовтИсп"],
    );
    let head = scene(
        &["А", "АКлиент", "АСервер", "АПовтИсп", "АГлобальный"],
        &["А", "АКлиент", "АСервер", "АПовтИсп", "АГлобальный"],
    );
    let result = run(&base, &head, &settings, &DiffResult::default());
    assert_eq!(rules(&result), ["subsystem-cohesion"]);
    assert!(result[0].message.contains("high module share"));
    assert_eq!(
        rules(&run(&head, &head, &settings, &DiffResult::default())),
        Vec::<&str>::new()
    );
    settings.components.interface_only = vec!["Подсистема".into()];
    assert_eq!(
        rules(&run(&base, &head, &settings, &DiffResult::default())),
        Vec::<&str>::new()
    );
}
#[test]
fn quality_checks_require_complete_diff_enabled_rules_and_applicable_objects() {
    let settings = settings();
    let base = scene(&["А"], &["А"]);
    let head = scene(&["А", "Б"], &["А", "Б"]);
    let result = run(&base, &head, &settings, &DiffResult::default());
    assert_eq!(
        result
            .checks
            .iter()
            .filter(|c| ["subsystem-cohesion", "no-subsystem"].contains(&c.id.as_str()))
            .map(|c| c.id.as_str())
            .collect::<Vec<_>>(),
        ["subsystem-cohesion", "no-subsystem"]
    );
    let mut broken = head.clone();
    broken.unparsed.push(UnparsedFile {
        file: "А.bsl".into(),
        line: None,
        reason: "error".into(),
    });
    assert_eq!(
        run(&base, &broken, &settings, &DiffResult::default()).checks,
        Vec::<Check>::new()
    );
    let mut off = settings.clone();
    off.rules.clear();
    assert_eq!(
        run(&base, &head, &off, &DiffResult::default())
            .checks
            .iter()
            .filter(|c| ["subsystem-cohesion", "no-subsystem"].contains(&c.id.as_str()))
            .count(),
        0
    );
    let measured = bsla_graph::metrics(&head, &settings, &Default::default());
    let result = crate::evaluate(&RuleInput {
        head: &head,
        head_metrics: &measured,
        base: None,
        diff: None,
        settings: &settings,
        history: None,
        history_changed_modules: None,
    });
    assert_eq!((result.findings, result.checks), (vec![], vec![]));
}

#[test]
fn unplaced_object_message_names_existing_component_from_shared_label_context() {
    let settings = settings();
    let mut base = scene(&["Цель"], &["Цель"]);
    let mut head = scene(&["Цель", "Новый"], &["Цель"]);
    base.subsystems[0].path = "ПодсистемаНовый".into();
    head.subsystems[0].path = "ПодсистемаНовый".into();
    base.subsystems[0].name = "ПодсистемаНовый".into();
    head.subsystems[0].name = "ПодсистемаНовый".into();
    for line in 1..=3 {
        head.edges.push(Edge {
            kind: EdgeKind::Call,
            from_module: Some(head.modules[1].key.clone()),
            to: Target::Internal {
                module: head.modules[0].key.clone(),
                method: "Выполнить".into(),
            },
            line,
            ..Default::default()
        });
    }
    let result = run(&base, &head, &settings, &DiffResult::default());
    assert_eq!(rules(&result), ["no-subsystem"]);
    assert_eq!(
        result[0].message,
        "New object `Новый` is outside all subsystems. Hint: add to existing subsystem `ПодсистемаНовый` (by name)."
    );
    assert_eq!(result[0].sites, vec![]);
}

#[test]
fn first_module_of_existing_metadata_object_does_not_make_the_object_new() {
    let settings = settings();
    let mut base = scene(&["Старый"], &[]);
    base.object_belongings
        .insert("Рабочий:CommonModule.РанееБезКода".into(), Belonging::Own);
    let head = scene(&["Старый", "РанееБезКода"], &[]);
    assert_eq!(
        rules(&run(&base, &head, &settings, &DiffResult::default())),
        Vec::<&str>::new()
    );
}

#[test]
fn moving_nested_form_or_command_does_not_rename_its_owner() {
    for part in ["Form.Основная", "Command.Запуск"] {
        let mut base = scene(&["Заказ"], &[]);
        base.modules[0].key = ModuleKey::new("Рабочий", "Document.Заказ", Some("ManagerModule"));
        base.modules[0].owner = "Document.Заказ".into();
        base.object_belongings.remove("Рабочий:CommonModule.Заказ");
        base.object_belongings
            .insert("Рабочий:Document.Заказ".into(), Belonging::Own);
        let mut head = scene(&["Заказ", "Отгрузка"], &[]);
        head.modules[0] = base.modules[0].clone();
        head.object_belongings.remove("Рабочий:CommonModule.Заказ");
        head.object_belongings
            .insert("Рабочий:Document.Заказ".into(), Belonging::Own);
        let from = ModuleKey::new("Рабочий", "Document.Заказ", Some(part));
        head.modules[1].key = ModuleKey::new("Рабочий", "Document.Отгрузка", Some(part));
        head.modules[1].owner = "Document.Отгрузка".into();
        head.object_belongings.remove("Рабочий:CommonModule.Отгрузка");
        head.object_belongings
            .insert("Рабочий:Document.Отгрузка".into(), Belonging::Own);
        let diff = DiffResult {
            modules_renamed: vec![Renamed {
                from,
                to: head.modules[1].key.clone(),
                uuid: "форма-или-команда".into(),
            }],
            ..Default::default()
        };
        // A nested module UUID cannot hide a new owner even if the old one remains.
        let e = run(&base, &head, &settings(), &diff);
        assert_eq!(rules(&e), ["no-subsystem"]);
        assert_eq!(
            e[0].message,
            "New object `Document.Отгрузка` is outside all subsystems. No clear candidate. Choose a subsystem based on the purpose of the object."
        );
    }
}

fn replace_owner(snapshot: &mut Snapshot, at: usize, owner: &str, part: &str) {
    let previous = snapshot.modules[at].key.clone();
    let previous_owner = snapshot.modules[at].owner.clone();
    let key = ModuleKey::new("Рабочий", owner, Some(part));
    let module = &mut snapshot.modules[at];
    module.key = key.clone();
    module.owner = owner.into();
    module.part = Some(part.into());
    module.kind = if part.starts_with("Form.") {
        ModuleKind::FormModule
    } else {
        ModuleKind::CommandModule
    };
    snapshot.object_belongings.remove(&object_key(&previous));
    snapshot
        .object_belongings
        .insert(object_key(&key), Belonging::Own);
    for subsystem in &mut snapshot.subsystems {
        for member in &mut subsystem.content {
            if *member == previous_owner {
                *member = owner.into();
            }
        }
    }
    for edge in &mut snapshot.edges {
        if edge.from_module.as_ref() == Some(&previous) {
            edge.from_module = Some(key.clone());
        }
        if let Target::Internal { module, .. } = &mut edge.to {
            if *module == previous {
                *module = key.clone();
            }
        }
    }
}

#[test]
fn renamed_form_only_or_command_only_owner_inherits_placement_and_membership() {
    for part in ["Form.Основная", "Command.Запуск"] {
        for container in [true, false] {
            let names = ["Ядро", "ЯдроКлиент", "ЯдроСервер", "Загрузка", "Фон"];
            let mut base = scene(&names, &names[..4]);
            replace_owner(&mut base, 3, "DataProcessor.ЗагрузкаПолива", part);
            if container {
                base.subsystems.push(Subsystem {
                    project: "Рабочий".into(),
                    path: "Подсистема/Лист".into(),
                    parent: Some("Подсистема".into()),
                    ..Default::default()
                });
            }
            let mut head = base.clone();
            replace_owner(&mut head, 3, "DataProcessor.ЗагрузкаПоливов", part);
            let diff = DiffResult {
                modules_renamed: vec![Renamed {
                    from: base.modules[3].key.clone(),
                    to: head.modules[3].key.clone(),
                    uuid: "тот-же-вложенный-модуль".into(),
                }],
                ..Default::default()
            };
            for dump_share in [1.0, 0.4] {
                let mut settings = settings();
                settings.components.dump_share = dump_share;
                // The leaf has a singleton beside a cohesive trio. At 0.4 it also qualifies as a dump.
                // ContainerOnly placement keeps a rename from counting as a new object.
                let result = run(&base, &head, &settings, &diff);
                assert_eq!(
                    rules(&result),
                    Vec::<&str>::new(),
                    "{part}, {container}, {dump_share}"
                );
                assert!(!result.checks.iter().any(|c| c.id == "no-subsystem"));
            }
        }
    }
}

#[test]
fn renamed_form_only_owner_does_not_expand_inherited_suggestion() {
    let mut base = scene(&["ЗаплатыА", "ЗаплатыБ", "ЗаплатыЗагрузка"], &[]);
    replace_owner(&mut base, 2, "DataProcessor.ЗаплатыЗагрузка", "Form.Основная");
    for b in [1, 2] {
        base.edges.push(Edge {
            kind: EdgeKind::Call,
            from_module: Some(base.modules[0].key.clone()),
            to: Target::Internal {
                module: base.modules[b].key.clone(),
                method: "Выполнить".into(),
            },
            ..Default::default()
        });
    }
    let mut head = base.clone();
    replace_owner(&mut head, 2, "DataProcessor.ЗаплатыЗагрузки", "Form.Основная");
    let diff = DiffResult {
        modules_renamed: vec![Renamed {
            from: base.modules[2].key.clone(),
            to: head.modules[2].key.clone(),
            uuid: "та-же-форма".into(),
        }],
        ..Default::default()
    };
    let metrics = bsla_graph::metrics(&head, &settings(), &Default::default());
    assert_eq!(
        metrics
            .components
            .suggestions
            .iter()
            .map(|s| (s.name.as_str(), s.objects.len()))
            .collect::<Vec<_>>(),
        [("Заплаты", 3)]
    );
    assert_eq!(rules(&run(&base, &head, &settings(), &diff)), Vec::<&str>::new());
}

mod placement;
