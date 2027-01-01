use super::*;

#[test]
fn former_mixed_container_is_existing_and_compares_its_direct_groups() {
    for move_child in [false, true] {
        let names = ["А", "АКлиент", "Б", "БКлиент", "Фон"];
        let mut base = scene(&names, &names[..4]);
        base.subsystems.push(Subsystem {
            project: "Рабочий".into(),
            path: "Подсистема/Лист".into(),
            parent: Some("Подсистема".into()),
            ..Default::default()
        });
        let mut head = base.clone();
        if move_child {
            head.subsystems[1].path = "Лист".into();
            head.subsystems[1].parent = None;
        } else {
            head.subsystems.pop();
        }
        assert_eq!(
            rules(&run(&base, &head, &settings(), &DiffResult::default())),
            Vec::<&str>::new()
        );
        let extra = scene(&["В", "ВКлиент"], &["В", "ВКлиент"]);
        head.modules.extend(extra.modules);
        head.object_belongings.extend(extra.object_belongings);
        head.subsystems[0]
            .content
            .extend(extra.subsystems[0].content.clone());
        // Large and total parts both grow from two to three. No singletons appear and background objects
        // rule out a dump.
        let result = run(&base, &head, &settings(), &DiffResult::default());
        assert_eq!(rules(&result), ["subsystem-cohesion"]);
        assert_eq!((result[0].base_value, result[0].value), (Some(2), Some(3)));
    }
}

#[test]
fn new_isolate_with_incohesive_remainder_below_share_has_no_finding() {
    let base = scene(
        &["А", "АКлиент", "Б", "БКлиент", "Фон"],
        &["А", "АКлиент", "Б", "БКлиент"],
    );
    let head = scene(
        &["А", "АКлиент", "Б", "БКлиент", "В", "Фон"],
        &["А", "АКлиент", "Б", "БКлиент", "В"],
    );
    // Two large parts remain. The largest remaining share is 2/4 = 0.5 < 0.6.
    assert_eq!(
        rules(&run(&base, &head, &settings(), &DiffResult::default())),
        Vec::<&str>::new()
    );
}

#[test]
fn new_isolate_at_exact_cohesive_share_has_finding() {
    let base = scene(
        &["А", "АКлиент", "АСервер", "Б", "БКлиент", "Фон"],
        &["А", "АКлиент", "АСервер", "Б", "БКлиент"],
    );
    let head = scene(
        &["А", "АКлиент", "АСервер", "Б", "БКлиент", "В", "Фон"],
        &["А", "АКлиент", "АСервер", "Б", "БКлиент", "В"],
    );
    // 3/5 is exactly 0.6. Large parts do not grow and background objects rule out a dump.
    let result = run(&base, &head, &settings(), &DiffResult::default());
    assert_eq!(rules(&result), ["subsystem-cohesion"]);
    assert_eq!((result[0].base_value, result[0].value), (Some(2), Some(3)));
    assert!(result[0].message.contains("Added: `В`."));
}

#[test]
fn placement_check_requires_new_non_exempt_object() {
    let base = scene(&["Старый"], &["Старый"]);
    let mut settings = settings();
    settings.components.exempt = vec!["*ТестовыеДанные".into()];
    let head = scene(&["Старый", "ПадьЛуг_ТестовыеДанные"], &["Старый"]);
    let result = run(&base, &head, &settings, &DiffResult::default());
    assert_eq!(rules(&result), Vec::<&str>::new());
    assert_eq!(
        result
            .checks
            .iter()
            .filter(|c| c.id == "no-subsystem")
            .collect::<Vec<_>>(),
        Vec::<&Check>::new()
    );
    let head = scene(
        &["Старый", "ПадьЛуг_ТестовыеДанные", "Новый"],
        &["Старый", "Новый"],
    );
    let result = run(&base, &head, &settings, &DiffResult::default());
    assert_eq!(rules(&result), Vec::<&str>::new());
    assert_eq!(
        result
            .checks
            .iter()
            .filter(|c| c.id == "no-subsystem")
            .map(|c| c.text.as_str())
            .collect::<Vec<_>>(),
        ["New objects belong to subsystems."]
    );
}

