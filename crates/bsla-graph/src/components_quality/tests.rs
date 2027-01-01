use super::*;
fn expected_user(component: ComponentKey, sites: u32) -> GroupUser {
    let mut user = GroupUser {
        component,
        ..Default::default()
    };
    user.sites = sites;
    user
}
fn test_settings() -> Settings {
    let mut settings = Settings::default();
    settings.components.suggest_min_objects = 3;
    settings
}
fn snapshot(names: &[&str], groups: &[(&str, &[&str])]) -> Snapshot {
    let modules: Vec<_> = names
        .iter()
        .map(|n| Module {
            key: ModuleKey::new("Рабочий", &format!("CommonModule.{n}"), None),
            project: "Рабочий".into(),
            owner: format!("CommonModule.{n}"),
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
            name_prefix: Some("П_".into()),
            ..Default::default()
        }],
        object_belongings: modules
            .iter()
            .map(|m| (object_key(&m.key), Belonging::Own))
            .collect(),
        modules,
        subsystems: groups
            .iter()
            .map(|(n, objects)| Subsystem {
                project: "Рабочий".into(),
                path: (*n).into(),
                name: (*n).into(),
                belonging: Belonging::Own,
                content: objects.iter().map(|o| format!("CommonModule.{o}")).collect(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}
fn edge(s: &mut Snapshot, a: usize, b: usize, kind: EdgeKind) {
    s.edges.push(Edge {
        kind,
        from_module: Some(s.modules[a].key.clone()),
        to: Target::Internal {
            module: s.modules[b].key.clone(),
            method: "Выполнить".into(),
        },
        ..Default::default()
    });
}
#[test]
fn cohesion_connections_respect_family_data_users_and_by_name() {
    let names = ["А", "АКлиент", "Б", "В"];
    let mut s = snapshot(&names, &[("Лист", &names)]);
    let mut settings = test_settings();
    settings.components.dump_share = 1.0;
    let c = report(&s, &settings).components.remove(0);
    assert_eq!(c.groups.iter().map(Vec::len).collect::<Vec<_>>(), [2, 1, 1]);
    assert!(!c.mixed);
    edge(&mut s, 2, 3, EdgeKind::ByName);
    let c = report(&s, &settings).components.remove(0);
    assert_eq!(c.groups.iter().map(Vec::len).collect::<Vec<_>>(), [2, 2]);
    assert!(c.mixed);
    assert_eq!(c.share, 1.0);
    assert!(c.dump);
    s.modules[1].data_objects = vec!["Document.Заказ".into()];
    s.modules[2].data_objects = vec!["Document.Заказ".into()];
    settings.components.shared_data_max_users = 2;
    assert_eq!(
        report(&s, &settings).components[0]
            .groups
            .iter()
            .map(Vec::len)
            .collect::<Vec<_>>(),
        [4]
    );
    s.modules[0].data_objects = vec!["Document.Заказ".into()];
    assert_eq!(
        report(&s, &settings).components[0]
            .groups
            .iter()
            .map(Vec::len)
            .collect::<Vec<_>>(),
        [2, 2]
    );
    settings.components.interface_only = vec!["Л*".into()];
    assert!(!report(&s, &settings).components[0].mixed);
    assert!(!report(&s, &settings).components[0].dump);
    settings.components.interface_only.clear();
    settings.components.min_objects = 5;
    assert!(!report(&s, &settings).components[0].mixed);
}
#[test]
fn containers_count_only_direct_container_only_modules() {
    let mut s = snapshot(
        &["А", "Б", "В", "Г"],
        &[("Корень", &["А", "Б", "В"]), ("Корень/Лист", &["Б"])],
    );
    s.subsystems[1].parent = Some("Корень".into());
    let r = report(&s, &test_settings());
    assert_eq!(
        r.containers[0].direct_objects,
        ["Рабочий:CommonModule.А", "Рабочий:CommonModule.В"]
    );
    assert_eq!(r.containers[0].share, 0.5);
    assert!(r.containers[0].dump);
    assert_eq!(r.components[0].share, 0.25);
    assert!(!r.components[0].dump);
    s.subsystems[0].content.clear();
    assert_eq!(
        report(&s, &test_settings()).containers[0].direct_objects,
        Vec::<String>::new()
    );
}

#[test]
fn direct_container_groups_use_all_direct_members_and_same_connections_as_leaves() {
    let names = ["А", "АКлиент", "Б", "В", "ТолькоДочерний"];
    let mut s = snapshot(
        &names,
        &[
            ("Корень", &names[..4]),
            ("Корень/Лист", &["АКлиент", "ТолькоДочерний"]),
        ],
    );
    s.subsystems[1].parent = Some("Корень".into());
    let key = ComponentKey::new("Рабочий", "Корень");
    let keys = BTreeSet::from([key.clone()]);
    let mut settings = test_settings();
    edge(&mut s, 2, 3, EdgeKind::ByName);
    s.modules[1].data_objects = vec!["Catalog.Товары".into()];
    s.modules[2].data_objects = vec!["Catalog.Товары".into()];
    let groups = direct_groups(&s, &keys, &settings.components);
    // A direct member remains in the container even when listed in a leaf. Exclude members listed only in
    // children.
    assert_eq!(
        groups[&key],
        vec![
            names[..4]
                .iter()
                .map(|n| format!("Рабочий:CommonModule.{n}"))
                .collect::<Vec<_>>()
        ]
    );
    settings.components.shared_data_max_users = 1;
    let groups = direct_groups(&s, &keys, &settings.components);
    assert_eq!(
        groups[&key],
        vec![
            vec!["Рабочий:CommonModule.А", "Рабочий:CommonModule.АКлиент"],
            vec!["Рабочий:CommonModule.Б", "Рабочий:CommonModule.В"]
        ]
    );
    s.subsystems[1].parent = None;
    let leaf = report(&s, &settings)
        .components
        .into_iter()
        .find(|c| c.key == key)
        .unwrap();
    assert_eq!(leaf.groups, groups[&key]);
}
#[test]
fn suggestions_use_shared_callers_longest_stem_and_coverage() {
    let mut s = snapshot(
        &[
            "П_ЗаплатыПакеты",
            "П_ЗаплатыОтбор",
            "П_ЗаплатыТекст",
            "Первый",
            "Второй",
        ],
        &[],
    );
    for a in [3, 4] {
        for b in 0..3 {
            edge(&mut s, a, b, EdgeKind::Call);
        }
    }
    let settings = test_settings();
    let r = report(&s, &settings);
    assert_eq!(r.suggestions.len(), 1);
    let p = &r.suggestions[0];
    assert_eq!(
        (
            &p.name,
            &p.basis,
            p.objects.len(),
            p.shared_callers,
            p.internal_sites
        ),
        (&"Заплаты".into(), &SuggestionBasis::NameStem, 3, 2, 0)
    );
    assert_eq!(
        r.unplaced
            .iter()
            .find(|o| o.object.ends_with(".П_ЗаплатыПакеты"))
            .unwrap()
            .hint
            .as_ref()
            .unwrap()
            .kind,
        PlacementHintKind::Suggested
    );
    let mut ignored = settings.clone();
    ignored.components.ignore_suggestions = vec!["заплаты".into()];
    assert_eq!(report(&s, &ignored).suggestions.len(), 0);
    s.subsystems = snapshot(
        &[],
        &[(
            "Готовая",
            &["П_ЗаплатыПакеты", "П_ЗаплатыОтбор", "П_ЗаплатыТекст"],
        )],
    )
    .subsystems;
    assert_eq!(report(&s, &settings).suggestions.len(), 0);
    s.edges.clear();
    s.subsystems.clear();
    assert_eq!(report(&s, &settings).suggestions.len(), 0);
    assert_eq!(
        crate::suggestions::common_name(&[
            vec!["Работа".into(), "С".into(), "Запросами".into(), "Пакеты".into()],
            vec!["Работа".into(), "С".into(), "Запросами".into(), "Отбор".into()]
        ]),
        "РаботаСЗапросами"
    );
}
#[test]
fn calls_suggestions_and_unambiguous_hints_use_exact_thresholds() {
    let mut s = snapshot(
        &["Альфа", "Бета", "Гамма", "ЦельА", "ЦельБ"],
        &[("Альфа", &["ЦельА"]), ("Б", &["ЦельБ"])],
    );
    for _ in 0..5 {
        edge(&mut s, 0, 1, EdgeKind::Call);
        edge(&mut s, 1, 2, EdgeKind::Call);
    }
    let settings = test_settings();
    let r = report(&s, &settings);
    assert_eq!(r.suggestions.len(), 1);
    assert_eq!(r.suggestions[0].basis, SuggestionBasis::Calls);
    assert_eq!(r.suggestions[0].objects.len(), 3);
    assert_eq!(r.suggestions[0].internal_sites, 10);
    s.edges.clear();
    for _ in 0..3 {
        edge(&mut s, 0, 3, EdgeKind::Call);
    }
    let r = report(&s, &settings);
    let h = r
        .unplaced
        .iter()
        .find(|o| o.object.ends_with(".Альфа"))
        .unwrap()
        .hint
        .as_ref()
        .unwrap();
    assert_eq!((&h.target, h.sites), (&"Рабочий:Альфа".into(), 3));
    for _ in 0..3 {
        edge(&mut s, 0, 4, EdgeKind::Call);
    }
    assert_eq!(
        report(&s, &settings)
            .unplaced
            .iter()
            .find(|o| o.object.ends_with(".Альфа"))
            .unwrap()
            .hint,
        None
    );
    assert!(ratio_at_least(3, 10, 0.3));
    assert!(!ratio_at_least(2, 10, 0.3));
    assert!(ratio_at_least(1, 3, 0.3333));
    assert!(!ratio_at_least(1, 3, 0.3334));
}
#[test]
fn name_suggestion_owns_each_object_before_calls_grouping_and_is_deterministic() {
    let mut s = snapshot(&["П_ОбменА", "П_ОбменБ", "П_ОбменВ", "Чужой"], &[]);
    for _ in 0..5 {
        edge(&mut s, 0, 1, EdgeKind::Call);
        edge(&mut s, 1, 2, EdgeKind::Call);
        edge(&mut s, 2, 3, EdgeKind::Call);
    }
    let mut settings = test_settings();
    settings.components.generic_stems.clear();
    let r = report(&s, &settings);
    assert_eq!(r.suggestions.len(), 1);
    assert_eq!(r.suggestions[0].basis, SuggestionBasis::NameStem);
    assert_eq!(r.suggestions[0].objects.len(), 3);
    s.modules.reverse();
    s.edges.reverse();
    assert_eq!(report(&s, &settings), r);
}
#[test]
fn component_history_counts_commits_without_strong_module_pairs() {
    let s = snapshot(
        &["А", "Б", "В", "Г"],
        &[("Первая", &["А", "Б"]), ("Вторая", &["В", "Г"])],
    );
    let keys: Vec<_> = s.modules.iter().map(|m| m.key.clone()).collect();
    let commits = vec![
        (2, vec![keys[0].clone(), keys[2].clone()], 2),
        (3, vec![keys[0].clone(), keys[2].clone()], 2),
        (2, vec![keys[0].clone(), keys[2].clone()], 3),
        (2, vec![keys[1].clone(), keys[3].clone()], 2),
        (2, vec![keys[0].clone(), keys[3].clone()], 2),
        (2, vec![keys[1].clone(), keys[2].clone()], 2),
        (2, vec![keys[0].clone(), keys[2].clone()], 2),
    ];
    let mut h = HistoryInfo {
        modules: keys
            .iter()
            .enumerate()
            .map(|(i, k)| ModuleHistory {
                module: k.clone(),
                commits: [3, 2, 3, 2][i],
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    crate::history::enrich(
        &mut h,
        &s,
        &GraphMetrics::default(),
        commits,
        &HistorySettings {
            max_files_per_commit: 2,
            max_objects_per_commit: 2,
            ..Default::default()
        },
    );
    assert_eq!(h.pairs.len(), 0);
    assert_eq!(h.component_pairs.len(), 1);
    assert_eq!(h.component_pairs[0].shared, 5);
    assert_eq!(h.component_pairs[0].degree, 1.0);
    assert_eq!(
        (&h.component_pairs[0].a, &h.component_pairs[0].b),
        (
            &ComponentKey::new("Рабочий", "Вторая"),
            &ComponentKey::new("Рабочий", "Первая")
        )
    );
    assert_eq!(h.ccp_inside_share, None);
}

#[test]
fn component_history_reads_real_repository_and_classifies_pairs() {
    let directory = tempfile::tempdir().unwrap();
    let git = |args: &[&str]| {
        let result = std::process::Command::new("git")
            .args(args)
            .current_dir(directory.path())
            .env("GIT_AUTHOR_NAME", "Test")
            .env("GIT_AUTHOR_EMAIL", "test@example.test")
            .env("GIT_COMMITTER_NAME", "Test")
            .env("GIT_COMMITTER_EMAIL", "test@example.test")
            .env("GIT_AUTHOR_DATE", "2025-01-01T12:00:00Z")
            .env("GIT_COMMITTER_DATE", "2025-01-01T12:00:00Z")
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
    };
    git(&["init", "-q"]);
    let mut s = snapshot(
        &["А", "АКлиент", "Б", "В", "Печать", "ПечатьКлиент", "Г"],
        &[("Первая", &["А", "АКлиент", "Г"]), ("Вторая", &["Б"])],
    );
    for (i, m) in s.modules.iter_mut().enumerate() {
        m.path = format!("Модуль{i}.bsl");
    }
    // Five commits touch all objects. The entire printing family lies outside components.
    for n in 0..5 {
        for m in &s.modules {
            fs::write_text(directory.path().join(&m.path), &format!("// {n}\n")).unwrap();
        }
        git(&["add", "."]);
        git(&["commit", "-qm", &format!("15245 правка {n}")]);
    }
    let history = bsla_history::read(directory.path(), "HEAD", 12, None)
        .unwrap()
        .history;
    let settings = HistorySettings::default();
    let bound = bsla_history::bind(&history, &s);
    let mut info = bsla_history::metrics_bound(&history, &s, &settings, &bound);
    crate::history::enrich(
        &mut info,
        &s,
        &GraphMetrics::default(),
        bound
            .iter()
            .map(|c| (c.files, c.modules.clone(), c.objects.len())),
        &settings,
    );
    assert_eq!(info.pairs.len(), 21);
    assert_eq!(info.pairs.iter().filter(|p| p.same_component).count(), 3);
    assert_eq!(info.pairs.iter().filter(|p| p.same_family).count(), 2);
    let family_pair = info
        .pairs
        .iter()
        .find(|p| p.a == s.modules[4].key && p.b == s.modules[5].key)
        .unwrap();
    assert_eq!(
        (
            family_pair.same_component,
            family_pair.same_family,
            family_pair.shared,
            family_pair.degree
        ),
        (false, true, 5, 1.0)
    );
    let component_pair = info
        .pairs
        .iter()
        .find(|p| p.a == s.modules[0].key && p.b == s.modules[6].key)
        .unwrap();
    assert_eq!(
        (&component_pair.a, &component_pair.b),
        (
            &ModuleKey::new("Рабочий", "CommonModule.А", None),
            &ModuleKey::new("Рабочий", "CommonModule.Г", None)
        )
    );
    assert_eq!(
        (
            component_pair.same_component,
            component_pair.same_family,
            component_pair.shared,
            component_pair.degree
        ),
        (true, false, 5, 1.0)
    );
    // Seven objects form 21 strong pairs. Three pairs share a leaf and another belongs to the printing
    // family outside leaves, giving 4/21 = 0.1905.
    assert_eq!(info.ccp_inside_share, Some(0.1905));
    assert_eq!(info.component_pairs.len(), 1);
    assert_eq!(info.component_pairs[0].shared, 5);
    assert_eq!(info.component_pairs[0].degree, 1.0);
}

#[test]
fn data_user_limit_spans_all_production_projects_and_normalizes_names() {
    let mut s = snapshot(&["А", "Б", "В", "Г"], &[("Лист", &["А", "Б", "В", "Г"])]);
    s.modules[0].data_objects = vec!["Catalog.ТоварыЁ".into()];
    s.modules[1].data_objects = vec!["catalog.товарыё".into()];
    edge(&mut s, 2, 3, EdgeKind::Call);
    let mut settings = test_settings();
    settings.components.shared_data_max_users = 2;
    assert_eq!(
        report(&s, &settings).components[0]
            .groups
            .iter()
            .map(Vec::len)
            .collect::<Vec<_>>(),
        [2, 2]
    );
    s.projects.push(Project {
        name: "Другой".into(),
        ..Default::default()
    });
    s.modules.push(Module {
        project: "Другой".into(),
        key: ModuleKey::new("Другой", "CommonModule.Чужой", None),
        owner: "CommonModule.Чужой".into(),
        data_objects: vec!["Catalog.ТоварыЕ\u{308}".into()],
        ..Default::default()
    });
    s.object_belongings
        .insert("Другой:CommonModule.Чужой".into(), Belonging::Own);
    assert_eq!(
        report(&s, &settings).components[0]
            .groups
            .iter()
            .map(Vec::len)
            .collect::<Vec<_>>(),
        [2, 1, 1]
    );
    s.modules[4].role = ProjectRole::Test;
    assert_eq!(
        report(&s, &settings).components[0]
            .groups
            .iter()
            .map(Vec::len)
            .collect::<Vec<_>>(),
        [2, 2]
    );
}

#[test]
fn name_stem_uses_by_name_connectivity_without_counting_it_as_direct_calls() {
    let mut s = snapshot(&["П_ЗаплатыПакеты", "П_ЗаплатыОтбор", "П_ЗаплатыТекст"], &[]);
    edge(&mut s, 0, 1, EdgeKind::ByName);
    assert_eq!(report(&s, &test_settings()).suggestions[0].objects.len(), 3);
    edge(&mut s, 1, 2, EdgeKind::ByName);
    let r = report(&s, &test_settings());
    assert_eq!(
        r.suggestions,
        vec![SubsystemSuggestion {
            name: "Заплаты".into(),
            basis: SuggestionBasis::NameStem,
            objects: vec![
                "Рабочий:CommonModule.П_ЗаплатыОтбор".into(),
                "Рабочий:CommonModule.П_ЗаплатыПакеты".into(),
                "Рабочий:CommonModule.П_ЗаплатыТекст".into()
            ],
            ..Default::default()
        }]
    );
    s.edges[0].kind = EdgeKind::Metadata;
    s.edges[1].kind = EdgeKind::Metadata;
    assert_eq!(report(&s, &test_settings()).suggestions, vec![]);
}

#[test]
fn calls_suggestion_keeps_chosen_name_separators_and_context_suffix() {
    let mut s = snapshot(&["П_Альфа", "П_Бета", "П_Шлюз_ОбменаСервер"], &[]);
    for _ in 0..5 {
        edge(&mut s, 0, 2, EdgeKind::Call);
        edge(&mut s, 1, 2, EdgeKind::Call);
    }
    let r = report(&s, &test_settings());
    assert_eq!(r.suggestions.len(), 1);
    assert_eq!(
        (
            &r.suggestions[0].name,
            &r.suggestions[0].basis,
            r.suggestions[0].internal_sites
        ),
        (&"Шлюз_ОбменаСервер".into(), &SuggestionBasis::Calls, 10)
    );
}

#[test]
fn suggestion_words_use_pinned_unicode_and_keep_acronyms_digits_and_separators() {
    assert_eq!(
        crate::suggestions::words("Ext_ЁжHTTPRequest2_ТекстClient", "Ext_"),
        ["Ёж", "HTTP", "Request2", "Текст"]
    );
    // Unicode 17.0.0 excludes U+A7DD from letters even if a newer compiler includes it.
    assert_eq!(
        crate::suggestions::words("Ext_Query\u{a7dd}TextClient", "Ext_"),
        ["Query", "Text"]
    );
    assert_eq!(
        crate::suggestions::words("Ext_İşlemTextClient", "Ext_"),
        ["İşlem", "Text"]
    );
}

#[test]
fn data_user_limit_counts_objects_outside_component_and_english_stems() {
    assert_eq!(
        crate::suggestions::words("Ext_QueryTextClientServer", "ext_"),
        ["Query", "Text"]
    );
    assert_eq!(
        crate::suggestions::words("Ext_HTTPRequestServerCall", "Ext_"),
        ["HTTP", "Request"]
    );
    assert_eq!(
        crate::suggestions::words("Ё_ЗаплатыТекстКлиент", "Е\u{308}_"),
        ["Заплаты", "Текст"]
    );
    let mut s = snapshot(&["А", "Б", "В", "Г", "Чужой"], &[("Лист", &["А", "Б", "В", "Г"])]);
    for i in [0, 1] {
        s.modules[i].data_objects = vec!["Document.Заказ".into()];
    }
    edge(&mut s, 2, 3, EdgeKind::Call);
    let mut settings = test_settings();
    settings.components.shared_data_max_users = 2;
    assert_eq!(
        report(&s, &settings).components[0]
            .groups
            .iter()
            .map(Vec::len)
            .collect::<Vec<_>>(),
        [2, 2]
    );
    s.modules[4].data_objects = vec!["Document.Заказ".into()];
    assert_eq!(
        report(&s, &settings).components[0]
            .groups
            .iter()
            .map(Vec::len)
            .collect::<Vec<_>>(),
        [2, 1, 1]
    );
}

#[test]
fn suggested_hint_counts_only_this_objects_links_with_the_group() {
    let mut s = snapshot(&["Альфа", "Бета", "Гамма"], &[]);
    for _ in 0..5 {
        edge(&mut s, 0, 1, EdgeKind::Call);
        edge(&mut s, 1, 2, EdgeKind::Call);
    }
    let r = report(&s, &test_settings());
    assert_eq!(r.suggestions[0].internal_sites, 10);
    assert_eq!(
        r.unplaced
            .iter()
            .map(|o| (&o.object, o.hint.as_ref().unwrap().sites))
            .collect::<Vec<_>>(),
        vec![
            (&"Рабочий:CommonModule.Альфа".into(), 5),
            (&"Рабочий:CommonModule.Бета".into(), 10),
            (&"Рабочий:CommonModule.Гамма".into(), 5)
        ]
    );
}

#[test]
fn name_group_returns_an_isolated_member_starting_with_the_core_name() {
    let mut s = snapshot(&["П_ЗаплатыА", "П_ЗаплатыБ", "П_ЗаплатыВ"], &[]);
    edge(&mut s, 0, 1, EdgeKind::Call);
    let r = report(&s, &test_settings());
    assert_eq!(r.suggestions[0].objects.len(), 3);
    assert_eq!(r.suggestions[0].name, "Заплаты");
    assert_eq!(
        r.unplaced
            .iter()
            .map(|o| o.hint.as_ref().unwrap().basis)
            .collect::<Vec<_>>(),
        [HintBasis::Group; 3]
    );
}

#[test]
fn component_matching_folds_nfc_paths_but_keeps_project_identity() {
    let base = snapshot(&["А"], &[("Ёж/Лист", &["А"])]);
    let mut head = base.clone();
    head.subsystems[0].path = "е\u{308}ж/лист".into();
    assert_eq!(
        match_components(&base, &head),
        BTreeMap::from([(
            ComponentKey::new("Рабочий", "е\u{308}ж/лист"),
            ComponentKey::new("Рабочий", "Ёж/Лист")
        )])
    );
    head.projects[0].name = "рабочий".into();
    head.subsystems[0].project = "рабочий".into();
    for m in &mut head.modules {
        m.project = "рабочий".into();
        m.key = ModuleKey::new("рабочий", &m.owner, None);
    }
    head.object_belongings = head
        .modules
        .iter()
        .map(|m| (object_key(&m.key), Belonging::Own))
        .collect();
    assert_eq!(match_components(&base, &head), BTreeMap::new());
}

#[test]
fn placement_hint_cannot_put_an_object_into_another_project() {
    let mut s = snapshot(&["Свободный", "Цель"], &[("Лист", &["Цель"])]);
    s.projects.push(Project {
        name: "Другой".into(),
        ..Default::default()
    });
    s.object_belongings.remove("Рабочий:CommonModule.Цель");
    s.modules[1].project = "Другой".into();
    s.modules[1].key = ModuleKey::new("Другой", "CommonModule.Цель", None);
    s.object_belongings
        .insert("Другой:CommonModule.Цель".into(), Belonging::Own);
    s.subsystems[0].project = "Другой".into();
    s.projects.push(Project {
        name: "Другой".into(),
        ..Default::default()
    });
    for _ in 0..3 {
        edge(&mut s, 0, 1, EdgeKind::Call);
    }
    let r = report(&s, &test_settings());
    assert_eq!(
        r.unplaced,
        vec![UnplacedObject {
            object: "Рабочий:CommonModule.Свободный".into(),
            ..Default::default()
        }]
    );
}

#[test]
fn shares_count_modules_while_vertices_and_data_users_count_objects() {
    let mut s = snapshot(&["А", "Б", "В", "Г"], &[("Лист", &["В"])]);
    s.object_belongings.remove("Рабочий:CommonModule.А");
    s.object_belongings.remove("Рабочий:CommonModule.Б");
    s.object_belongings
        .insert("Рабочий:Document.Заказ".into(), Belonging::Own);
    for (i, part, kind) in [
        (0, "ManagerModule", ModuleKind::ManagerModule),
        (1, "ObjectModule", ModuleKind::ObjectModule),
    ] {
        let m = &mut s.modules[i];
        m.key = ModuleKey::new("Рабочий", "Document.Заказ", Some(part));
        m.owner = "Document.Заказ".into();
        m.part = Some(part.into());
        m.name = format!("Document.Заказ/{part}");
        m.kind = kind;
    }
    s.subsystems[0].content.push("Document.Заказ".into());
    let mut settings = test_settings();
    settings.components.min_objects = 2;
    settings.components.dump_share = 0.7;
    let r = report(&s, &settings);
    let c = &r.components[0];
    assert_eq!((c.objects, c.modules, c.share, c.dump), (2, 3, 0.75, true));
    assert_eq!(
        c.groups,
        vec![
            vec!["Рабочий:CommonModule.В".to_owned()],
            vec!["Рабочий:Document.Заказ".to_owned()]
        ]
    );
    for m in s.modules.iter_mut().take(3) {
        m.data_objects = vec!["Catalog.Товар".into()];
    }
    settings.components.shared_data_max_users = 2;
    assert_eq!(
        report(&s, &settings).components[0].groups,
        vec![vec![
            "Рабочий:CommonModule.В".to_owned(),
            "Рабочий:Document.Заказ".to_owned()
        ]]
    );
    s.subsystems[0].path = "Корень/Лист".into();
    s.subsystems[0].parent = Some("Корень".into());
    s.subsystems[0].content = vec!["CommonModule.В".into()];
    s.subsystems.push(Subsystem {
        project: "Рабочий".into(),
        path: "Корень".into(),
        name: "Корень".into(),
        content: vec!["Document.Заказ".into()],
        ..Default::default()
    });
    settings.components.dump_share = 0.4;
    let r = report(&s, &settings);
    assert_eq!(r.containers[0].direct_objects, ["Рабочий:Document.Заказ"]);
    assert_eq!((r.containers[0].share, r.containers[0].dump), (0.5, true));
}

fn calls(s: &mut Snapshot, pairs: &[(usize, usize)]) {
    for &(a, b) in pairs {
        edge(s, a, b, EdgeKind::Call);
    }
}

mod hints;
mod wide;