#[test]
fn object_counts_in_parts_and_suggestions_use_english_plurals() {
    for (count, word) in [
        (2, "objects"),
        (5, "objects"),
        (11, "objects"),
        (14, "objects"),
        (21, "objects"),
        (22, "objects"),
    ] {
        let names: Vec<_> = (0..count).map(|i| format!("ЗаплатыОбъект{i}")).collect();
        let refs: Vec<_> = names.iter().map(String::as_str).collect();
        let mut head = scene(&refs, &refs);
        let mut settings = settings();
        settings.components.min_objects = 2;
        settings.components.suggest_min_objects = 2;
        for b in 1..count {
            head.edges.push(Edge {
                kind: EdgeKind::Call,
                from_module: Some(head.modules[0].key.clone()),
                to: Target::Internal {
                    module: head.modules[b].key.clone(),
                    method: "Выполнить".into(),
                },
                ..Default::default()
            });
        }
        let result = run(&scene(&[], &[]), &head, &settings, &DiffResult::default());
        assert_eq!(rules(&result), ["subsystem-cohesion"]);
        assert!(
            result[0].message.contains(&format!("Parts: {count} {word} (")),
            "{}",
            result[0].message
        );
        assert_eq!(result[0].message.contains("common stem"), count >= 2);
        head.subsystems[0].content.clear();
        let result = run(&scene(&[], &[]), &head, &settings, &DiffResult::default());
        let suggestions: Vec<_> = result
            .findings
            .iter()
            .filter(|f| f.rule == "subsystem-suggestion")
            .collect();
        assert_eq!(suggestions.len(), 1);
        assert!(
            suggestions[0].message.contains(&format!(": {count} {word} (")),
            "{}",
            suggestions[0].message
        );
        assert_eq!(
            suggestions[0].message.matches('`').count(),
            2 * (1 + count.min(3))
        );
        if count > 3 {
            // Use the shared list formatter for the remaining count.
            assert!(
                suggestions[0]
                    .message
                    .contains(&format!("` and {} more), ", count - 3))
            );
            assert!(!suggestions[0].message.contains(", and "));
        }
    }
}

#[test]
fn proposal_identity_and_human_labels_keep_production_projects_separate() {
    fn project(name: &str, linked: bool) -> Snapshot {
        let mut s = scene(&["ЗаплатыА", "ЗаплатыБ", "ЗаплатыВ"], &[]);
        s.subsystems.clear();
        s.projects[0].name = name.into();
        for m in &mut s.modules {
            m.project = name.into();
            m.key = ModuleKey::new(name, &m.owner, None);
        }
        s.object_belongings = s
            .modules
            .iter()
            .map(|m| (object_key(&m.key), Belonging::Own))
            .collect();
        if linked {
            for b in [1, 2] {
                s.edges.push(Edge {
                    kind: EdgeKind::Call,
                    from_module: Some(s.modules[0].key.clone()),
                    to: Target::Internal {
                        module: s.modules[b].key.clone(),
                        method: "Обработать".into(),
                    },
                    ..Default::default()
                });
            }
        }
        s
    }
    fn combine(mut a: Snapshot, b: Snapshot) -> Snapshot {
        a.projects.extend(b.projects);
        a.modules.extend(b.modules);
        a.object_belongings.extend(b.object_belongings);
        a.edges.extend(b.edges);
        a
    }
    let base = combine(project("Первый", true), project("Второй", false));
    let head = combine(project("Первый", true), project("Второй", true));
    let result = run(&base, &head, &settings(), &DiffResult::default());
    assert_eq!(rules(&result), ["subsystem-suggestion"]);
    assert!(result[0].message.contains("`Второй: Заплаты`"));
    assert!(result[0].message.contains("`Второй: ЗаплатыА`"));
    assert!(!result[0].message.contains("`Второй:Заплаты`"));
}

#[test]
fn cohesion_names_part_users_and_only_advises_separation_for_disjoint_users() {
    let mut base = scene(&["А", "АКлиент", "Б", "БКлиент", "Первый", "Второй"], &[]);
    base.subsystems.clear();
    let mut head = scene(
        &["А", "АКлиент", "Б", "БКлиент", "Первый", "Второй"],
        &["А", "АКлиент", "Б", "БКлиент"],
    );
    for n in [0, 2] {
        head.modules[n].methods = vec![Method {
            name: "Пуск".into(),
            export: true,
            ..Default::default()
        }];
    }
    for (name, object) in [("Первый", "Первый"), ("Второй", "Второй")] {
        head.subsystems.push(Subsystem {
            project: "Рабочий".into(),
            path: name.into(),
            name: name.into(),
            content: vec![format!("CommonModule.{object}")],
            ..Default::default()
        });
    }
    for (from, to) in [(4, 0), (5, 2)] {
        head.edges.push(Edge {
            kind: EdgeKind::Call,
            from_module: Some(head.modules[from].key.clone()),
            to: Target::Internal {
                module: head.modules[to].key.clone(),
                method: "Пуск".into(),
            },
            ..Default::default()
        });
    }
    let result = run(&base, &head, &settings(), &DiffResult::default());
    let finding = result
        .findings
        .iter()
        .find(|f| f.rule == "subsystem-cohesion")
        .unwrap();
    // Each user calls one of two exported methods.
    let users = "Used by: `Первый` (1 of 2 subsystem interface methods); 2 objects (`Б`, `БКлиент`, common stem `Б`). Used by: `Второй` (1 of 2).";
    assert!(finding.message.contains(users), "{}", finding.message);
    assert!(
        finding
            .message
            .contains("Different subsystems use different parts. Consider separating them.")
    );
    assert_eq!(finding.advice, None);
    assert!(
        finding.message.ends_with(
            "Action: move the related part to a separate subsystem or remove the unrelated object."
        )
    );
    assert_eq!(finding.message.matches("move the related part").count(), 1);
    for key in ["Рабочий:", "CommonModule."] {
        assert!(!finding.message.contains(key));
    }
    head.edges[1].from_module = Some(head.modules[4].key.clone());
    let result = run(&base, &head, &settings(), &DiffResult::default());
    let finding = result
        .findings
        .iter()
        .find(|f| f.rule == "subsystem-cohesion")
        .unwrap();
    assert!(!finding.message.contains("Consider separating them"));
    assert_eq!(finding.message.matches("Used by: `Первый`").count(), 2);
}

#[test]
fn no_subsystem_without_confirmation_explicitly_says_there_is_no_confident_candidate() {
    let base = scene(&["Цель"], &["Цель"]);
    let mut head = scene(&["Цель", "Служба"], &["Цель"]);
    for _ in 0..3 {
        head.edges.push(Edge {
            kind: EdgeKind::Call,
            from_module: Some(head.modules[0].key.clone()),
            to: Target::Internal {
                module: head.modules[1].key.clone(),
                method: "Пуск".into(),
            },
            ..Default::default()
        });
    }
    let result = run(&base, &head, &settings(), &DiffResult::default());
    assert_eq!(result.findings.len(), 1);
    assert_eq!(result[0].module, Some(head.modules[1].key.clone()));
    assert_eq!(
        result[0].message,
        "New object `Служба` is outside all subsystems. No clear candidate. Choose a subsystem based on the purpose of the object."
    );
}

#[test]
fn cohesion_message_shortens_whole_parts_to_the_six_hundred_character_budget() {
    let names = [
        "ПерваяОченьДлиннаяФункциональнаяГруппаОбработкиДокументовА",
        "ПерваяОченьДлиннаяФункциональнаяГруппаОбработкиДокументовБ",
        "ВтораяОченьДлиннаяФункциональнаяГруппаОбработкиДокументовА",
        "ВтораяОченьДлиннаяФункциональнаяГруппаОбработкиДокументовБ",
        "ТретьяОченьДлиннаяФункциональнаяГруппаОбработкиДокументовА",
        "ТретьяОченьДлиннаяФункциональнаяГруппаОбработкиДокументовБ",
    ];
    let base = scene(&["Фон"], &[]);
    let mut all_names = names.to_vec();
    all_names.push("Фон");
    let mut head = scene(&all_names, &names);
    for (a, b) in [(0, 1), (2, 3), (4, 5)] {
        head.edges.push(Edge {
            kind: EdgeKind::Call,
            from_module: Some(head.modules[a].key.clone()),
            to: Target::Internal {
                module: head.modules[b].key.clone(),
                method: "Пуск".into(),
            },
            ..Default::default()
        });
    }
    let result = run(&base, &head, &settings(), &DiffResult::default());
    let f = result
        .findings
        .iter()
        .find(|f| f.rule == "subsystem-cohesion")
        .unwrap();
    assert!(
        f.message.chars().count() <= 600,
        "{}: {}",
        f.message.chars().count(),
        f.message
    );
    assert!(has_remainder(&f.message));
    assert!(f.message.contains("Action: move the related part"));
    assert!(!f.message.contains("CommonModule."));
    assert!(!f.message.contains("(,"), "{}", f.message);
    assert!(!f.message.contains("Parts: ;"), "{}", f.message);
}

#[test]
fn cohesion_four_short_parts_keep_each_user_when_the_budget_allows() {
    let names = [
        "А",
        "АКлиент",
        "Б",
        "БКлиент",
        "В",
        "ВКлиент",
        "Г",
        "ГКлиент",
        "Один",
        "Два",
        "Три",
        "Четыре",
    ];
    let mut base = scene(&names, &[]);
    base.subsystems.clear();
    let mut head = scene(&names, &names[..8]);
    for (from, to, user) in [(8, 0, "Один"), (9, 2, "Два"), (10, 4, "Три"), (11, 6, "Четыре")]
    {
        head.modules[to].methods.push(Method {
            name: "Пуск".into(),
            export: true,
            ..Default::default()
        });
        head.subsystems.push(Subsystem {
            project: "Рабочий".into(),
            path: user.into(),
            name: user.into(),
            content: vec![format!("CommonModule.{user}")],
            ..Default::default()
        });
        head.edges.push(Edge {
            kind: EdgeKind::Call,
            from_module: Some(head.modules[from].key.clone()),
            to: Target::Internal {
                module: head.modules[to].key.clone(),
                method: "Пуск".into(),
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
    assert!(f.message.chars().count() <= 600, "{}", f.message);
    for user in ["Один", "Два", "Три", "Четыре"] {
        assert!(f.message.contains(&format!("`{user}` (1 of 4")), "{}", f.message);
    }
    assert_eq!(f.message.matches("2 objects").count(), 4);
}

#[test]
fn cohesion_budget_keeps_the_added_isolate_name_after_shortening_parts() {
    let names = [
        "ОченьДлиннаяОбщаяОбязанностьПодготовкиДокументовИПроверкиПараметровПечатнойФормыПередОбработкойА",
        "ОченьДлиннаяОбщаяОбязанностьПодготовкиДокументовИПроверкиПараметровПечатнойФормыПередОбработкойБ",
        "ОченьДлиннаяОбщаяОбязанностьПодготовкиДокументовИПроверкиПараметровПечатнойФормыПередОбработкойВ",
        "ОченьДлиннаяОбщаяОбязанностьПодготовкиДокументовИПроверкиПараметровПечатнойФормыПередОбработкойГ",
        "ОченьДлиннаяОбщаяОбязанностьПодготовкиДокументовИПроверкиПараметровПечатнойФормыПередОбработкойД",
        "ОченьДлиннаяОбщаяОбязанностьПодготовкиДокументовИПроверкиПараметровПечатнойФормыПередОбработкойЕ",
        "Посторонний",
        "Фон",
    ];
    let mut base = scene(&names, &names[..3]);
    for (from, to) in [(0, 1), (1, 2)] {
        base.edges.push(Edge {
            kind: EdgeKind::Call,
            from_module: Some(base.modules[from].key.clone()),
            to: Target::Internal {
                module: base.modules[to].key.clone(),
                method: "Пуск".into(),
            },
            ..Default::default()
        });
    }
    let mut head = base.clone();
    head.subsystems[0].content = names[..7]
        .iter()
        .map(|name| format!("CommonModule.{name}"))
        .collect();
    for (from, to) in [(2, 3), (3, 4), (4, 5)] {
        head.edges.push(Edge {
            kind: EdgeKind::Call,
            from_module: Some(head.modules[from].key.clone()),
            to: Target::Internal {
                module: head.modules[to].key.clone(),
                method: "Пуск".into(),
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
    assert!(f.message.contains("Added: `Посторонний`"), "{}", f.message);
    assert!(f.message.chars().count() <= 600, "{}", f.message);
}

#[test]
fn no_subsystem_uses_the_smallest_full_module_key_regardless_of_input_order() {
    let base = scene(&[], &[]);
    let mut head = scene(&["Заказ", "МенеджерДругогоОбъекта"], &[]);
    head.object_belongings.clear();
    head.object_belongings
        .insert("Рабочий:Document.Заказ".into(), Belonging::Own);
    for (m, part, kind) in head
        .modules
        .iter_mut()
        .zip([
            ("ObjectModule", ModuleKind::ObjectModule),
            ("ManagerModule", ModuleKind::ManagerModule),
        ])
        .map(|(m, (part, kind))| (m, part, kind))
    {
        m.owner = "Document.Заказ".into();
        m.key = ModuleKey::new("Рабочий", &m.owner, Some(part));
        m.part = Some(part.into());
        m.kind = kind;
    }
    let expected = Some(ModuleKey::new("Рабочий", "Document.Заказ", Some("ManagerModule")));
    for _ in 0..2 {
        let result = run(&base, &head, &settings(), &DiffResult::default());
        assert_eq!(rules(&result), ["no-subsystem"]);
        assert_eq!(result[0].module, expected);
        assert!(result[0].message.contains("`Document.Заказ`"));
        head.modules.reverse();
    }
}

#[test]
fn cohesion_three_large_parts_ignore_empty_users_and_reject_any_shared_user() {
    let names = ["А", "АКлиент", "Б", "БКлиент", "В", "ВКлиент", "Первый", "Второй"];
    let mut base = scene(&names, &[]);
    base.subsystems.clear();
    let mut head = scene(&names, &names[..6]);
    for (from, to, user) in [(6, 0, "Первый"), (7, 2, "Второй")] {
        head.modules[to].methods.push(Method {
            name: "Пуск".into(),
            export: true,
            ..Default::default()
        });
        head.subsystems.push(Subsystem {
            project: "Рабочий".into(),
            path: user.into(),
            name: user.into(),
            content: vec![format!("CommonModule.{user}")],
            ..Default::default()
        });
        head.edges.push(Edge {
            kind: EdgeKind::Call,
            from_module: Some(head.modules[from].key.clone()),
            to: Target::Internal {
                module: head.modules[to].key.clone(),
                method: "Пуск".into(),
            },
            ..Default::default()
        });
    }
    let sentence = "Different subsystems use different parts. Consider separating them.";
    for shared in [false, true] {
        if shared {
            head.edges[1].from_module = Some(head.modules[6].key.clone());
        }
        let result = run(&base, &head, &settings(), &DiffResult::default());
        let f = result
            .findings
            .iter()
            .find(|f| f.rule == "subsystem-cohesion")
            .unwrap();
        assert_eq!(f.value, Some(3));
        assert_eq!(f.message.matches(sentence).count(), usize::from(!shared));
        assert_eq!(f.advice, None);
        assert_eq!(f.message.matches("move the related part").count(), 1);
        for technical in ["CommonModule.", "Рабочий:"] {
            assert!(!f.message.contains(technical), "{}", f.message);
        }
    }
}

// All three rules must pass the shared wording checks.
#[test]
fn subsystem_rule_texts_with_long_lists_pass_the_comment_text_guard() {
    let settings = settings();
    // Eight single-module parts and two shared callers yield a suggestion and ten objects without
    // subsystems.
    let parts: Vec<String> = ["А", "Б", "В", "Г", "Д", "Е", "Ж", "З"]
        .iter()
        .map(|s| format!("Заплаты{s}"))
        .collect();
    let mut names: Vec<&str> = parts.iter().map(String::as_str).collect();
    names.extend(["Клиент", "Касса"]);
    let mut head = scene(&names, &[]);
    for caller in [8, 9] {
        for target in 0..8 {
            head.edges.push(Edge {
                kind: EdgeKind::Call,
                from_module: Some(head.modules[caller].key.clone()),
                to: Target::Internal {
                    module: head.modules[target].key.clone(),
                    method: "М".into(),
                },
                ..Default::default()
            });
        }
    }
    let placement = run(&scene(&[], &[]), &head, &settings, &DiffResult::default());
    assert_eq!(
        placement
            .findings
            .iter()
            .filter(|f| f.rule == "no-subsystem")
            .count(),
        10
    );
    let suggestion = placement
        .findings
        .iter()
        .find(|f| f.rule == "subsystem-suggestion")
        .unwrap();
    // Show up to three names followed by the remaining count.
    assert_eq!(
        suggestion.message,
        "Suggested subsystem `Заплаты`: 8 objects (`ЗаплатыА`, `ЗаплатыБ`, `ЗаплатыВ` and 5 more), shared callers 2, internal call sites 0."
    );
    // Long part names and two added objects must fit 600 characters without losing names.
    let long = |s: &str| format!("ОченьДлинноеИмяОбъектаДляПроверкиПределаТекста{s}");
    let mut core: Vec<String> = vec![long("")];
    core.extend(
        [
            "КлиентСервер",
            "ВызовСервера",
            "ПовтИсп",
            "Клиент",
            "Сервер",
            "Глобальный",
        ]
        .iter()
        .map(|s| long(s)),
    );
    // The largest part covers 7 of the other 11 objects, meeting cohesive_share of 0.6.
    core.extend(["Альфа", "Бета", "Гамма"].map(|s| format!("{s}{}", long(""))));
    // An object outside the subsystem keeps the share below 1.0, leaving the new singleton case.
    let outside = |mut s: Snapshot| {
        s.modules.extend(scene(&["Фон"], &[]).modules);
        s.object_belongings
            .insert("Рабочий:CommonModule.Фон".into(), Belonging::Own);
        s
    };
    let names: Vec<_> = core.iter().map(String::as_str).collect();
    let base = outside(scene(&names, &names));
    core.extend(["ДобавленныйПервый", "ДобавленныйВторой"].map(|s| format!("{s}{}", long(""))));
    let names: Vec<_> = core.iter().map(String::as_str).collect();
    let head = outside(scene(&names, &names));
    let cohesion = run(&base, &head, &settings, &DiffResult::default());
    assert_eq!(rules(&cohesion), ["subsystem-cohesion"]);
    let message = &cohesion[0].message;
    assert!(message.chars().count() <= 600, "{message}");
    assert!(message.contains(" Added: `Добавленный"), "{message}");
    assert!(message.contains(" Parts: 7 objects (`ОченьДлинное"), "{message}");
    assert!(has_remainder(message), "{message}");
    assert!(
        message.ends_with(
            " Action: move the related part to a separate subsystem or remove the unrelated object."
        ),
        "{message}"
    );
    for f in placement.findings.iter().chain(&cohesion.findings) {
        crate::tests::assert_rule_text(f, false);
    }
}
